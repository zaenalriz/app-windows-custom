pub mod dock_apps;
pub mod icons;
pub mod system;
pub mod taskbar;
pub mod weather;
pub mod windows_mgr;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, RunEvent, State, WebviewWindow};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongW, SetWindowLongW, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
};

use crate::dock_apps::{AppConfig, PinnedApp, SearchableApp};
use crate::system::{SystemStats, TelemetryState};
use crate::weather::WeatherInfo;
use crate::windows_mgr::RunningWindow;

#[derive(Clone, Deserialize, Debug)]
pub struct HitRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Serialize, Debug)]
pub struct DockItem {
    pub id: String,
    pub name: String,
    pub target: String,
    pub args: Option<String>,
    pub match_exe: String,
    pub icon: Option<String>,
    pub pinned: bool,
    pub running: bool,
    pub focused: bool,
    pub minimized: bool,
    pub hwnds: Vec<isize>,
    pub window_title: Option<String>,
}

#[derive(Clone, Serialize, Debug)]
pub struct DockPayload {
    pub items: Vec<DockItem>,
    pub config: AppConfig,
    pub taskbar_hidden: bool,
}

#[derive(Clone, Serialize, Debug)]
pub struct TopBarAppBadge {
    pub name: String,
    pub exe_name: String,
    pub hwnd: isize,
    pub icon: Option<String>,
}

pub struct AppState {
    pub telemetry: Mutex<TelemetryState>,
    pub config: Mutex<AppConfig>,
    pub start_menu_apps: Mutex<Vec<SearchableApp>>,
    pub hit_rects: Arc<Mutex<HashMap<String, Vec<HitRect>>>>,
    pub cached_weather: Mutex<Option<WeatherInfo>>,
}

fn apply_tool_window_style(window: &WebviewWindow) {
    if let Ok(hwnd_val) = window.hwnd() {
        let hwnd = HWND(hwnd_val.0);
        unsafe {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex | (WS_EX_TOOLWINDOW.0 as i32));
        }
    }
}

fn position_windows(app: &AppHandle) -> (i32, i32) {
    let mut reserve_top = 48i32;
    let mut reserve_bottom = 80i32;

    if let Some(topbar) = app.get_webview_window("topbar") {
        if let Ok(Some(monitor)) = topbar.primary_monitor() {
            let scale = monitor.scale_factor();
            let mon_pos = monitor.position();
            let mon_size = monitor.size();

            let top_w = (760.0 * scale).round() as u32;
            let top_h = (340.0 * scale).round() as u32;
            let top_x = mon_pos.x + ((mon_size.width as i32 - top_w as i32) / 2);
            let top_y = mon_pos.y;

            let _ = topbar.set_size(PhysicalSize::new(top_w, top_h));
            let _ = topbar.set_position(PhysicalPosition::new(top_x, top_y));
            apply_tool_window_style(&topbar);

            reserve_top = (48.0 * scale).round() as i32;
            reserve_bottom = (78.0 * scale).round() as i32;

            if let Some(dock) = app.get_webview_window("dock") {
                let dock_w = ((mon_size.width as f64 / scale).min(1180.0) * scale).round() as u32;
                let dock_h = (420.0 * scale).round() as u32;
                let dock_x = mon_pos.x + ((mon_size.width as i32 - dock_w as i32) / 2);
                let dock_y = mon_pos.y + (mon_size.height as i32 - dock_h as i32);

                let _ = dock.set_size(PhysicalSize::new(dock_w, dock_h));
                let _ = dock.set_position(PhysicalPosition::new(dock_x, dock_y));
                apply_tool_window_style(&dock);
            }
        }
    }

    (reserve_top, reserve_bottom)
}

