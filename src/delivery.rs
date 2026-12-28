//! Read-only delivery checks. Never fetch, push, or move a reference.
use crate::{config::Settings, launcher, model::Tree};
use crate::{i18n::tr, tr_format};
use anyhow::{Context, Result, ensure};
use git2::{Oid, Repository};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Local,
    Remote,
}
#[derive(Clone, Debug, Default)]
pub struct Check {
    pub path: PathBuf,
    pub repo: String,
    pub branch: String,
    pub sha: String,
    pub target: String,
    pub work: String,
    pub push: String,
    pub merge: String,
    pub verified_merge: bool,
    pub checked: i64,
    pub error: String,
}
impl Check {
    pub fn summary(&self) -> String {
        [&self.work, &self.push, &self.merge, &self.error]
            .into_iter()
            .filter(|v| !v.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" · ")
    }
}
pub fn checklist(rows: &[Check]) -> String {
    rows.iter()
        .map(|r| {
            format!(
                "{}  {} → {}  {}\n{}\n{}",
                r.repo,
                r.branch,
                r.target,
                r.sha,
                r.summary(),
                r.path.display()
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}
fn output(cmd: &mut Command) -> Result<String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context(tr("找不到命令行工具"))?;
    let pipe = child.stdout.take().unwrap();
    let read = std::thread::spawn(move || {
        let mut data = Vec::new();
        pipe.take(4_194_305).read_to_end(&mut data).map(|_| data)
    });
    let now = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), tr("请求失败，请检查网络与登录"));
            break;
        }
        if now.elapsed() > Duration::from_secs(12) {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!(tr("请求超时"));
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let data = read.join().map_err(|_| anyhow::anyhow!(tr("读取失败")))??;
    ensure!(data.len() <= 4_194_304, tr("返回内容过大"));
    Ok(String::from_utf8(data)?)
}

fn contains(repo: &Repository, tip: Oid, head: Oid) -> Option<bool> {
    if tip == head {
        Some(true)
    } else {
        repo.graph_descendant_of(tip, head)
            .ok()
            .filter(|&v| v || !repo.is_shallow())
    }
}
fn heads(
    repo: &Repository,
    tree: &Tree,
    target: &str,
    live: bool,
) -> Result<(Option<Oid>, Option<Oid>)> {
    let branch = tree.branch.as_str();
    ensure!(git2::Branch::name_is_valid(target)?, tr("目标分支无效"));
    if !live {
        let get = |name: &str| {
            repo.refname_to_id(&format!("refs/remotes/origin/{name}"))
                .ok()
        };
        return Ok((get(branch), get(target)));
    }
    let origin = repo.find_remote("origin").context(tr("未配置 origin"))?;
    let raw = origin.url().unwrap_or_default();
    ensure!(
        Path::new(raw).is_absolute() || crate::discovery::remote_key(raw).is_some(),
        tr("不支持该 origin 地址")
    );
    let dst = format!("refs/heads/{target}");
    let src = if branch.is_empty() {
        dst.clone()
    } else {
        tree.reference()
    };
    let response = output(
        launcher::background_cli("git")?
            .current_dir(&tree.path)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env(
                "GIT_SSH_COMMAND",
                "ssh -o BatchMode=yes -o ConnectTimeout=5",
            )
            .args([
                "-c",
                "credential.interactive=false",
                "ls-remote",
                "--heads",
                "origin",
                &src,
                &dst,
            ]),
    )?;
    let get = |name: &str| {
        response.lines().find_map(|line| {
            let (oid, r) = line.split_once('\t')?;
            (r == name).then(|| Oid::from_str(oid).ok()).flatten()
        })
    };
    Ok((get(&src), get(&dst)))
}

/// A detached checkout has no source branch. It is still safe to release its
/// HEAD when the exact commit is reachable from the live destination.
pub(crate) fn verify_cleanup(tree: &Tree, target: &str) -> Result<()> {
    let repo = Repository::open(&tree.path)?;
    let head = Oid::from_str(&tree.sha).context(tr("当前工作树没有提交"))?;
    let (_, tip) = heads(&repo, tree, target, true)?;
    let tip = tip.with_context(|| tr_format!("远端没有 {target}", "No {target} on remote"))?;
    match contains(&repo, tip, head) {
        Some(true) => Ok(()),
        Some(false) => anyhow::bail!(tr_format!(
            "尚未合入 origin/{target}",
            "Not merged into origin/{target}"
        )),
        None => anyhow::bail!(tr_format!(
            "缺少提交历史，无法核实 origin/{target}",
            "History missing. Cannot verify origin/{target}"
        )),
    }
}

