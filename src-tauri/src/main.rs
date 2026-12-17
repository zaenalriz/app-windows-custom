#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.get(1).map(|s| s.as_str()) == Some("--watchdog") {
        stepaside_lib::taskbar::run_watchdog_mode(&args);
        return;
    }

    if args.get(1).map(|s| s.as_str()) == Some("--restore") {
        stepaside_lib::taskbar::restore_taskbar_with_rect(None);
        return;
    }

    stepaside_lib::run();
}