fn build_dock_payload(config: &AppConfig, running: &[RunningWindow]) -> DockPayload {
    let mut items: Vec<DockItem> = Vec::new();
    let mut claimed_hwnds = std::collections::HashSet::<isize>::new();

    // 1. Pinned apps first
    for pin in &config.pinned_apps {
        let pin_match = pin.match_exe.to_lowercase();
        let pin_name_lower = pin.name.to_lowercase();

        let matched: Vec<&RunningWindow> = running
            .iter()
            .filter(|w| {
                let exe_l = w.exe_name.to_lowercase();
                if !pin_match.is_empty() && exe_l == pin_match {
                    return true;
                }
                if exe_l == "applicationframehost.exe"
                    && w.title.to_lowercase().contains(&pin_name_lower)
                {
                    return true;
                }
                false
            })
            .collect();

        for m in &matched {
            claimed_hwnds.insert(m.hwnd);
        }

        let focused = matched.iter().any(|w| w.is_focused);
        let minimized = !matched.is_empty() && matched.iter().all(|w| w.is_minimized);
        let hwnds: Vec<isize> = matched.iter().map(|w| w.hwnd).collect();
        let window_title = matched.first().map(|w| w.title.clone());
        let icon = matched
            .first()
            .and_then(|w| w.icon.clone())
            .or_else(|| dock_apps::resolve_pinned_icon(pin));

        items.push(DockItem {
            id: pin.id.clone(),
            name: pin.name.clone(),
            target: pin.target.clone(),
            args: pin.args.clone(),
            match_exe: pin.match_exe.clone(),
            icon,
            pinned: true,
            running: !matched.is_empty(),
            focused,
            minimized,
            hwnds,
            window_title,
        });
    }

    // 2. Group remaining unpinned running windows by executable (or title for UWP)
    let mut unpinned_groups: Vec<(String, Vec<&RunningWindow>)> = Vec::new();
    for w in running {
        if claimed_hwnds.contains(&w.hwnd) {
            continue;
        }
        let group_key = if w.exe_name.eq_ignore_ascii_case("applicationframehost.exe")
            || w.exe_name.is_empty()
        {
            format!("uwp:{}", w.title.to_lowercase())
        } else {
            w.exe_name.to_lowercase()
        };

        if let Some((_, list)) = unpinned_groups.iter_mut().find(|(k, _)| *k == group_key) {
            list.push(w);
        } else {
            unpinned_groups.push((group_key, vec![w]));
        }
    }

    for (key, group) in unpinned_groups {
        let first = group[0];
        let focused = group.iter().any(|w| w.is_focused);
        let minimized = group.iter().all(|w| w.is_minimized);
        let hwnds: Vec<isize> = group.iter().map(|w| w.hwnd).collect();
        items.push(DockItem {
            id: format!("run:{}", key),
            name: first.app_name.clone(),
            target: first.exe_path.clone(),
            args: None,
            match_exe: first.exe_name.clone(),
            icon: first.icon.clone(),
            pinned: false,
            running: true,
            focused,
            minimized,
            hwnds,
            window_title: Some(first.title.clone()),
        });
    }

    DockPayload {
        items,
        config: config.clone(),
        taskbar_hidden: taskbar::is_taskbar_hidden(),
    }
}

fn build_topbar_badges(running: &[RunningWindow]) -> Vec<TopBarAppBadge> {
    // Show recognizable communication / media / background apps as quick mini icons in the top bar
    let priority = [
        "discord.exe",
        "spotify.exe",
        "slack.exe",
        "telegram.exe",
        "whatsapp.exe",
        "teams.exe",
        "ms-teams.exe",
        "obs64.exe",
    ];
    let mut badges = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for target in priority {
        if let Some(w) = running.iter().find(|w| w.exe_name.eq_ignore_ascii_case(target)) {
            if seen.insert(w.exe_name.to_lowercase()) {
                badges.push(TopBarAppBadge {
                    name: w.app_name.clone(),
                    exe_name: w.exe_name.clone(),
                    hwnd: w.hwnd,
                    icon: w.icon.clone(),
                });
            }
        }
    }
    badges
}

#[tauri::command]
fn get_system_stats(state: State<AppState>) -> SystemStats {
    state.telemetry.lock().unwrap().sample()
}

#[tauri::command]
fn set_volume(percent: u8) -> (u8, bool) {
    system::set_master_volume(percent).unwrap_or((percent, false))
}

#[tauri::command]
fn toggle_mute() -> (u8, bool) {
    system::toggle_master_mute().unwrap_or((50, false))
}

#[tauri::command]
async fn get_weather(
    state: State<'_, AppState>,
    city: Option<String>,
    force: Option<bool>,
) -> Result<WeatherInfo, String> {
    let force_refresh = force.unwrap_or(false);
    if !force_refresh {
        if let Some(cached) = state.cached_weather.lock().unwrap().clone() {
            return Ok(cached);
        }
    }
    let configured_city = city.or_else(|| {
        let c = state.config.lock().unwrap().weather_city.clone();
        if c.trim().is_empty() { None } else { Some(c) }
    });
    let info = weather::fetch_weather(configured_city).await?;
    *state.cached_weather.lock().unwrap() = Some(info.clone());
    Ok(info)
}

#[tauri::command]
fn get_dock_state(state: State<AppState>) -> DockPayload {
    let cfg = state.config.lock().unwrap().clone();
    let running = windows_mgr::list_running_windows();
    build_dock_payload(&cfg, &running)
}

#[tauri::command]
fn get_topbar_badges() -> Vec<TopBarAppBadge> {
    let running = windows_mgr::list_running_windows();
    build_topbar_badges(&running)
}

#[tauri::command]
fn focus_or_toggle_window(hwnd: isize) {
    windows_mgr::focus_or_toggle_window(hwnd);
}

