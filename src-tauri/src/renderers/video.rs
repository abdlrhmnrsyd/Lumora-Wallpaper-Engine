use crate::desktop::attach_child_to_desktop;
use crate::renderers::{RendererConfig, WallpaperRenderer};
use anyhow::{anyhow, Result};
use std::process::{Child, Command};
use tracing::info;

pub struct VideoRenderer {
    child: Option<Child>,
    #[cfg(windows)]
    hwnd: Option<isize>,
}

impl VideoRenderer {
    pub fn new() -> Self {
        Self {
            child: None,
            #[cfg(windows)]
            hwnd: None,
        }
    }

    pub fn find_mpv_executable() -> Option<std::path::PathBuf> {
        if let Ok(exe_dir) = std::env::current_exe() {
            if let Some(dir) = exe_dir.parent() {
                let local = dir.join("mpv.exe");
                if local.exists() {
                    return Some(local);
                }
            }
        }
        // Check PATH
        if let Ok(output) = Command::new("where").arg("mpv.exe").output() {
            if output.status.success() {
                let s = String::from_utf8_lossy(&output.stdout);
                if let Some(first) = s.lines().next() {
                    let p = std::path::PathBuf::from(first.trim());
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }
        None
    }
}

impl WallpaperRenderer for VideoRenderer {
    fn name(&self) -> &'static str {
        "VideoRenderer (mpv)"
    }

    fn initialize(&mut self, config: &RendererConfig) -> Result<()> {
        let mpv_path = Self::find_mpv_executable().ok_or_else(|| {
            anyhow!(
                "mpv.exe not found in PATH or next to lumora.exe. Install mpv (e.g. winget install mpv) to enable video wallpapers."
            )
        })?;

        #[cfg(windows)]
        {
            let hwnd = create_video_host_window(&config.monitor)?;
            let topo = attach_child_to_desktop(
                hwnd,
                config.monitor.x,
                config.monitor.y,
                config.monitor.width as i32,
                config.monitor.height as i32,
            )?;

            let mut cmd = Command::new(&mpv_path);
            cmd.arg(format!("--wid={}", hwnd))
                .arg("--loop=inf")
                .arg("--no-osc")
                .arg("--no-osd-bar")
                .arg("--hwdec=auto-safe")
                .arg(format!("--vf=fps={}", config.fps_cap.max(1)));
            if config.muted {
                cmd.arg("--mute=yes");
            } else {
                cmd.arg(format!("--volume={}", (config.volume * 100.0).round() as i32));
            }
            cmd.arg(&config.file_path);

            let child = cmd
                .spawn()
                .map_err(|e| anyhow!("Failed to launch mpv: {}", e))?;
            info!(
                "VideoRenderer attached to {} via {} (mpv PID {})",
                config.monitor.id,
                topo.strategy,
                child.id()
            );
            self.hwnd = Some(hwnd);
            self.child = Some(child);
        }
        Ok(())
    }

    fn play(&mut self) -> Result<()> {
        Ok(())
    }

    fn pause(&mut self) {}

    fn resize(&mut self, width: u32, height: u32) {
        #[cfg(windows)]
        if let Some(hwnd_raw) = self.hwnd {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE,
            };
            unsafe {
                let _ = SetWindowPos(
                    HWND(hwnd_raw as *mut _),
                    Some(HWND_TOP),
                    0,
                    0,
                    width as i32,
                    height as i32,
                    SWP_NOMOVE | SWP_NOACTIVATE,
                );
            }
        }
    }

    fn dispose(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        #[cfg(windows)]
        if let Some(hwnd_raw) = self.hwnd.take() {
            use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd_raw as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

#[cfg(windows)]
fn create_video_host_window(monitor: &crate::monitors::MonitorInfo) -> Result<isize> {
    use std::sync::mpsc;
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostQuitMessage,
        RegisterClassW, TranslateMessage, MSG, WM_DESTROY, WNDCLASSW, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    };

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_DESTROY {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    let (tx, rx) = mpsc::channel();
    let x = monitor.x;
    let y = monitor.y;
    let w = monitor.width as i32;
    let h = monitor.height as i32;

    std::thread::Builder::new()
        .name(format!("lumora-video-{}", monitor.id))
        .spawn(move || unsafe {
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let class_name = w!("LumoraVideoWallpaperHost");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name,
                w!("LumoraVideoHost"),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hinstance.into()),
                None,
            );

            match hwnd {
                Ok(h) if !h.0.is_null() => {
                    let _ = tx.send(Ok(h.0 as isize));
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                _ => {
                    let _ = tx.send(Err(anyhow!("Failed to create video host window")));
                }
            }
        })?;

    rx.recv().map_err(|e| anyhow!("Video host thread error: {}", e))?
}
