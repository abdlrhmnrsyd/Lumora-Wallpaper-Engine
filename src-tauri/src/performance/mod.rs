    use serde::{Deserialize, Serialize};
use sysinfo::{Pid, System};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceProfile {
    UltraSaver,
    Balanced,
    Performance,
}

impl PerformanceProfile {
    pub fn from_str(s: &str) -> Self {
        match s {
            "ultra_saver" => PerformanceProfile::UltraSaver,
            "performance" => PerformanceProfile::Performance,
            _ => PerformanceProfile::Balanced,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            PerformanceProfile::UltraSaver => "ultra_saver",
            PerformanceProfile::Balanced => "balanced",
            PerformanceProfile::Performance => "performance",
        }
    }

    pub fn shader_fps_cap(&self) -> u32 {
        match self {
            PerformanceProfile::UltraSaver => 15,
            PerformanceProfile::Balanced => 30,
            PerformanceProfile::Performance => 60,
        }
    }

    pub fn gif_fps_cap(&self) -> u32 {
        match self {
            PerformanceProfile::UltraSaver => 10,
            PerformanceProfile::Balanced => 20,
            PerformanceProfile::Performance => 30,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemMetrics {
    pub process_ram_mb: f64,
    pub cpu_usage_percent: f32,
    pub on_battery: bool,
    pub battery_percent: Option<u8>,
    pub fullscreen_app_detected: bool,
}

pub fn collect_system_metrics() -> SystemMetrics {
    let mut sys = System::new();
    let pid = Pid::from_u32(std::process::id());
    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);

    let (ram_mb, cpu_pct) = if let Some(proc_info) = sys.process(pid) {
        (
            proc_info.memory() as f64 / (1024.0 * 1024.0),
            proc_info.cpu_usage(),
        )
    } else {
        (0.0, 0.0)
    };

    let (on_battery, battery_percent) = query_power_status();
    let fullscreen_app_detected = is_foreground_fullscreen();

    SystemMetrics {
        process_ram_mb: (ram_mb * 10.0).round() / 10.0,
        cpu_usage_percent: (cpu_pct * 10.0).round() / 10.0,
        on_battery,
        battery_percent,
        fullscreen_app_detected,
    }
}

#[cfg(windows)]
fn query_power_status() -> (bool, Option<u8>) {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe {
        if GetSystemPowerStatus(&mut status).is_ok() {
            let on_battery = status.ACLineStatus == 0;
            let pct = if status.BatteryLifePercent <= 100 {
                Some(status.BatteryLifePercent)
            } else {
                None
            };
            return (on_battery, pct);
        }
    }
    (false, None)
}

#[cfg(not(windows))]
fn query_power_status() -> (bool, Option<u8>) {
    (false, None)
}

#[cfg(windows)]
fn is_foreground_fullscreen() -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect};

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut win_rect = RECT::default();
        if GetWindowRect(hwnd, &mut win_rect).is_err() {
            return false;
        }
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let mr = mi.rcMonitor;
            return win_rect.left <= mr.left
                && win_rect.top <= mr.top
                && win_rect.right >= mr.right
                && win_rect.bottom >= mr.bottom;
        }
    }
    false
}

#[cfg(not(windows))]
fn is_foreground_fullscreen() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_performance_profiles() {
        assert_eq!(PerformanceProfile::UltraSaver.shader_fps_cap(), 15);
        assert_eq!(PerformanceProfile::Balanced.shader_fps_cap(), 30);
        assert_eq!(PerformanceProfile::Performance.shader_fps_cap(), 60);
    }

    #[test]
    fn test_collect_system_metrics() {
        let m = collect_system_metrics();
        assert!(m.process_ram_mb >= 0.0);
    }
}
