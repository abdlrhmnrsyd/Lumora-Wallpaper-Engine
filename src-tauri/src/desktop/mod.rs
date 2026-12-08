use anyhow::{anyhow, Result};
use serde::Serialize;
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopTopology {
    pub progman_found: bool,
    pub workerw_found: bool,
    pub attached_ok: bool,
    pub strategy: String,
    pub diagnostics: String,
}

/// Discovers the Windows desktop WorkerW host behind desktop icons (`SHELLDLL_DefView`).
/// Sends `0x052C` to `Progman` to spawn the WorkerW layer if needed, then enumerates
/// top-level windows to find the `WorkerW` sibling of `SHELLDLL_DefView`.
#[cfg(windows)]
pub fn find_workerw_hwnd() -> Result<(isize, DesktopTopology)> {
    use windows::core::w;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, FindWindowW, SendMessageTimeoutW, SMTO_NORMAL,
    };

    unsafe {
        let progman = FindWindowW(w!("Progman"), None)?;
        if progman.0.is_null() {
            return Err(anyhow!("Progman window not found"));
        }

        // Ask Progman to spawn WorkerW behind desktop icons
        let mut _result: usize = 0;
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0),
            LPARAM(0),
            SMTO_NORMAL,
            1000,
            Some(&mut _result),
        );

        let mut workerw_hwnd: HWND = HWND::default();

        unsafe extern "system" fn enum_proc(tophandle: HWND, lparam: LPARAM) -> BOOL {
            let def_view = FindWindowExW(
                Some(tophandle),
                None,
                windows::core::w!("SHELLDLL_DefView"),
                None,
            );
            if let Ok(dv) = def_view {
                if !dv.0.is_null() {
                    if let Ok(workerw) = FindWindowExW(
                        None,
                        Some(tophandle),
                        windows::core::w!("WorkerW"),
                        None,
                    ) {
                        if !workerw.0.is_null() {
                            *(lparam.0 as *mut HWND) = workerw;
                            return BOOL(0);
                        }
                    }
                }
            }
            BOOL(1)
        }

        let _ = EnumWindows(
            Some(enum_proc),
            LPARAM(&mut workerw_hwnd as *mut HWND as isize),
        );

        if !workerw_hwnd.0.is_null() {
            info!("Found WorkerW host HWND: {:?}", workerw_hwnd.0);
            let topo = DesktopTopology {
                progman_found: true,
                workerw_found: true,
                attached_ok: true,
                strategy: "WorkerW".into(),
                diagnostics: "WorkerW located behind SHELLDLL_DefView".into(),
            };
            Ok((workerw_hwnd.0 as isize, topo))
        } else {
            warn!("WorkerW not found; falling back to Progman");
            let topo = DesktopTopology {
                progman_found: true,
                workerw_found: false,
                attached_ok: true,
                strategy: "ProgmanFallback".into(),
                diagnostics: "WorkerW not spawned on this build; using Progman".into(),
            };
            Ok((progman.0 as isize, topo))
        }
    }
}

#[cfg(not(windows))]
pub fn find_workerw_hwnd() -> Result<(isize, DesktopTopology)> {
    Ok((
        0,
        DesktopTopology {
            progman_found: false,
            workerw_found: false,
            attached_ok: false,
            strategy: "UnsupportedOS".into(),
            diagnostics: "Desktop host only supported on Windows".into(),
        },
    ))
}

#[cfg(windows)]
pub fn attach_child_to_desktop(child_hwnd: isize, x: i32, y: i32, width: i32, height: i32) -> Result<DesktopTopology> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetParent, SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    };

    let (parent_raw, mut topo) = find_workerw_hwnd()?;
    unsafe {
        let child = HWND(child_hwnd as *mut _);
        let parent = HWND(parent_raw as *mut _);
        let prev = SetParent(child, Some(parent))?;
        if prev.0.is_null() {
            // SetParent can return null on first call or error; verify via SetWindowPos
        }
        SetWindowPos(
            child,
            Some(HWND_TOP),
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )?;
        topo.attached_ok = true;
    }
    Ok(topo)
}

#[cfg(not(windows))]
pub fn attach_child_to_desktop(_child_hwnd: isize, _x: i32, _y: i32, _width: i32, _height: i32) -> Result<DesktopTopology> {
    Ok(DesktopTopology {
        progman_found: false,
        workerw_found: false,
        attached_ok: false,
        strategy: "UnsupportedOS".into(),
        diagnostics: "Not running on Windows".into(),
    })
}
