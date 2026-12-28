use crate::config::Settings;
use crate::{i18n::tr, tr_format};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub const AI_RULE: &str = "每次成功创建、首次接管或补标工作树时，在该树中运行 git rev-parse --absolute-git-dir，向返回目录写入 UTF-8 文件 worktree-label.json。每棵树一个 JSON 对象，填写 version（数字 1）、name（功能与职责）、purpose（一句话用途）、features（非空功能词数组）、ref（完整分支引用或分离时的完整提交号）。有任务号时填写 taskId，跨仓保持一致。已知任务目标时，用 taskName 简述用户要完成的事，同一任务跨仓同名，name 只写当前工作树的职责。任务号未知时不要编造。\n\n只有用户或任务记录明确指定迭代时才原样写入 iteration，禁止从分支名、目录、任务号或提交信息猜测。未知时省略，确认后补上。保留已有有效字段，冲突先核实。不要写时间、敏感信息或启动命令。写后回读，失败时报告目录和原因。";
pub fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Label {
    pub name: String,
    pub purpose: String,
    pub features: Vec<String>,
    #[serde(default, rename = "taskId")]
    pub task_id: String,
    #[serde(default, rename = "taskName", deserialize_with = "read_single_line")]
    pub task_name: String,
    #[serde(default, deserialize_with = "read_single_line")]
    pub iteration: String,
    #[serde(rename = "ref")]
    pub reference: String,
}
fn read_single_line<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_str()
        .filter(|s| !s.contains(['\n', '\r']))
        .unwrap_or("")
        .trim()
        .to_owned())
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Tag {
    #[default]
    Missing,
    Malformed,
    Unsupported,
    Unreadable,
    // A manually assigned iteration isn't a completed AI label.
    Partial(String),
    Stale(Label),
    Valid(Label),
}
impl Tag {
    pub fn parse(input: &[u8], reference: &str) -> Self {
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(input) else {
            return Self::Malformed;
        };
        match v["version"].as_u64() {
            Some(1) => (),
            Some(_) => return Self::Unsupported,
            None => return Self::Malformed,
        }
        if ["name", "purpose", "features", "taskId", "taskName"]
            .iter()
            .all(|k| v.get(k).is_none())
            && let Some(actual) = v["ref"].as_str().filter(|s| !s.trim().is_empty())
        {
            if actual != reference {
                return Self::Stale(Label {
                    reference: actual.to_owned(),
                    ..Default::default()
                });
            }
            return Self::Partial(
                v["iteration"]
                    .as_str()
                    .filter(|s| !s.contains(['\n', '\r']))
                    .unwrap_or_default()
                    .trim()
                    .into(),
            );
        }
        let Ok(l) = serde_json::from_value::<Label>(v) else {
            return Self::Malformed;
        };
        if [&l.name, &l.purpose, &l.reference]
            .iter()
            .any(|s| s.trim().is_empty())
            || l.features.is_empty()
            || l.features.iter().any(|s| s.trim().is_empty())
        {
            return Self::Malformed;
        }
        if reference != l.reference {
            Self::Stale(l)
        } else {
            Self::Valid(l)
        }
    }
    pub fn load(dir: &Path, reference: &str) -> Self {
        match Self::read_file(dir) {
            Ok(data) => Self::parse(&data, reference),
            Err(std::io::ErrorKind::NotFound) => Self::Missing,
            Err(_) => Self::Unreadable,
        }
    }
    pub fn read_file(dir: &Path) -> Result<Vec<u8>, std::io::ErrorKind> {
        let mut data = Self::read_raw(dir)?;
        if data.starts_with(b"\xef\xbb\xbf") {
            data.drain(..3);
        }
        Ok(data)
    }
    pub(crate) fn read_raw(dir: &Path) -> Result<Vec<u8>, std::io::ErrorKind> {
        let p = dir.join("worktree-label.json");
        match p.symlink_metadata() {
            Err(e) => return Err(e.kind()),
            Ok(m) if m.is_file() => (),
            _ => return Err(std::io::ErrorKind::InvalidInput),
        }
        let mut data = vec![];
        if fs::File::open(&p)
            .and_then(|f| f.take(1024 * 1024 + 1).read_to_end(&mut data))
            .is_err()
            || data.len() > 1024 * 1024
        {
            return Err(std::io::ErrorKind::InvalidData);
        }
        Ok(data)
    }
    pub fn status(&self) -> &'static str {
        match self {
            Self::Missing => tr("未标注"),
            Self::Partial(_) => tr("待补标"),
            Self::Malformed => tr("格式错误"),
            Self::Unsupported => tr("版本不支持"),
            Self::Unreadable => tr("无法读取"),
            Self::Stale(_) => tr("待复核"),
            Self::Valid(_) => tr("已标注"),
        }
    }
    pub fn explicit_iteration(&self) -> &str {
        match self {
            Self::Partial(value) => value,
            Self::Valid(l) => &l.iteration,
            _ => "",
        }
    }
    pub fn valid(&self) -> Option<&Label> {
        if let Self::Valid(l) = self {
            Some(l)
        } else {
            None
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tree {
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub via: Option<PathBuf>,
    /// For a nested repository, the verified external worktree that contains it.
    #[serde(default)]
    pub container: Option<PathBuf>,
    #[serde(default)]
    pub task_source: String,
    #[serde(default)]
    pub task_hint: String,
    #[serde(default)]
    pub task_group: String,
    /// Persistent identity includes the workspace even when the current scan
    /// can abbreviate task_key() to a unique task ID.
    #[serde(default)]
    pub task_identity: String,
    #[serde(default)]
    pub qualifier: String,
    pub path: PathBuf,
    pub git: PathBuf,
    pub repo: String,
    #[serde(default)]
    pub repo_display: String,
    pub branch: String,
    pub sha: String,
    pub changed: Option<i64>,
    pub created: Option<i64>,
    pub main: bool,
    pub task: String,
    pub task_title: String,
    #[serde(default)]
    pub record_title: String,
    #[serde(default)]
    pub task_conflict: bool,
    /// Canonical Git common directory, shared by linked trees but not by clones.
    pub common: PathBuf,
    pub detected: String,
    pub modules: Vec<String>,
    pub tag: Tag,
    pub identity: u64,
    /// Local Git state is a scan result, never a label or a durable preference.
    #[serde(skip)]
    pub changes: crate::changes::Changes,
    #[serde(skip)]
    pub unverified: bool,
    /// A verified checkout may still have an outstanding index/reflog read.
    #[serde(skip)]
    pub checking: bool,
}
impl Tree {
    pub fn repo_label(&self) -> &str {
        if self.repo_display.is_empty() {
            &self.repo
        } else {
            &self.repo_display
        }
    }
    pub fn reference(&self) -> String {
        if self.branch.is_empty() {
            self.sha.clone()
        } else {
            format!("refs/heads/{}", self.branch)
        }
    }
    pub fn short(&self) -> &str {
        self.sha.get(..8).unwrap_or(&self.sha)
    }
    pub fn revision(&self) -> &str {
        if self.branch.is_empty() {
            self.short()
        } else {
            &self.branch
        }
    }
    pub fn title(&self) -> String {
        self.tag.valid().map(|l| l.name.clone()).unwrap_or_else(|| {
            format!(
                "{} · {}",
                if self.qualifier.is_empty() {
                    self.repo_label()
                } else {
                    &self.qualifier
                },
                self.revision()
            )
        })
    }
    pub fn iteration(&self, fallback: bool) -> (&str, &'static str) {
        let value = self.tag.explicit_iteration();
        if !value.is_empty() {
            return (value, tr("标签 · iteration"));
        }
        self.inferred_iteration(fallback)
    }
    pub fn inferred_iteration(&self, fallback: bool) -> (&str, &'static str) {
        if fallback
            && let Some((v, _)) = self.branch.split_once('/')
            && v.split('.').count() == 4
            && v.split('.')
                .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        {
            return (v, tr("分支前缀"));
        }
        ("", tr("未标明"))
    }
    pub fn patch_prompt(&self) -> String {
        tr_format!(
            "请补标工作树 {}\n当前版本 {}\n\n{}",
            "Label this worktree {}\nCurrent revision {}\n\n{}",
            self.path.display(),
            self.reference(),
            tr(AI_RULE)
        )
    }
    pub fn stamp(&self, created: bool) -> Option<i64> {
        if created { self.created } else { self.changed }
    }
    pub fn id(&self) -> String {
        display(&self.path)
    }
    pub fn repository(&self) -> &str {
        if self.project.is_empty() {
            self.local_key()
        } else {
            &self.project
        }
    }
    pub fn local_key(&self) -> &str {
        self.common.to_str().unwrap_or_default()
    }
    pub fn task_key(&self) -> &str {
        if self.task_group.is_empty() {
            &self.task
        } else {
            &self.task_group
        }
    }
    pub fn in_scope(&self, s: &Settings) -> bool {
        s.includes(&self.path)
            || s.linked
                && !s.excluded_path(&self.path)
                && self.via.as_ref().is_some_and(|p| s.includes(p))
                && self.container.as_ref().is_none_or(|p| {
                    s.nested
                        && self.path.strip_prefix(p).is_ok_and(|rel| {
                            (1..=s.nested_depth.clamp(1, 12)).contains(&rel.components().count())
                        })
                })
    }
    pub fn language<'a>(&'a self, s: &'a Settings) -> &'a str {
        s.repo_types
            .get(self.repository())
            .or_else(|| s.repo_types.get(self.local_key()))
            .map_or(&self.detected, String::as_str)
    }
}