pub fn target(tree: &Tree, s: &Settings, manual: &str) -> String {
    if !manual.trim().is_empty() {
        return manual.trim().to_owned();
    }
    let version = tree.iteration(s.prefix).0;
    if !version.is_empty() {
        return format!("{version}/dev");
    }
    Repository::open(&tree.path)
        .ok()
        .and_then(|r| {
            let head = r.find_reference("refs/remotes/origin/HEAD").ok()?;
            Some(
                head.symbolic_target()?
                    .strip_prefix("refs/remotes/origin/")?
                    .to_owned(),
            )
        })
        .unwrap_or_else(|| "main".into())
}
pub fn check(tree: &Tree, s: &Settings, manual: &str, mode: Mode) -> Check {
    let mut c = Check {
        path: tree.path.clone(),
        repo: tree.repo_label().into(),
        sha: tree.sha.clone(),
        branch: tree.revision().into(),
        target: target(tree, s, manual),
        ..Default::default()
    };
    let result = (|| -> Result<()> {
        launcher::validate(tree, s)?;
        let repo = Repository::open(&tree.path)?;
        let head = Oid::from_str(&tree.sha).context(tr("当前分支没有提交"))?;
        ensure!(
            repo.head()?.target() == Some(head),
            tr("提交已变化，请刷新")
        );
        c.work = if repo.index()?.has_conflicts() {
            tr("本地冲突").into()
        } else {
            match crate::changes::read(tree).pending {
                Some(0) => tr("工作区干净").into(),
                Some(n) => tr_format!("未提交 {n}", "Uncommitted {n}"),
                None => tr("工作区未知").into(),
            }
        };
        let live = mode != Mode::Local;
        ensure!(!tree.branch.is_empty(), tr("分离 HEAD · 无来源分支"));
        let (source, dest) = heads(&repo, tree, &c.target, live)?;
        c.push = match source {
            None if live => tr("远端无该分支"),
            None => tr("推送未知"),
            Some(v) if v == head => {
                if live {
                    tr("已推送")
                } else {
                    tr("跟踪引用一致")
                }
            }
            Some(v) if contains(&repo, head, v) == Some(true) => tr("待推送"),
            Some(v) if contains(&repo, v, head) == Some(true) => tr("远端领先"),
            Some(v)
                if contains(&repo, v, head) == Some(false)
                    && contains(&repo, head, v) == Some(false) =>
            {
                tr("分支分叉")
            }
            _ => tr("推送未知"),
        }
        .into();
        c.merge = match dest.and_then(|oid| contains(&repo, oid, head)) {
            _ if tree.branch == c.target => tr("当前为目标分支"),
            Some(true) => {
                c.verified_merge = live;
                if live {
                    tr("已合入")
                } else {
                    tr("本地目标含此提交")
                }
            }
            Some(false) => tr("目标不含此提交"),
            None if dest.is_none() && live => tr("远端无目标分支"),
            None => tr("合入未知"),
        }
        .into();
        ensure!(
            repo.head()?.target() == Some(head)
                && crate::scan::inspect(&tree.path)?.reference() == tree.reference(),
            tr("检查期间分支发生变化，请刷新")
        );
        Ok(())
    })();
    if let Err(e) = result {
        c.error = e.to_string();
        c.verified_merge = false;
        c.merge.clear();
        c.push.clear();
    }
    c.checked = chrono::Local::now().timestamp();
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checklist_reports_only_the_selected_git_state() {
        let item = Check {
            repo: "editor".into(),
            branch: "feature".into(),
            target: "main".into(),
            sha: "abcd123".into(),
            work: "clean".into(),
            path: "editor".into(),
            ..Default::default()
        };
        assert_eq!(
            checklist(&[item]),
            "editor  feature → main  abcd123\nclean\neditor"
        );
    }
}
