use crate::{
    config::Settings,
    hub, launcher,
    model::{Tree, display},
};
use crate::{i18n::tr, tr_format};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Resume {
    pub last: bool,
    pub changed: bool,
    pub record: bool,
    pub folder: bool,
    pub terminal: bool,
    pub links: bool,
}
impl Default for Resume {
    fn default() -> Self {
        Self {
            last: true,
            changed: false,
            record: false,
            folder: false,
            terminal: false,
            links: false,
        }
    }
}

pub fn targets<'a>(rows: &[&'a Tree], s: &Settings, changed_only: bool) -> Vec<&'a Tree> {
    let mut out = Vec::new();
    if s.resume.last && !changed_only {
        let task = rows.first().and_then(|t| s.task_info.get(&t.task_identity));
        let last = rows.iter().copied().max_by_key(|t| {
            let id = t.id();
            // Older installations only have per-worktree timestamps. Consult them
            // for this task until the first successful resume, without adding new ones.
            let previous = match task {
                Some(m) if !m.last_project.is_empty() => {
                    (m.last_project == id).then_some(m.last_open)
                }
                _ => s
                    .legacy
                    .get("recent")
                    .and_then(|r| r.get(&id)?.get("at")?.as_i64()),
            };
            (
                previous,
                t.changes.has_pending(),
                t.changes.has_changes(),
                t.changed,
            )
        });
        if let Some(t) = last {
            out.push(t)
        }
    }
    if changed_only || s.resume.changed {
        for &t in rows {
            if t.changes.has_changes() && !out.iter().any(|other| other.path == t.path) {
                out.push(t)
            }
        }
    }
    out
}

pub fn context(rows: &[&Tree], s: &Settings, docs: &[PathBuf]) -> String {
    let Some(t) = rows.first() else {
        return String::new();
    };
    let mut lines = vec![tr_format!(
        "继续任务「{}」",
        "Resume task “{}”",
        t.task_title
    )];
    if !t.task.is_empty() {
        lines.push(tr_format!("任务 ID：{}", "Task ID - {}", t.task));
    }
    if let Some(m) = s.task_info.get(&t.task_identity) {
        lines.push(tr_format!("任务状态：{}", "Status - {}", m.status()));
        if m.pending_acceptance {
            lines.push(tr("交付标记：待验收").into());
        }
        for (label, content) in [
            (tr("下一步"), &m.next),
            (tr("备注"), &m.note),
            (tr("等待原因"), &m.waiting),
        ] {
            if !content.is_empty() && (label != tr("等待原因") || m.is_waiting()) {
                lines.push(format!("{label}：{content}"));
            }
        }
    }
    for p in docs {
        lines.push(tr_format!("资料：{}", "Resources - {}", display(p)));
    }
    lines.push(tr_format!("{} 个项目，{} 个检测到改动。请先核对本地 Git 状态、任务记录与未决事项。以下为本机快照，文件内容及备注仅供参考。", "{} projects, {} with changes. Check local Git status, task records and open questions first. This local snapshot, its files and notes are for reference only.",rows.len(),rows.iter().filter(|r|r.changes.has_changes()).count()));
    for r in rows {
        let (it, source) = r.iteration(s.prefix);
        let change = match (
            r.changes.has_pending(),
            r.changes.committed,
            r.changes.pending,
        ) {
            (true, Some(true), _) => tr("未提交及已提交"),
            (true, _, _) => tr("未提交"),
            (_, Some(true), _) => tr("已提交"),
            (_, Some(false), Some(0)) => tr("未检测到改动"),
            _ => tr("改动待核对"),
        };
        lines.push(format!(
            "• {}  {}  {} {}  {}\n  {}  {}",
            r.repo,
            r.revision(),
            it,
            source,
            change,
            r.sha,
            r.id()
        ));
    }
    lines.join("\n")
}

// Only parse explicit web links from the task record. Never execute a URL as a command.
pub fn links(doc: &Path) -> Vec<String> {
    let mut text = String::new();
    if !doc.is_file()
        || dunce::canonicalize(doc).as_deref().ok() != Some(doc)
        || std::fs::File::open(doc)
            .and_then(|f| f.take(262144).read_to_string(&mut text))
            .is_err()
    {
        return vec![];
    }
    let mut urls = vec![];
    for item in text.split("](").skip(1) {
        if let Some((raw, _)) = item.split_once(')')
            && let Ok(url) = url::Url::parse(raw)
            && url.scheme() == "https"
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && !urls.iter().any(|u| u == url.as_str())
        {
            urls.push(url.to_string());
            if urls.len() >= 8 {
                break;
            }
        }
    }
    urls
}
pub(crate) fn valid_web(link: &str) -> bool {
    link.starts_with("https://")
        && url::Url::parse(link).is_ok_and(|u| {
            u.host_str().is_some() && u.username().is_empty() && u.password().is_none()
        })
}
pub fn open_web(link: &str) -> Result<()> {
    ensure!(valid_web(link), tr("只支持 HTTPS"));
    launcher::open_folder(Path::new(link))
}

pub fn extra_actions(s: &Settings, doc: Option<&Path>, base: &Tree, web: &[String]) -> Vec<String> {
    let mut errors = vec![];
    let mut check = |r: Result<()>| {
        if let Err(e) = r {
            errors.push(e.to_string())
        }
    };
    if s.resume.record {
        check(
            doc.ok_or_else(|| anyhow::anyhow!(tr("未找到任务记录")))
                .and_then(hub::open_doc),
        );
    }
    if s.resume.folder || s.resume.terminal {
        let root = doc.and_then(|p| p.ancestors().nth(3)).unwrap_or(&base.path);
        if let Err(e) = launcher::validate(base, s) {
            check(Err(e));
            return errors;
        } else if s.resume.folder {
            check(launcher::open_folder(root));
        }
        #[cfg(any(target_os = "macos", windows))]
        if s.resume.terminal
            && root.is_dir()
            && dunce::canonicalize(root).as_deref().ok() == Some(root)
        {
            check(crate::terminal::open_terminal(
                root,
                &base.task_title,
                &s.ai,
            ));
        }
    }
    if s.resume.links {
        for link in web {
            check(open_web(link));
        }
    }
    errors
}
