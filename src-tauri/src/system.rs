use serde::Serialize;
use sysinfo::System;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::Networking::WinInet::{InternetGetConnectedState, INTERNET_CONNECTION};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_A,
    VK_LWIN, VK_N, VK_S, VK_TAB,
};

#[derive(Clone, Serialize)]
pub struct SystemStats {
    pub cpu_percent: u8,
    pub ram_percent: u8,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub volume: u8,
    pub muted: bool,
    pub online: bool,
    pub has_battery: bool,
    pub battery_percent: u8,
    pub battery_charging: bool,
}

pub struct TelemetryState {
    sys: System,
}

impl TelemetryState {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        Self { sys }
    }

    pub fn sample(&mut self) -> SystemStats {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        let cpu = self.sys.global_cpu_usage().round().clamp(0.0, 100.0) as u8;
        let total_mem = self.sys.total_memory().max(1);
        let used_mem = self.sys.used_memory();
        let ram = ((used_mem as f64 / total_mem as f64) * 100.0)
            .round()
            .clamp(0.0, 100.0) as u8;

        let (volume, muted) = get_master_volume().unwrap_or((50, false));
        let online = is_network_online();
        let (has_battery, battery_percent, battery_charging) = get_battery_status();

        SystemStats {
            cpu_percent: cpu,
            ram_percent: ram,
            ram_used_gb: (used_mem as f64 / 1_073_741_824.0) as f32,
            ram_total_gb: (total_mem as f64 / 1_073_741_824.0) as f32,
            volume,
            muted,
            online,
            has_battery,
            battery_percent,
            battery_charging,
        }
    }
}

fn is_network_online() -> bool {
    let mut flags = INTERNET_CONNECTION::default();
    unsafe { InternetGetConnectedState(&mut flags, 0).is_ok() }
}

fn get_battery_status() -> (bool, u8, bool) {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe {
        if GetSystemPowerStatus(&mut status).is_ok() {
            // BatteryFlag 128 = No system battery, BatteryLifePercent 255 = unknown
            let no_battery = (status.BatteryFlag & 128) != 0 || status.BatteryLifePercent == 255;
            if no_battery {
                return (false, 100, false);
            }
            let pct = status.BatteryLifePercent.min(100);
            let charging = status.ACLineStatus == 1;
            return (true, pct, charging);
        }
    }
    (false, 100, false)
}

fn with_audio_endpoint<T, F: FnOnce(&IAudioEndpointVolume) -> windows::core::Result<T>>(
    f: F,
) -> Option<T> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = hr.is_ok();

        let result = (|| -> windows::core::Result<T> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            f(&endpoint)
        })();

        if should_uninit {
            CoUninitialize();
        }
        result.ok()
    }
}

pub fn get_master_volume() -> Option<(u8, bool)> {
    with_audio_endpoint(|ep| unsafe {
        let scalar = ep.GetMasterVolumeLevelScalar()?;
        let muted = ep.GetMute()?.as_bool();
        Ok(((scalar * 100.0).round().clamp(0.0, 100.0) as u8, muted))
    })
}

pub fn set_master_volume(percent: u8) -> Option<(u8, bool)> {
    let clamped = (percent.min(100) as f32) / 100.0;
    with_audio_endpoint(|ep| unsafe {
        ep.SetMasterVolumeLevelScalar(clamped, std::ptr::null())?;
        if percent > 0 {
            let _ = ep.SetMute(false, std::ptr::null());
        }
        let muted = ep.GetMute()?.as_bool();
        Ok((percent.min(100), muted))
    })
}

pub fn toggle_master_mute() -> Option<(u8, bool)> {
    with_audio_endpoint(|ep| unsafe {
        let currently_muted = ep.GetMute()?.as_bool();
        let new_mute = !currently_muted;
        ep.SetMute(new_mute, std::ptr::null())?;
        let scalar = ep.GetMasterVolumeLevelScalar()?;
        Ok(((scalar * 100.0).round().clamp(0.0, 100.0) as u8, new_mute))
    })
}

fn make_key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if key_up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                ..Default::default()
            },
        },
    }
}

pub fn trigger_windows_shortcut(action: &str) {
    let inputs: Vec<INPUT> = match action {
        "notifications" => vec![
            make_key_input(VK_LWIN, false),
            make_key_input(VK_N, false),
            make_key_input(VK_N, true),
            make_key_input(VK_LWIN, true),
        ],
        "search" => vec![
            make_key_input(VK_LWIN, false),
            make_key_input(VK_S, false),
            make_key_input(VK_S, true),
            make_key_input(VK_LWIN, true),
        ],
        "quick_settings" => vec![
            make_key_input(VK_LWIN, false),
            make_key_input(VK_A, false),
            make_key_input(VK_A, true),
            make_key_input(VK_LWIN, true),
        ],
        "task_view" => vec![
            make_key_input(VK_LWIN, false),
            make_key_input(VK_TAB, false),
            make_key_input(VK_TAB, true),
            make_key_input(VK_LWIN, true),
        ],
        "start" => vec![
            make_key_input(VK_LWIN, false),
            make_key_input(VK_LWIN, true),
        ],
        _ => return,
    };

    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}
