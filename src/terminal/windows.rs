//! Start a fresh console with an explicit working directory. Do not send keystrokes
//! to an existing terminal, or interpret a task title or directory as a command.
use super::*;
use crate::{i18n::tr, tr_format};
use std::os::windows::process::CommandExt;

pub fn ghostty_installed() -> bool {
    false
}

pub fn executable(tool: Tool) -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let npm = env::var_os("APPDATA").map(|d| PathBuf::from(d).join("npm"));
    let volta = env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Volta/bin"));
    find_cli(
        tool,
        env::split_paths(&path)
            .chain([config::home_dir().join(".local/bin")])
            .chain(npm)
            .chain(volta),
    )
}

fn find_cli(tool: Tool, dirs: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    dirs.filter(|dir| dir.is_absolute())
        .flat_map(|dir| {
            ["exe", "cmd", "bat"].map(|ext| dir.join(tool.command()).with_extension(ext))
        })
        .find(|file| file.is_file())
}

pub fn remembered(_: &[PathBuf]) -> Result<Vec<(PathBuf, String)>> {
    Ok(vec![])
}

pub fn existing(_: &[PathBuf]) -> Result<Vec<(PathBuf, String)>> {
    Ok(vec![])
}

pub fn focus(_: &Path, _: &str) -> Result<()> {
    anyhow::bail!(tr("Windows 终端请在工作树目录重新打开"))
}

fn console(root: &Path, session: Option<Session<'_>>) -> Result<Command> {
    let mut command = if let Some((_, exe, args)) = session {
        // CLI arguments are fixed switches and a validated UUID from terminal::args.
        // Command handles Windows batch shims without concatenating shell input.
        let mut c = Command::new(exe);
        c.env("PATH", command_path(exe)?).args(args);
        c
    } else {
        let system = env::var_os("SystemRoot").context(tr("缺少 Windows 系统目录"))?;
        let shell = PathBuf::from(system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        ensure!(
            shell.is_absolute() && shell.is_file(),
            tr("未找到 Windows PowerShell")
        );
        let mut c = Command::new(shell);
        c.args(["-NoLogo", "-NoProfile", "-NoExit"]);
        c
    };
    command.current_dir(root).creation_flags(0x00000010); // CREATE_NEW_CONSOLE
    Ok(command)
}

pub(super) fn start(
    root: &Path,
    _: &str,
    _: &Preferences,
    session: Option<Session<'_>>,
) -> Result<()> {
    let mut child = console(root, session)?
        .spawn()
        .context(tr("无法打开终端，请检查安装和工作目录"))?;
    std::thread::sleep(std::time::Duration::from_millis(65));
    if let Some(status) = child.try_wait()? {
        ensure!(
            status.success(),
            tr_format!(
                "终端启动失败，退出状态 {status}",
                "Terminal failed to start with exit status {status}"
            )
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn native_console_and_npm_resume_preserve_cwd_and_id() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("程序 & 工具");
        let root = tmp.path().join("工作树 & (测试) $foo");
        fs::create_dir(&dir).unwrap();
        fs::create_dir(&root).unwrap();
        let mut shell = console(&root, None).unwrap();
        assert_eq!(shell.get_current_dir(), Some(root.as_path()));
        assert!(
            shell
                .arg("-Command")
                .arg("exit 0")
                .status()
                .unwrap()
                .success()
        );
        fs::write(dir.join("gemini"), "unix shim").unwrap();
        fs::write(
            dir.join("gemini.cmd"),
            "@echo off\r\n>launch.txt echo %1 %2\r\n",
        )
        .unwrap();
        let exe = find_cli(Tool::Gemini, [PathBuf::from("."), dir.clone()].into_iter()).unwrap();
        assert_eq!(exe, dir.join("gemini.cmd"));
        let id = "00000001-1111-4222-8333-123456789abc";
        let link = Tool::Gemini
            .metadata(id, root.clone(), 1, false)
            .unwrap()
            .link;
        let argv = args(&link, false).unwrap();
        let mut cli = console(&root, Some((&link.id, &exe, &argv))).unwrap();
        assert!(cli.status().unwrap().success());
        assert_eq!(
            fs::read_to_string(root.join("launch.txt")).unwrap().trim(),
            format!("--resume {id}")
        );
        fs::write(dir.join("gemini.exe"), "").unwrap();
        assert_eq!(
            find_cli(Tool::Gemini, [dir.clone()].into_iter()).unwrap(),
            dir.join("gemini.exe")
        );
    }
}