#[tauri::command]
fn close_window(hwnd: isize) {
    windows_mgr::close_window(hwnd);
}

#[tauri::command]
fn launch_app(target: String, args: Option<String>) {
    windows_mgr::launch_target(&target, args.as_deref());
}

#[tauri::command]
fn trigger_shortcut(action: String) {
    system::trigger_windows_shortcut(&action);
}

#[tauri::command]
fn search_apps(state: State<AppState>, query: String) -> Vec<SearchableApp> {
    let q = query.trim().to_lowercase();
    let apps = state.start_menu_apps.lock().unwrap();
    let mut matches: Vec<SearchableApp> = if q.is_empty() {
        apps.iter().take(8).cloned().collect()
    } else {
        let mut starts: Vec<&SearchableApp> = Vec::new();
        let mut contains: Vec<&SearchableApp> = Vec::new();
        for a in apps.iter() {
            let name_l = a.name.to_lowercase();
            if name_l.starts_with(&q) {
                starts.push(a);
            } else if name_l.contains(&q) {
                contains.push(a);
            }
        }
        starts
            .into_iter()
            .chain(contains)
            .take(8)
            .cloned()
            .collect()
    };

    for m in &mut matches {
        if m.icon.is_none() {
            m.icon = icons::get_icon_for_path(&m.path);
        }
    }
    matches
}

#[tauri::command]
fn pin_app(
    app: AppHandle,
    state: State<AppState>,
    name: String,
    target: String,
    match_exe: String,
) -> Result<DockPayload, String> {
    let mut cfg = state.config.lock().unwrap();
    let exists = cfg
        .pinned_apps
        .iter()
        .any(|p| p.match_exe.eq_ignore_ascii_case(&match_exe) && !match_exe.is_empty());
    if !exists && !target.is_empty() {
        let id = format!(
            "pin_{}",
            name.to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        );
        cfg.pinned_apps.push(PinnedApp {
            id,
            name,
            target: target.clone(),
            args: None,
            match_exe,
            icon_source: Some(target),
        });
        dock_apps::save_config(&cfg)?;
    }
    let payload = build_dock_payload(&cfg, &windows_mgr::list_running_windows());
    let _ = app.emit("dock-update", &payload);
    Ok(payload)
}

#[tauri::command]
fn unpin_app(app: AppHandle, state: State<AppState>, id: String) -> Result<DockPayload, String> {
    let mut cfg = state.config.lock().unwrap();
    cfg.pinned_apps.retain(|p| p.id != id);
    dock_apps::save_config(&cfg)?;
    let payload = build_dock_payload(&cfg, &windows_mgr::list_running_windows());
    let _ = app.emit("dock-update", &payload);
    Ok(payload)
}

#[tauri::command]
fn set_hide_taskbar(app: AppHandle, state: State<AppState>, hide: bool) -> bool {
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.hide_taskbar = hide;
        let _ = dock_apps::save_config(&cfg);
    }
    if hide {
        let (rt, rb) = position_windows(&app);
        taskbar::hide_taskbar(rt, rb);
    } else {
        taskbar::restore_taskbar();
    }
    let _ = app.emit("taskbar-state", hide);
    hide
}

#[tauri::command]
fn set_show_search_pill(app: AppHandle, state: State<AppState>, show: bool) -> bool {
    let cfg = {
        let mut cfg = state.config.lock().unwrap();
        cfg.show_search_pill = show;
        let _ = dock_apps::save_config(&cfg);
        cfg.clone()
    };
    let payload = build_dock_payload(&cfg, &windows_mgr::list_running_windows());
    let _ = app.emit("dock-update", &payload);
    show
}

#[tauri::command]
async fn set_weather_city(
    app: AppHandle,
    state: State<'_, AppState>,
    city: String,
) -> Result<WeatherInfo, String> {
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.weather_city = city.trim().to_string();
        let _ = dock_apps::save_config(&cfg);
    }
    let info = weather::fetch_weather(if city.trim().is_empty() {
        None
    } else {
        Some(city)
    })
    .await?;
    *state.cached_weather.lock().unwrap() = Some(info.clone());
    let _ = app.emit("weather-update", &info);
    Ok(info)
}

#[tauri::command]
fn update_hit_rects(state: State<AppState>, window_label: String, rects: Vec<HitRect>) {
    state
        .hit_rects
        .lock()
        .unwrap()
        .insert(window_label, rects);
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    taskbar::restore_taskbar();
    app.exit(0);
}

