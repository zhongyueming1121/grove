//! Edit only the per-worktree iteration. Never write a Git ref or project file.
use crate::{
    config::Settings,
    launcher,
    model::{Tag, Tree},
};
use crate::{i18n::tr, tr_format};
use anyhow::{Context, Result, bail, ensure};
use serde::{
    Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::value::RawValue;
use std::{
    collections::HashSet,
    fmt,
    io::{ErrorKind, Write},
};
use tempfile::NamedTempFile;

const BOM: &[u8] = b"\xef\xbb\xbf";
const FILE: &str = "worktree-label.json";

// Keep extension values, including numbers outside the range of JSON's f64
// representation, in their original JSON form. Reject ambiguous duplicate keys.
struct Fields;
impl<'de> Visitor<'de> for Fields {
    type Value = Vec<(String, &'de RawValue)>;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(tr("工作树标签对象"))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut keys = HashSet::new();
        let mut fields = vec![];
        while let Some((key, value)) = map.next_entry::<String, &RawValue>()? {
            if !keys.insert(key.clone()) {
                return Err(serde::de::Error::custom(tr("标签存在重复字段，请先核对")));
            }
            fields.push((key, value));
        }
        Ok(fields)
    }
}
fn fields(bytes: &[u8]) -> Result<Vec<(String, &RawValue)>> {
    let mut parser = serde_json::Deserializer::from_slice(bytes.strip_prefix(BOM).unwrap_or(bytes));
    let result = parser.deserialize_map(Fields)?;
    parser.end()?;
    Ok(result)
}

fn read(tree: &Tree) -> Result<Option<Vec<u8>>> {
    match Tag::read_raw(&tree.git) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(ErrorKind::NotFound) => Ok(None),
        Err(e) => bail!(tr_format!(
            "标签不可读、过大或不是普通文件（{e}）",
            "Label is unreadable, too large or not a regular file ({e})"
        )),
    }
}

pub fn input(value: &str) -> Result<&str> {
    ensure!(
        !value.chars().any(char::is_control),
        tr("迭代必须为单行文本")
    );
    let value = value.trim();
    ensure!(!value.is_empty(), tr("请输入迭代，或选择「清除指定」"));
    ensure!(value.chars().count() <= 128, tr("迭代最多 128 个字符"));
    Ok(value)
}

