use crate::desktop::attach_child_to_desktop;
use crate::renderers::{RendererConfig, WallpaperRenderer};
use anyhow::{anyhow, Result};
use std::fs::File;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};
use tracing::info;

const MAX_GIF_FRAMES: usize = 300;
const MAX_GIF_MEMORY_BYTES: usize = 128 * 1024 * 1024; // 128 MB cap

pub struct GifFrame {
    pub bgra: Vec<u8>,
    pub delay_ms: u64,
}

pub struct GifRenderer {
    #[cfg(windows)]
    hwnd: Option<isize>,
    paused: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
}

impl GifRenderer {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            hwnd: None,
            paused: Arc::new(AtomicBool::new(false)),
            stop_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

pub fn decode_gif_bounded(path: &std::path::Path) -> Result<(u32, u32, Vec<GifFrame>)> {
    let file = File::open(path).map_err(|e| anyhow!("Failed to open GIF: {}", e))?;
    let mut decoder = gif::DecodeOptions::new();
    decoder.set_color_output(gif::ColorOutput::RGBA);
    let mut reader = decoder
        .read_info(file)
        .map_err(|e| anyhow!("Failed to read GIF header: {}", e))?;

    let width = reader.width() as u32;
    let height = reader.height() as u32;
    let frame_bytes = (width * height * 4) as usize;
    let mut frames = Vec::new();
    let mut total_bytes = 0usize;

    while let Some(frame) = reader
        .read_next_frame()
        .map_err(|e| anyhow!("GIF frame decode error: {}", e))?
    {
        if frames.len() >= MAX_GIF_FRAMES || total_bytes + frame_bytes > MAX_GIF_MEMORY_BYTES {
            break;
        }
        let mut bgra = frame.buffer.to_vec();
        for chunk in bgra.chunks_exact_mut(4) {
            chunk.swap(0, 2);
        }
        let delay_ms = ((frame.delay as u64) * 10).max(20);
        total_bytes += bgra.len();
        frames.push(GifFrame { bgra, delay_ms });
    }

    if frames.is_empty() {
        return Err(anyhow!("GIF contains no decodable frames"));
    }
    Ok((width, height, frames))
}

impl WallpaperRenderer for GifRenderer {
    fn name(&self) -> &'static str {
        "GifRenderer"
    }

    fn initialize(&mut self, config: &RendererConfig) -> Result<()> {
        let (w, h, frames) = decode_gif_bounded(&config.file_path)?;
        let frame_count = frames.len();
        self.stop_flag.store(false, Ordering::SeqCst);

        #[cfg(windows)]
        {
            let hwnd = create_gif_host_window(
                &config.monitor,
                w,
                h,
                frames,
                config.fps_cap.max(1),
                self.paused.clone(),
                self.stop_flag.clone(),
            )?;
            let topo = attach_child_to_desktop(
                hwnd,
                config.monitor.x,
                config.monitor.y,
                config.monitor.width as i32,
                config.monitor.height as i32,
            )?;
            info!(
                "GifRenderer attached to {} via {} ({}x{}, {} frames)",
                config.monitor.id, topo.strategy, w, h, frame_count
            );
            self.hwnd = Some(hwnd);
        }
        Ok(())
    }

    fn play(&mut self) -> Result<()> {
        self.paused.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn pause(&mut self) {
        self.paused.store(true, Ordering::SeqCst);
    }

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
        self.stop_flag.store(true, Ordering::SeqCst);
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
fn create_gif_host_window(
    monitor: &crate::monitors::MonitorInfo,
    img_w: u32,
    img_h: u32,
    frames: Vec<GifFrame>,
    fps_cap: u32,
    paused: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
) -> Result<isize> {
    use std::sync::mpsc;
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, EndPaint, InvalidateRect, SetStretchBltMode, StretchDIBits, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HALFTONE, PAINTSTRUCT, SRCCOPY,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetWindowLongPtrW,
        PeekMessageW, PostQuitMessage, RegisterClassW, SetWindowLongPtrW, TranslateMessage,
        CREATESTRUCTW, GWLP_USERDATA, MSG, PM_REMOVE, WM_CREATE, WM_DESTROY, WM_PAINT, WNDCLASSW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    };

    struct GifState {
        frames: Vec<GifFrame>,
        current: usize,
        w: u32,
        h: u32,
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_CREATE => {
                let cs = &*(lparam.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
                LRESULT(0)
            }
            WM_PAINT => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const GifState;
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                if !ptr.is_null() {
                    let st = &*ptr;
                    let frame = &st.frames[st.current % st.frames.len()];
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    let bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: st.w as i32,
                            biHeight: -(st.h as i32),
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    SetStretchBltMode(hdc, HALFTONE);
                    StretchDIBits(
                        hdc,
                        0,
                        0,
                        rc.right - rc.left,
                        rc.bottom - rc.top,
                        0,
                        0,
                        st.w as i32,
                        st.h as i32,
                        Some(frame.bgra.as_ptr() as *const _),
                        &bmi,
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    );
                }
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_DESTROY => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut GifState;
                if !ptr.is_null() {
                    drop(Box::from_raw(ptr));
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                }
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    let (tx, rx) = mpsc::channel();
    let x = monitor.x;
    let y = monitor.y;
    let w = monitor.width as i32;
    let h = monitor.height as i32;
    let min_frame_ms = (1000 / fps_cap.max(1)) as u64;

    std::thread::Builder::new()
        .name(format!("lumora-gif-{}", monitor.id))
        .spawn(move || unsafe {
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let class_name = w!("LumoraGifWallpaperHost");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let state_ptr = Box::into_raw(Box::new(GifState {
                frames,
                current: 0,
                w: img_w,
                h: img_h,
            }));

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name,
                w!("LumoraGifHost"),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hinstance.into()),
                Some(state_ptr as *const _),
            );

            match hwnd {
                Ok(hwnd) if !hwnd.0.is_null() => {
                    let _ = tx.send(Ok(hwnd.0 as isize));
                    let mut msg = MSG::default();
                    let mut last_tick = Instant::now();
                    while !stop_flag.load(Ordering::Relaxed) {
                        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                            if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                                return;
                            }
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                        if !paused.load(Ordering::Relaxed) {
                            let st = &mut *state_ptr;
                            let delay = st.frames[st.current].delay_ms.max(min_frame_ms);
                            if last_tick.elapsed() >= Duration::from_millis(delay) {
                                st.current = (st.current + 1) % st.frames.len();
                                let _ = InvalidateRect(Some(hwnd), None, false);
                                last_tick = Instant::now();
                            }
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                _ => {
                    drop(Box::from_raw(state_ptr));
                    let _ = tx.send(Err(anyhow!("Failed to create GIF host window")));
                }
            }
        })?;

    rx.recv().map_err(|e| anyhow!("GIF host thread error: {}", e))?
}
