use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetSystemMetrics, GetWindowRect, IsWindowVisible, ShowWindow,
    SystemParametersInfoW, SM_CXSCREEN, SM_CYSCREEN, SPIF_SENDCHANGE, SPI_GETWORKAREA,
    SPI_SETWORKAREA, SW_HIDE, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static TASKBAR_HIDDEN: AtomicBool = AtomicBool::new(false);
static WATCHDOG_SPAWNED: AtomicBool = AtomicBool::new(false);
static ORIGINAL_WORK_AREA: Mutex<Option<RECT>> = Mutex::new(None);

#[derive(Clone, Copy, Debug)]
pub struct ScreenInfo {
    pub width: i32,
    pub height: i32,
    pub scale_factor: f64,
}

pub fn get_primary_screen_metrics() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

pub fn get_current_work_area() -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe {
        let ok = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut RECT as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if ok.is_ok() {
            Some(rect)
        } else {
            None
        }
    }
}

pub fn set_work_area(rect: RECT) {
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETWORKAREA,
            0,
            Some(&rect as *const RECT as *mut c_void),
            SPIF_SENDCHANGE,
        );
    }
}

fn for_each_taskbar_hwnd<F: Fn(HWND)>(f: F) {
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None) {
            if !primary.0.is_null() {
                f(primary);
            }
        }
        let mut prev = HWND::default();
        loop {
            match FindWindowExW(HWND::default(), prev, w!("Shell_SecondaryTrayWnd"), None) {
                Ok(hwnd) if !hwnd.0.is_null() => {
                    f(hwnd);
                    prev = hwnd;
                }
                _ => break,
            }
        }
    }
}

pub fn is_taskbar_hidden() -> bool {
    TASKBAR_HIDDEN.load(Ordering::SeqCst)
}

pub fn hide_taskbar(reserve_top_px: i32, reserve_bottom_px: i32) {
    let mut orig_guard = ORIGINAL_WORK_AREA.lock().unwrap();
    if orig_guard.is_none() {
        *orig_guard = get_current_work_area();
    }
    let orig = *orig_guard;
    drop(orig_guard);

    if !WATCHDOG_SPAWNED.swap(true, Ordering::SeqCst) {
        if let Some(r) = orig {
            spawn_watchdog(r);
        }
    }

    for_each_taskbar_hwnd(|hwnd| unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    });

    let (sw, sh) = get_primary_screen_metrics();
    if sw > 0 && sh > 0 {
        let new_wa = RECT {
            left: 0,
            top: reserve_top_px.max(0),
            right: sw,
            bottom: (sh - reserve_bottom_px.max(0)).max(reserve_top_px + 200),
        };
        set_work_area(new_wa);
    }

    TASKBAR_HIDDEN.store(true, Ordering::SeqCst);
}

pub fn enforce_taskbar_hidden() {
    if !TASKBAR_HIDDEN.load(Ordering::SeqCst) {
        return;
    }
    for_each_taskbar_hwnd(|hwnd| unsafe {
        if IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    });
}

pub fn restore_taskbar() {
    TASKBAR_HIDDEN.store(false, Ordering::SeqCst);

    for_each_taskbar_hwnd(|hwnd| unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    });

    let orig = *ORIGINAL_WORK_AREA.lock().unwrap();
    if let Some(rect) = orig {
        set_work_area(rect);
    } else {
        restore_default_work_area_from_tray();
    }
}

pub fn restore_taskbar_with_rect(rect: Option<RECT>) {
    TASKBAR_HIDDEN.store(false, Ordering::SeqCst);

    for_each_taskbar_hwnd(|hwnd| unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    });

    if let Some(r) = rect {
        set_work_area(r);
    } else {
        restore_default_work_area_from_tray();
    }
}

fn restore_default_work_area_from_tray() {
    let (sw, sh) = get_primary_screen_metrics();
    if sw <= 0 || sh <= 0 {
        return;
    }
    let mut bottom = sh;
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None) {
            let mut tr = RECT::default();
            if GetWindowRect(primary, &mut tr).is_ok() {
                let tray_h = (tr.bottom - tr.top).abs();
                if tray_h > 0 && tray_h < 150 && tr.top > sh / 2 {
                    bottom = tr.top;
                }
            }
        }
    }
    set_work_area(RECT {
        left: 0,
        top: 0,
        right: sw,
        bottom,
    });
}

fn spawn_watchdog(orig: RECT) {
    if let Ok(exe) = std::env::current_exe() {
        let pid = std::process::id().to_string();
        let _ = Command::new(exe)
            .args([
                "--watchdog",
                &pid,
                &orig.left.to_string(),
                &orig.top.to_string(),
                &orig.right.to_string(),
                &orig.bottom.to_string(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

/// Runs in a tiny zero-CPU background watchdog process.
/// Waits for the parent StepAside process to terminate (clean exit, Ctrl+C, Task Manager kill, or crash)
/// and immediately restores the native Windows taskbar and original screen work area.
pub fn run_watchdog_mode(args: &[String]) {
    let parent_pid: u32 = match args.get(2).and_then(|s| s.parse().ok()) {
        Some(p) => p,
        None => return,
    };

    let orig_rect = match (
        args.get(3).and_then(|s| s.parse::<i32>().ok()),
        args.get(4).and_then(|s| s.parse::<i32>().ok()),
        args.get(5).and_then(|s| s.parse::<i32>().ok()),
        args.get(6).and_then(|s| s.parse::<i32>().ok()),
    ) {
        (Some(left), Some(top), Some(right), Some(bottom)) => Some(RECT {
            left,
            top,
            right,
            bottom,
        }),
        _ => None,
    };

    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, parent_pid) {
            WaitForSingleObject(handle, INFINITE);
            let _ = CloseHandle(handle);
        }
    }

    restore_taskbar_with_rect(orig_rect);
}

pub struct TaskbarGuard;

impl Drop for TaskbarGuard {
    fn drop(&mut self) {
        restore_taskbar();
    }
}
