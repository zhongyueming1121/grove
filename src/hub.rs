use crate::i18n::tr;
use crate::{config::Settings, model::Tree};
use anyhow::{Result, ensure};
use std::path::{Path, PathBuf};

pub fn documents(rows: &[&Tree], s: &Settings) -> Vec<PathBuf> {
    for t in rows {
        if t.task.is_empty()
            || Path::new(&t.task).file_name().and_then(|f| f.to_str()) != Some(&t.task)
        {
            continue;
        }
        let direct = t
            .path
            .ancestors()
            .take_while(|p| s.includes(p) || *p == t.path);
        let linked = t
            .via
            .iter()
            .flat_map(|p| p.ancestors().take_while(|parent| s.includes(parent)));
        for root in direct.chain(linked) {
            let dir = root.join("tasks").join(&t.task);
            if !dir
                .join("task.md")
                .symlink_metadata()
                .is_ok_and(|f| f.is_file())
                || !dunce::canonicalize(&dir).is_ok_and(|p| p == dir)
            {
                continue;
            }
            if let Ok(files) = dir.read_dir() {
                let mut result: Vec<_> = files
                    .flatten()
                    .filter(|f| f.file_type().is_ok_and(|m| m.is_file()))
                    .map(|f| f.path())
                    .filter(|p| p.extension().is_some_and(|e| e == "md"))
                    .collect();
                result.sort_by_key(|p| (p.file_name().is_none_or(|f| f != "task.md"), p.clone()));
                return result;
            }
        }
    }
    vec![]
}
pub fn open_doc(path: &Path) -> Result<()> {
    ensure!(
        path.extension().is_some_and(|e| e == "md")
            && path.is_file()
            && dunce::canonicalize(path)? == path,
        tr("文档已移动，请重新选择任务")
    );
    crate::launcher::open_folder(path)
}
