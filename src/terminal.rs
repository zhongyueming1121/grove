//! Use fixed commands and argv. Never send input to an existing shell.
use crate::{
    config, launcher,
    sessions::{Link, Preferences, Tool, deep_link},
};
use crate::{i18n::tr, tr_format};
use anyhow::{Context, Result, ensure};
use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[cfg(not(windows))]
#[path = "terminal/macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "terminal/windows.rs"]
mod platform;
pub use platform::*;

pub fn args(link: &Link, desktop: bool) -> Result<Vec<String>> {
    let tool = link.tool();
    ensure!(tool.key(link.uuid())? == link.id, tr("会话 ID 无效"));
    let id = link.uuid().to_owned();
    Ok(match tool {
        Tool::Codex if desktop => vec![deep_link(&id)?],
        Tool::Codex => vec!["resume".into(), id],
        Tool::Claude if desktop => vec!["--desktop".into(), "--resume".into(), id],
        Tool::Claude | Tool::Gemini => vec!["--resume".into(), id],
        Tool::Antigravity => vec!["--conversation".into(), id],
    })
}
fn command_path(exe: &Path) -> Result<std::ffi::OsString> {
    let dir = exe.parent().context(tr("程序路径无效"))?;
    let path = env::var_os("PATH").unwrap_or_default();
    Ok(env::join_paths(std::iter::once(dir.to_owned()).chain(
        env::split_paths(&path).filter(|p| p.is_absolute()),
    ))?)
}
pub fn open(link: &Link, root: Option<&Path>, title: &str, prefs: &Preferences) -> Result<()> {
    let tool = link.tool();
    let desktop = prefs.desktop(tool);
    let argv = args(link, desktop)?;
    if desktop && tool == Tool::Codex {
        return launcher::open_folder(Path::new(&argv[0]));
    }
    let exe = executable(tool).with_context(|| {
        tr_format!(
            "找不到 {} 命令，请检查安装",
            "{} not found. Check the installation.",
            tool.command()
        )
    })?;
    if desktop {
        let mut cmd = Command::new(&exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.env("PATH", command_path(&exe)?)
            .args(argv)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(dir) = root {
            cmd.current_dir(dir);
        }
        ensure!(
            cmd.status()?.success(),
            tr("无法恢复 Claude Desktop 会话，请检查登录或改用终端")
        );
        return Ok(());
    }
    let root = root.context(tr("工作树未找到，请重新扫描或指定项目"))?;
    launch(root, title, prefs, Some((&link.id, &exe, &argv)))
}

type Session<'a> = (&'a str, &'a Path, &'a [String]);
fn launch(
    root: &Path,
    title: &str,
    prefs: &Preferences,
    session: Option<Session<'_>>,
) -> Result<()> {
    ensure!(
        root.is_absolute() && root.is_dir() && dunce::canonicalize(root)? == root,
        tr("工作树已变化，请重新扫描")
    );
    platform::start(root, title, prefs, session)
}

pub fn open_terminal(root: &Path, title: &str, prefs: &Preferences) -> Result<()> {
    launch(root, title, prefs, None)
}
