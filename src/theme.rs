use crate::config::{Map, Settings};
use crate::i18n::tr;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path};
pub const KEYS: [&str; 12] = [
    "sidebar",
    "surface",
    "text",
    "secondary",
    "border",
    "accent",
    "link",
    "selection",
    "selectionText",
    "iteration1",
    "iteration2",
    "iteration3",
];
pub const NAMES: [&str; 12] = [
    "侧栏",
    "列表背景",
    "正文",
    "辅助文字",
    "分隔线",
    "强调色",
    "链接",
    "选中行",
    "选中文字",
    "迭代一",
    "迭代二",
    "迭代三",
];
pub const PRESETS: [(&str, &str); 6] = [
    (
        "瓷白",
        "EEEEEF FFFFFF 222225 68686E D5D5D8 8653C3 2468B2 222225 FFFFFF 3865A3 167566 96621D",
    ),
    (
        "雾蓝",
        "E5ECF4 F9FBFE 1B314B 50657A C9D5E4 366699 175AA5 29577F F3F9FF 40669B 137162 885625",
    ),
    (
        "暖砂",
        "EEE6D8 FFFBF3 3D332B 766556 DACFBE A05234 88521B 75452F FFFAF4 2D6182 30704C 985210",
    ),
    (
        "石墨",
        "191A1C 252628 EEEEF0 B4B4BB 3E3F43 BE96EE 8EBEFA DADBDD 17181A 92BAFF 75CEBD E4B476",
    ),
    (
        "松林",
        "142522 1B302B E2F1E8 AAC3B9 39544B 73D5B6 89D7F4 9CD5BD 142A22 91C7FF 8EDBB6 F1BA85",
    ),
    (
        "暮紫",
        "201C2C 2B273C F0ECFA C6BADA 493F5F C6A3FF ABCAFE D4B9F1 34213F A3CEFF 98DCC2 F0B780",
    ),
];
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Theme {
    pub version: u8,
    pub name: String,
    pub mode: String,
    pub colors: Map<String>,
}
pub fn hex(v: &str) -> Option<u32> {
    v.strip_prefix('#')
        .filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|v| u32::from_str_radix(v, 16).ok())
}
pub fn read(p: &Path) -> Result<Theme> {
    ensure!(p.symlink_metadata()?.is_file(), tr("需要普通文件"));
    let mut buf = Vec::new();
    fs::File::open(p)?.take(65537).read_to_end(&mut buf)?;
    ensure!(buf.len() <= 65536, tr("超过 64 KB"));
    let v: Theme = serde_json::from_slice(buf.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&buf))?;
    ensure!(
        v.version == 1 && matches!(v.mode.as_str(), "dark" | "light") && !v.name.trim().is_empty(),
        tr("主题版本或名称无效")
    );
    ensure!(
        v.colors
            .iter()
            .all(|(k, v)| KEYS.contains(&k.as_str()) && hex(v).is_some()),
        tr("颜色字段无效")
    );
    Ok(v)
}
pub fn load(dir: &Path, s: &mut Settings) -> Vec<String> {
    let mut errors = vec![];
    let files = match fs::read_dir(dir) {
        Ok(f) => f,
        Err(e) => return vec![e.to_string()],
    };
    for e in files.flatten() {
        let id = e.file_name().to_string_lossy().into_owned();
        if !id.ends_with(".theme.json") {
            continue;
        }
        match read(&e.path()) {
            Ok(theme) => {
                s.themes.insert(id, theme);
            }
            Err(e) => errors.push(format!("{id} · {e}")),
        }
    }
    errors
}
pub fn resolve(s: &Settings, dark: bool) -> (String, Theme, [u32; 12]) {
    let id = if s.theme == "跟随系统" {
        if dark { "石墨" } else { "瓷白" }
    } else {
        &s.theme
    };
    resolve_id(s, dark, id)
}
pub fn resolve_id(s: &Settings, dark: bool, id: &str) -> (String, Theme, [u32; 12]) {
    let custom = s.themes.get(id);
    let idx = PRESETS.iter().position(|(key, _)| *key == id).unwrap_or(
        if custom.map_or(dark, |t| t.mode == "dark") {
            3
        } else {
            0
        },
    );
    let (name, preset) = PRESETS[idx];
    let mut palette = [0; 12];
    let mut theme = Theme {
        version: 1,
        name: custom.map_or_else(|| name.to_owned(), |t| t.name.clone()),
        mode: if idx >= 3 { "dark" } else { "light" }.into(),
        colors: Map::new(),
    };
    for (i, base) in preset.split_whitespace().enumerate() {
        let key = KEYS[i];
        let value = s
            .colors
            .get(id)
            .and_then(|v| v.get(key))
            .or_else(|| custom.and_then(|v| v.colors.get(key)))
            .and_then(|v| hex(v))
            .unwrap_or_else(|| u32::from_str_radix(base, 16).unwrap());
        palette[i] = value;
        theme.colors.insert(key.into(), format!("#{value:06X}"));
    }
    (id.into(), theme, palette)
}
