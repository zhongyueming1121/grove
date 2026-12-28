use super::{spawn, valid_app};
use crate::i18n::tr;
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
    env,
    path::{Path, PathBuf},
    process::Command,
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY},
};

const APPS: &[(&str, &str)] = &[
    ("IntelliJ IDEA", "idea64.exe"),
    ("GoLand", "goland64.exe"),
    ("CLion", "clion64.exe"),
    ("WebStorm", "webstorm64.exe"),
    ("PyCharm", "pycharm64.exe"),
    ("RustRover", "rustrover64.exe"),
    ("Rider", "rider64.exe"),
    ("PhpStorm", "phpstorm64.exe"),
    ("Visual Studio Code", "Code.exe"),
    ("Cursor", "Cursor.exe"),
    ("Zed", "Zed.exe"),
    ("Sublime Text", "sublime_text.exe"),
    ("Visual Studio", "devenv.exe"),
    ("Notepad++", "notepad++.exe"),
    ("Windsurf", "Windsurf.exe"),
    ("Android Studio", "studio64.exe"),
];
type Apps = BTreeMap<String, PathBuf>;

fn register(apps: &mut Apps, path: PathBuf) {
    if let Some(file) = path.file_name()
        && let Some((name, _)) = APPS.iter().find(|(_, exe)| file.eq_ignore_ascii_case(exe))
        && valid_app(&path)
    {
        apps.entry((*name).to_owned()).or_insert(path);
    }
}
fn registry(apps: &mut Apps, root: &RegKey, flags: u32) {
    if let Ok(paths) = root.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\App Paths",
        flags,
    ) {
        for (_, exe) in APPS {
            if let Ok(k) = paths.open_subkey_with_flags(exe, flags)
                && let Ok(s) = k.get_value::<String, _>("")
            {
                register(apps, s.trim_matches('"').into());
            }
        }
    }
    // Uninstall records also cover installations on other drives.
    if let Ok(uninstall) = root.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        flags,
    ) {
        for id in uninstall.enum_keys().flatten() {
            let Ok(k) = uninstall.open_subkey_with_flags(id, flags) else {
                continue;
            };
            if let Ok(s) = k.get_value::<String, _>("DisplayIcon") {
                let path = s
                    .rsplit_once(',')
                    .filter(|(_, n)| n.trim().parse::<i32>().is_ok())
                    .map_or(s.as_str(), |(p, _)| p);
                register(apps, path.trim().trim_matches('"').into());
            }
            if let (Ok(name), Ok(dir)) = (
                k.get_value::<String, _>("DisplayName"),
                k.get_value::<String, _>("InstallLocation"),
            ) && let Some((_, exe)) = APPS.iter().find(|(app, _)| name.contains(app))
            {
                let base = Path::new(dir.trim_matches('"'));
                register(apps, base.join(exe));
                register(apps, base.join("bin").join(exe));
            }
        }
    }
}
pub fn installed() -> Apps {
    let mut apps = Apps::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            registry(&mut apps, &RegKey::predef(hive), KEY_READ | view);
        }
    }
    let local = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let programs = local.iter().map(|d| d.join("Programs")).chain(
        ["ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(env::var_os)
            .map(PathBuf::from),
    );
    for base in programs {
        for (folder, exe) in [
            ("Microsoft VS Code", "Code.exe"),
            ("Cursor", "Cursor.exe"),
            ("Zed/bin", "zed.exe"),
            ("Sublime Text", "sublime_text.exe"),
            ("Windsurf", "Windsurf.exe"),
        ] {
            register(&mut apps, base.join(folder).join(exe));
        }
        for dir in [base.join("JetBrains"), base] {
            for product in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = product.file_name().to_string_lossy().to_lowercase();
                for (app, exe) in APPS {
                    if name.starts_with(&app.to_lowercase()) {
                        register(&mut apps, product.path().join("bin").join(exe));
                    }
                }
            }
        }
    }
    if let Some(local) = local {
        let toolbox = local.join("JetBrains/Toolbox/apps");
        for entry in walkdir::WalkDir::new(toolbox)
            .max_depth(5)
            .into_iter()
            .filter_entry(|e| e.depth() < 4 || e.file_name() == "bin" || !e.file_type().is_dir())
            .flatten()
        {
            if entry.file_type().is_file() {
                register(&mut apps, entry.into_path());
            }
        }
    }
    apps
}
pub(super) fn launch_app(app: &str, target: &Path) -> Result<()> {
    let program = if Path::new(app).is_absolute() {
        PathBuf::from(app)
    } else {
        installed()
            .remove(app)
            .context(tr("未检测到此应用，请在设置中选择 .exe 文件"))?
    };
    ensure!(valid_app(&program), tr("应用已移动，请重新选择 .exe 文件"));
    spawn(&program, &[super::display(target)])
}
fn explorer(target: &Path, select: bool) -> Result<()> {
    let mut command = Command::new(
        PathBuf::from(env::var_os("SystemRoot").context(tr("缺少 Windows 系统目录"))?)
            .join("explorer.exe"),
    );
    if select {
        command.arg("/select,");
    }
    command
        .arg(target)
        .spawn()
        .context(tr("无法启动文件资源管理器"))?;
    Ok(())
}
pub fn reveal(target: &Path) -> Result<()> {
    explorer(target, true)
}
pub fn open_folder(target: &Path) -> Result<()> {
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    if target.is_dir() {
        return explorer(target, false);
    }
    let name = target.to_str().context(tr("打开目标无效"))?;
    ensure!(
        !name.contains('\0')
            && ((target.is_absolute()
                && target.is_file()
                && target.extension().is_some_and(|v| v == "md"))
                || crate::sessions::deep_link(name).is_ok_and(|link| link == name)
                || crate::resume::valid_web(name)),
        tr("不支持的打开目标")
    );
    let wide: Vec<_> = target.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: wide is NUL-terminated and alive for the entire call. No command-line options.
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            windows_sys::w!("open"),
            wide.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!(
        result as isize > 32,
        tr("无法打开，请检查默认应用或协议关联")
    );
    Ok(())
}
