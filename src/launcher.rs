use crate::{
    config::Settings,
    model::{Tree, display},
    scan::inspect,
};
use crate::{i18n::tr, tr_format};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{installed, open_folder, reveal};
#[cfg(windows)]
pub const FILE_MANAGER: &str = "文件资源管理器";
#[cfg(not(windows))]
pub const FILE_MANAGER: &str = "访达";
pub const REVEAL: &str = if cfg!(windows) {
    "在文件资源管理器中显示"
} else {
    "在访达中显示"
};
pub const APP_EXT: &str = if cfg!(windows) { "exe" } else { "app" };
pub fn valid_app(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(APP_EXT))
        && if cfg!(windows) {
            path.is_file()
        } else {
            path.join("Contents/Info.plist").is_file()
        }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}
impl CommandSpec {
    pub fn expanded(&self, target: &Path) -> Result<Vec<String>> {
        ensure!(
            self.program.is_absolute() && self.program.is_file(),
            tr("启动程序不存在，请重新选择")
        );
        #[cfg(windows)]
        ensure!(valid_app(&self.program), tr("请指定 .exe 可执行文件"));
        ensure!(
            self.args.iter().any(|a| a.contains("{path}")),
            tr_format!("参数中须包含 {{path}}", "Arguments must include {{path}}")
        );
        Ok(self
            .args
            .iter()
            .map(|a| a.replace("{path}", &display(target)))
            .collect())
    }
}
#[cfg(not(windows))]
pub fn installed() -> std::collections::BTreeMap<String, PathBuf> {
    let mut apps = std::collections::BTreeMap::new();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    for dir in [
        PathBuf::from("/System/Applications"),
        PathBuf::from("/Applications"),
        home.join("Applications"),
    ] {
        for entry in walkdir::WalkDir::new(dir)
            .max_depth(3)
            .into_iter()
            .filter_entry(|e| e.file_name() != "Contents")
            .flatten()
        {
            let p = entry.path();
            if p.extension().is_some_and(|s| s == "app")
                && let Some(n) = p.file_stem().and_then(|s| s.to_str())
            {
                apps.insert(n.into(), p.to_owned());
            }
        }
    }
    apps
}
pub fn validate(t: &Tree, s: &Settings) -> Result<PathBuf> {
    crate::scan::check_link(t, s)?;
    ensure!(
        dunce::canonicalize(&t.path)? == t.path,
        tr("工作树已移走或不在扫描范围内")
    );
    let actual = inspect(&t.path).context(tr("工作树失效，请重新扫描"))?;
    ensure!(
        actual.git == t.git
            && actual.common == t.common
            && actual.repository() == t.repository()
            && actual.identity == t.identity
            && actual.reference() == t.reference(),
        tr("工作树或代码版本已变化，请重新扫描")
    );
    Ok(t.path.clone())
}
#[cfg(not(windows))]
pub fn reveal(p: &Path) -> Result<()> {
    open_os(&["-R"], p)
}
#[cfg(not(windows))]
pub fn open_folder(p: &Path) -> Result<()> {
    open_os(&[], p)
}
#[cfg(not(windows))]
fn open_os(args: &[&str], target: &Path) -> Result<()> {
    let output = Command::new("/usr/bin/open")
        .args(args)
        .arg(target)
        .output()?;
    if !output.status.success() {
        anyhow::bail!(tr_format!(
            "无法打开，请改选应用。{}",
            "Cannot open. Choose another app. {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
    Ok(())
}
pub fn launch(t: &Tree, s: &Settings, app: &str) -> Result<PathBuf> {
    let target = validate(t, s)?;
    if app == FILE_MANAGER {
        reveal(&target)?
    } else if let Some(cmd) = s.commands.get(app) {
        let args = cmd.expanded(&target)?;
        spawn(&cmd.program, &args)?;
    } else {
        ensure!(!app.trim().is_empty(), tr("请先选择应用"));
        #[cfg(windows)]
        windows::launch_app(app, &target)?;
        #[cfg(not(windows))]
        {
            if Path::new(app).is_absolute() {
                ensure!(valid_app(Path::new(app)), tr("未找到应用，请改选"))
            }
            open_os(&["-a", app], &target)?
        }
    }
    Ok(target)
}
pub(crate) fn background_cli(program: &str) -> Result<Command> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Avoid the Windows executable search in the current working directory.
        let dirs = std::env::var_os("PATH").unwrap_or_default();
        let name = format!("{program}.exe");
        let exe = std::env::split_paths(&dirs)
            .filter(|p| p.is_absolute())
            .map(|p| p.join(&name))
            .find(|p| p.is_file())
            .with_context(|| tr_format!("未在 PATH 中找到 {name}", "{name} not found in PATH"))?;
        let mut command = Command::new(exe);
        command.creation_flags(0x08000000);
        Ok(command)
    }
    #[cfg(not(windows))]
    {
        Ok(Command::new(program))
    }
}
fn spawn(program: &Path, args: &[String]) -> Result<()> {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW for CLI helpers
    }
    let mut child = command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::sleep(std::time::Duration::from_millis(65));
    if let Some(status) = child.try_wait()? {
        ensure!(
            status.success(),
            tr_format!(
                "程序拒绝打开，退出状态 {status}",
                "App refused to open. Exit status {status}"
            )
        )
    } else {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}
