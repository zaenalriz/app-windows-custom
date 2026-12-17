use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::icons;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct PinnedApp {
    pub id: String,
    pub name: String,
    pub target: String,
    #[serde(default)]
    pub args: Option<String>,
    #[serde(default)]
    pub match_exe: String,
    #[serde(default)]
    pub icon_source: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct AppConfig {
    pub hide_taskbar: bool,
    pub show_search_pill: bool,
    pub weather_city: String,
    pub pinned_apps: Vec<PinnedApp>,
}

#[derive(Clone, Serialize, Debug)]
pub struct SearchableApp {
    pub name: String,
    pub path: String,
    pub icon: Option<String>,
}

fn config_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("StepAside").join("config.json")
}

fn first_existing(candidates: &[&str]) -> Option<String> {
    for c in candidates {
        let expanded = expand_env(c);
        if Path::new(&expanded).exists() {
            return Some(expanded);
        }
    }
    None
}

fn expand_env(input: &str) -> String {
    let mut out = input.to_string();
    for var in ["LOCALAPPDATA", "APPDATA", "PROGRAMFILES", "PROGRAMFILES(X86)", "WINDIR", "USERPROFILE"] {
        let token = format!("%{}%", var);
        if out.contains(&token) {
            if let Ok(val) = std::env::var(var) {
                out = out.replace(&token, &val);
            }
        }
    }
    out
}

pub fn default_config() -> AppConfig {
    let mut pinned = Vec::new();

    // Microsoft Edge
    if let Some(edge) = first_existing(&[
        r"%PROGRAMFILES(X86)%\Microsoft\Edge\Application\msedge.exe",
        r"%PROGRAMFILES%\Microsoft\Edge\Application\msedge.exe",
    ]) {
        pinned.push(PinnedApp {
            id: "edge".into(),
            name: "Microsoft Edge".into(),
            target: edge.clone(),
            args: None,
            match_exe: "msedge.exe".into(),
            icon_source: Some(edge),
        });
    }

    // File Explorer
    let explorer = expand_env(r"%WINDIR%\explorer.exe");
    pinned.push(PinnedApp {
        id: "explorer".into(),
        name: "File Explorer".into(),
        target: explorer.clone(),
        args: None,
        match_exe: "explorer.exe".into(),
        icon_source: Some(explorer),
    });

    // Calculator
    let calc = expand_env(r"%WINDIR%\System32\calc.exe");
    pinned.push(PinnedApp {
        id: "calc".into(),
        name: "Calculator".into(),
        target: calc.clone(),
        args: None,
        match_exe: "calculatorapp.exe".into(),
        icon_source: Some(calc),
    });

    // Paint / Photos
    let paint = expand_env(r"%WINDIR%\System32\mspaint.exe");
    pinned.push(PinnedApp {
        id: "paint".into(),
        name: "Paint".into(),
        target: paint.clone(),
        args: None,
        match_exe: "mspaint.exe".into(),
        icon_source: Some(paint),
    });

    // Notepad
    let notepad = expand_env(r"%WINDIR%\System32\notepad.exe");
    pinned.push(PinnedApp {
        id: "notepad".into(),
        name: "Notepad".into(),
        target: notepad.clone(),
        args: None,
        match_exe: "notepad.exe".into(),
        icon_source: Some(notepad),
    });

    // Windows Settings
    pinned.push(PinnedApp {
        id: "settings".into(),
        name: "Settings".into(),
        target: "ms-settings:".into(),
        args: None,
        match_exe: "systemsettings.exe".into(),
        icon_source: None,
    });

    // Windows Terminal or PowerShell
    if let Some(wt) = first_existing(&[
        r"%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe",
        r"%WINDIR%\System32\WindowsPowerShell\v1.0\powershell.exe",
    ]) {
        let match_exe = if wt.to_lowercase().ends_with("wt.exe") {
            "windowsterminal.exe"
        } else {
            "powershell.exe"
        };
        pinned.push(PinnedApp {
            id: "terminal".into(),
            name: "Terminal".into(),
            target: wt.clone(),
            args: None,
            match_exe: match_exe.into(),
            icon_source: Some(wt),
        });
    }

    // VS Code if installed
    if let Some(code) = first_existing(&[
        r"%LOCALAPPDATA%\Programs\Microsoft VS Code\Code.exe",
        r"%PROGRAMFILES%\Microsoft VS Code\Code.exe",
    ]) {
        pinned.push(PinnedApp {
            id: "vscode".into(),
            name: "VS Code".into(),
            target: code.clone(),
            args: None,
            match_exe: "code.exe".into(),
            icon_source: Some(code),
        });
    }

    // Google Chrome if installed
    if let Some(chrome) = first_existing(&[
        r"%PROGRAMFILES%\Google\Chrome\Application\chrome.exe",
        r"%PROGRAMFILES(X86)%\Google\Chrome\Application\chrome.exe",
        r"%LOCALAPPDATA%\Google\Chrome\Application\chrome.exe",
    ]) {
        pinned.push(PinnedApp {
            id: "chrome".into(),
            name: "Google Chrome".into(),
            target: chrome.clone(),
            args: None,
            match_exe: "chrome.exe".into(),
            icon_source: Some(chrome),
        });
    }

    // Discord if installed
    if let Some(discord) = first_existing(&[r"%LOCALAPPDATA%\Discord\Update.exe"]) {
        pinned.push(PinnedApp {
            id: "discord".into(),
            name: "Discord".into(),
            target: discord.clone(),
            args: Some("--processStart Discord.exe".into()),
            match_exe: "discord.exe".into(),
            icon_source: Some(discord),
        });
    }

    // Spotify if installed
    if let Some(spotify) = first_existing(&[r"%APPDATA%\Spotify\Spotify.exe"]) {
        pinned.push(PinnedApp {
            id: "spotify".into(),
            name: "Spotify".into(),
            target: spotify.clone(),
            args: None,
            match_exe: "spotify.exe".into(),
            icon_source: Some(spotify),
        });
    }

    AppConfig {
        hide_taskbar: true,
        show_search_pill: true,
        weather_city: String::new(),
        pinned_apps: pinned,
    }
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&content) {
            return cfg;
        }
    }
    let cfg = default_config();
    let _ = save_config(&cfg);
    cfg
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