fn spawn_hit_test_thread(app: AppHandle, hit_rects: Arc<Mutex<HashMap<String, Vec<HitRect>>>>) {
    std::thread::spawn(move || {
        let mut last_ignore: HashMap<String, bool> = HashMap::new();
        let labels = ["topbar", "dock"];

        loop {
            let mut pt = POINT::default();
            let got_cursor = unsafe { GetCursorPos(&mut pt).is_ok() };

            if got_cursor {
                let rects_snapshot = hit_rects.lock().unwrap().clone();
                for label in labels {
                    if let Some(win) = app.get_webview_window(label) {
                        if let (Ok(pos), Ok(scale)) = (win.outer_position(), win.scale_factor()) {
                            let rel_x = (pt.x - pos.x) as f64 / scale;
                            let rel_y = (pt.y - pos.y) as f64 / scale;

                            let inside = rects_snapshot
                                .get(label)
                                .map(|list| {
                                    list.iter().any(|r| {
                                        rel_x >= r.x - 4.0
                                            && rel_x <= r.x + r.w + 4.0
                                            && rel_y >= r.y - 4.0
                                            && rel_y <= r.y + r.h + 4.0
                                    })
                                })
                                .unwrap_or(false);

                            let should_ignore = !inside;
                            let prev = last_ignore.get(label).copied();
                            if prev != Some(should_ignore) {
                                let _ = win.set_ignore_cursor_events(should_ignore);
                                last_ignore.insert(label.to_string(), should_ignore);
                            }
                        }
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(24));
        }
    });
}

fn spawn_background_loops(app: AppHandle) {
    // Taskbar guard + running window refresh loop
    let app_win = app.clone();
    std::thread::spawn(move || {
        let mut tick: u64 = 0;
        loop {
            taskbar::enforce_taskbar_hidden();

            if tick % 2 == 0 {
                let state = app_win.state::<AppState>();
                let cfg = state.config.lock().unwrap().clone();
                let running = windows_mgr::list_running_windows();
                let payload = build_dock_payload(&cfg, &running);
                let badges = build_topbar_badges(&running);
                let _ = app_win.emit("dock-update", &payload);
                let _ = app_win.emit("topbar-badges", &badges);
            }

            if tick % 3 == 0 {
                let state = app_win.state::<AppState>();
                let stats = state.telemetry.lock().unwrap().sample();
                let _ = app_win.emit("stats-update", &stats);
            }

            tick = tick.wrapping_add(1);
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

pub fn run() {
    let _guard = taskbar::TaskbarGuard;

    let _ = ctrlc::set_handler(|| {
        taskbar::restore_taskbar();
        std::process::exit(0);
    });

    let initial_config = dock_apps::load_config();
    let start_apps = dock_apps::index_start_menu_apps();
    let hit_rects = Arc::new(Mutex::new(HashMap::new()));

    let app_state = AppState {
        telemetry: Mutex::new(TelemetryState::new()),
        config: Mutex::new(initial_config.clone()),
        start_menu_apps: Mutex::new(start_apps),
        hit_rects: hit_rects.clone(),
        cached_weather: Mutex::new(None),
    };

    let app = tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            get_system_stats,
            set_volume,
            toggle_mute,
            get_weather,
            get_dock_state,
            get_topbar_badges,
            focus_or_toggle_window,
            close_window,
            launch_app,
            trigger_shortcut,
            search_apps,
            pin_app,
            unpin_app,
            set_hide_taskbar,
            set_show_search_pill,
            set_weather_city,
            update_hit_rects,
            quit_app,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();

            // System tray menu (always offers instant Restore Taskbar & Quit)
            let toggle_tb = MenuItem::with_id(app, "toggle_taskbar", "Toggle Windows Taskbar", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit & Restore Taskbar", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&toggle_tb, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&tray_menu)
                .tooltip("StepAside — Floating Bar & Dock")
                .on_menu_event(|app_h, event| match event.id.as_ref() {
                    "toggle_taskbar" => {
                        let currently_hidden = taskbar::is_taskbar_hidden();
                        if currently_hidden {
                            taskbar::restore_taskbar();
                        } else {
                            let (rt, rb) = position_windows(app_h);
                            taskbar::hide_taskbar(rt, rb);
                        }
                        let _ = app_h.emit("taskbar-state", !currently_hidden);
                    }
                    "quit" => {
                        taskbar::restore_taskbar();
                        app_h.exit(0);
                    }
                    _ => {}
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app);

            let (reserve_top, reserve_bottom) = position_windows(&handle);

            if initial_config.hide_taskbar {
                taskbar::hide_taskbar(reserve_top, reserve_bottom);
            }

            if let Some(tb) = app.get_webview_window("topbar") {
                let _ = tb.show();
            }
            if let Some(dk) = app.get_webview_window("dock") {
                let _ = dk.show();
            }

            spawn_hit_test_thread(handle.clone(), hit_rects.clone());
            spawn_background_loops(handle);

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building StepAside");

    app.run(|_app_handle, event| {
        if let RunEvent::Exit | RunEvent::ExitRequested { .. } = event {
            taskbar::restore_taskbar();
        }
    });
}