/// The original bytes are retained for this editor session only.
#[derive(Clone)]
pub struct Snapshot {
    tree: Tree,
    original: Option<Vec<u8>>,
    has_key: bool,
}
impl Snapshot {
    pub fn prepare(tree: &Tree, settings: &Settings) -> Result<Self> {
        ensure!(!tree.unverified, tr("工作树尚未核实，请重新扫描"));
        launcher::validate(tree, settings)?;
        ensure!(
            !tree.path.join(".git").symlink_metadata()?.is_symlink(),
            tr("Git 目录为符号链接，无法写入")
        );
        let original = read(tree)?;
        let has_key = if let Some(raw) = &original {
            let current = Tag::parse(raw.strip_prefix(BOM).unwrap_or(raw), &tree.reference());
            match &current {
                Tag::Valid(_) | Tag::Partial(_) => (),
                Tag::Stale(_) => bail!(tr("标签引用与当前检出不符，请先核对")),
                _ => bail!(tr_format!(
                    "标签{}，请先修复",
                    "Label issue ({}). Fix it first.",
                    current.status()
                )),
            }
            ensure!(tree.tag == current, tr("标签已变化，请刷新后重试"));
            fields(raw)?.iter().any(|(key, _)| key == "iteration")
        } else {
            ensure!(
                matches!(tree.tag, Tag::Missing),
                tr("标签已移除，请刷新后重试")
            );
            false
        };
        Ok(Self {
            tree: tree.clone(),
            original,
            has_key,
        })
    }
    pub fn changes(&self, value: Option<&str>) -> bool {
        match value {
            None => self.has_key,
            Some(next) => next != self.tree.tag.explicit_iteration(),
        }
    }
    fn render(&self, value: Option<&str>) -> Result<Vec<u8>> {
        let mut out = vec![];
        if let Some(bytes) = &self.original {
            if bytes.starts_with(BOM) {
                out.extend_from_slice(BOM);
            }
            write!(out, "{{")?;
            for (n, (key, raw)) in fields(bytes)?
                .into_iter()
                .filter(|(k, _)| k != "iteration")
                .enumerate()
            {
                if n != 0 {
                    out.push(b',');
                }
                write!(out, "\n  {}: {}", serde_json::to_string(&key)?, raw.get())?;
            }
        } else {
            write!(
                out,
                "{{\n  \"version\": 1,\n  \"ref\": {}",
                serde_json::to_string(&self.tree.reference())?
            )?;
        }
        if let Some(v) = value {
            write!(out, ",\n  \"iteration\": {}", serde_json::to_string(v)?)?;
        }
        out.extend_from_slice(b"\n}\n");
        ensure!(out.len() <= 1024 * 1024, tr("修改后的标签超过 1 MiB"));
        Ok(out)
    }
    fn unchanged(&self, settings: &Settings) -> Result<()> {
        launcher::validate(&self.tree, settings)?;
        ensure!(
            read(&self.tree)? == self.original,
            tr("编辑期间标签已变化，未覆盖，请重新载入")
        );
        Ok(())
    }
    /// None explicitly removes the key. An empty input is never interpreted as a clear.
    pub fn save(&self, settings: &Settings, value: Option<&str>) -> Result<Tag> {
        let value = value.map(input).transpose()?;
        let tree = &self.tree;
        let path = tree.git.join(FILE);
        self.unchanged(settings)?;
        if !self.changes(value) {
            return Ok(tree.tag.clone());
        }
        let out = self.render(value)?;
        let parsed = Tag::parse(out.strip_prefix(BOM).unwrap_or(&out), &tree.reference());
        ensure!(
            matches!(parsed, Tag::Valid(_) | Tag::Partial(_))
                && parsed.explicit_iteration() == value.unwrap_or_default(),
            tr("无法校验新标签")
        );
        // Serialize concurrent Grove windows without leaving lock files in Git.
        #[cfg(unix)]
        let _lock = {
            let dir = std::fs::File::open(&tree.git)?;
            dir.try_lock().context(tr("其他窗口正在编辑，请稍后重试"))?;
            dir
        };
        #[cfg(windows)]
        let _lock = {
            use std::os::windows::fs::OpenOptionsExt;
            // Locking the label itself would block atomic replacement. This
            // exclusive handle disappears even if the editing process exits.
            const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
            std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .share_mode(0)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
                .open(tree.git.join("grove-iteration.lock"))
                .context(tr("无法取得标签写入锁，请检查权限或稍后重试"))?
        };
        let mut tmp =
            NamedTempFile::new_in(&tree.git).context(tr("无法在 Git 私有目录创建临时文件"))?;
        tmp.write_all(&out)?;
        if self.original.is_some() {
            let meta = path.symlink_metadata()?;
            ensure!(
                meta.is_file() && !meta.permissions().readonly(),
                tr("标签只读或不是普通文件")
            );
            tmp.as_file().set_permissions(meta.permissions())?;
        }
        tmp.as_file().sync_all()?;
        self.unchanged(settings)?;
        if self.original.is_none() {
            tmp.persist_noclobber(&path)
                .context(tr("无法新建标签，文件可能已存在"))?;
        } else {
            tmp.persist(&path).context(tr("替换标签失败"))?;
        }
        ensure!(
            read(tree)?.as_deref() == Some(out.as_slice()),
            tr("写入后标签已变化，请重新核对")
        );
        launcher::validate(tree, settings).context(tr("写入后工作树已变化，请重新扫描"))?;
        Ok(parsed)
    }
}