pub fn resolve_pinned_icon(app: &PinnedApp) -> Option<String> {
    if let Some(ref src) = app.icon_source {
        if let Some(url) = icons::get_icon_for_path(src) {
            return Some(url);
        }
    }
    if !app.target.contains(':') || Path::new(&app.target).exists() {
        return icons::get_icon_for_path(&app.target);
    }
    None
}

pub fn index_start_menu_apps() -> Vec<SearchableApp> {
    let mut apps = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let roots = [
        expand_env(r"%APPDATA%\Microsoft\Windows\Start Menu\Programs"),
        r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs".to_string(),
    ];

    for root in roots {
        collect_lnk_recursive(Path::new(&root), &mut apps, &mut seen, 0);
    }

    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn collect_lnk_recursive(
    dir: &Path,
    out: &mut Vec<SearchableApp>,
    seen: &mut std::collections::HashSet<String>,
    depth: usize,
) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_lnk_recursive(&path, out, seen, depth + 1);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("lnk"))
            .unwrap_or(false)
        {
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let lower = name.to_lowercase();
            if name.is_empty()
                || lower.contains("uninstall")
                || lower.contains("readme")
                || lower.contains("help")
                || seen.contains(&lower)
            {
                continue;
            }
            seen.insert(lower);
            out.push(SearchableApp {
                name,
                path: path.to_string_lossy().to_string(),
                icon: None, // loaded lazily on search matches for instant indexing
            });
        }
    }
}
