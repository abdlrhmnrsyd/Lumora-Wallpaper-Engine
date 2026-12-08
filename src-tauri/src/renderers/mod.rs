pub mod gif;
pub mod shader;
pub mod video;
pub mod web;

use crate::desktop::attach_child_to_desktop;
use crate::monitors::MonitorInfo;
use crate::storage::MediaType;
use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::{error, info};

#[derive(Debug, Clone)]
pub struct RendererConfig {
    pub monitor: MonitorInfo,
    pub file_path: PathBuf,
    pub media_type: MediaType,
    pub scaling_mode: String,
    pub fps_cap: u32,
    pub muted: bool,
    pub volume: f32,
}

pub trait WallpaperRenderer: Send + Sync {
    fn name(&self) -> &'static str;
    fn initialize(&mut self, config: &RendererConfig) -> Result<()>;
    fn play(&mut self) -> Result<()>;
    fn pause(&mut self);
    fn resize(&mut self, width: u32, height: u32);
    fn dispose(&mut self);
}

/// Native Win32 static image renderer.
/// Decodes the image once, attaches a child HWND to WorkerW, and paints on WM_PAINT
/// with zero continuous render loop.
pub struct StaticImageRenderer {
    #[cfg(windows)]
    hwnd: Option<isize>,
    pixels_bgra: Option<Arc<Vec<u8>>>,
    img_width: u32,
    img_height: u32,
}

impl StaticImageRenderer {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            hwnd: None,
            pixels_bgra: None,
            img_width: 0,
            img_height: 0,
        }
    }
}

impl WallpaperRenderer for StaticImageRenderer {
    fn name(&self) -> &'static str {
        "StaticImageRenderer"
    }

    fn initialize(&mut self, config: &RendererConfig) -> Result<()> {
        let img = image::open(&config.file_path)
            .map_err(|e| anyhow!("Failed to decode image {}: {}", config.file_path.display(), e))?;
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        // Convert RGBA -> BGRA for Win32 32bpp DIB
        let mut bgra = rgba.into_raw();
        for chunk in bgra.chunks_exact_mut(4) {
            chunk.swap(0, 2);
        }
        self.img_width = w;
        self.img_height = h;
        self.pixels_bgra = Some(Arc::new(bgra));

        #[cfg(windows)]
        {
            let hwnd = create_static_host_window(
                &config.monitor,
                self.pixels_bgra.clone().unwrap(),
                w,
                h,
            )?;
            let topo = attach_child_to_desktop(
                hwnd,
                config.monitor.x,
                config.monitor.y,
                config.monitor.width as i32,
                config.monitor.height as i32,
            )?;
            info!(
                "StaticImageRenderer attached to {} via {} ({}x{})",
                config.monitor.id, topo.strategy, w, h
            );
            self.hwnd = Some(hwnd);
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
        #[cfg(windows)]
        if let Some(hwnd_raw) = self.hwnd.take() {
            use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd_raw as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        self.pixels_bgra = None;
    }
}

#[cfg(windows)]
fn create_static_host_window(
    monitor: &MonitorInfo,
    pixels_bgra: Arc<Vec<u8>>,
    img_w: u32,
    img_h: u32,
) -> Result<isize> {
    use std::sync::mpsc;
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, EndPaint, SetStretchBltMode, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS, HALFTONE, PAINTSTRUCT, SRCCOPY,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW,
        GetWindowLongPtrW, PostQuitMessage, RegisterClassW, SetWindowLongPtrW, TranslateMessage,
        CREATESTRUCTW, GWLP_USERDATA, MSG, WM_CREATE, WM_DESTROY, WM_PAINT, WNDCLASSW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    };

    struct PaintData {
        pixels: Arc<Vec<u8>>,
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
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const PaintData;
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                if !ptr.is_null() {
                    let data = &*ptr;
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    let dst_w = rc.right - rc.left;
                    let dst_h = rc.bottom - rc.top;

                    let bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: data.w as i32,
                            biHeight: -(data.h as i32), // top-down DIB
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
                        dst_w,
                        dst_h,
                        0,
                        0,
                        data.w as i32,
                        data.h as i32,
                        Some(data.pixels.as_ptr() as *const _),
                        &bmi,
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    );
                }
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_DESTROY => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PaintData;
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

    std::thread::Builder::new()
        .name(format!("lumora-static-{}", monitor.id))
        .spawn(move || unsafe {
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let class_name = w!("LumoraStaticWallpaperHost");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassW(&wc);

            let data = Box::new(PaintData {
                pixels: pixels_bgra,
                w: img_w,
                h: img_h,
            });

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name,
                w!("LumoraHost"),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hinstance.into()),
                Some(Box::into_raw(data) as *const _),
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
                Ok(_) => {
                    let _ = tx.send(Err(anyhow!("CreateWindowExW returned null HWND")));
                }
                Err(e) => {
                    let _ = tx.send(Err(anyhow!("CreateWindowExW failed: {}", e)));
                }
            }
        })?;

    rx.recv().map_err(|e| anyhow!("Host thread failed: {}", e))?
}

pub struct RendererManager {
    active: Mutex<HashMap<String, Box<dyn WallpaperRenderer>>>,
    paused: Mutex<bool>,
}

impl RendererManager {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(HashMap::new()),
            paused: Mutex::new(false),
        }
    }

    pub fn apply_wallpaper(&self, config: RendererConfig) -> Result<String> {
        let monitor_id = config.monitor.id.clone();
        let mut active = self.active.lock();
        if let Some(mut old) = active.remove(&monitor_id) {
            old.dispose();
        }

        let mut renderer: Box<dyn WallpaperRenderer> = match config.media_type {
            MediaType::StaticImage => Box::new(StaticImageRenderer::new()),
            MediaType::Gif => Box::new(gif::GifRenderer::new()),
            MediaType::Shader => Box::new(shader::ShaderRenderer::new()),
            MediaType::Video => Box::new(video::VideoRenderer::new()),
            MediaType::Html => Box::new(web::WebRenderer::new()),
        };

        if let Err(e) = renderer.initialize(&config) {
            error!("Renderer initialization failed: {}", e);
            return Err(e);
        }
        let name = renderer.name().to_string();
        if !*self.paused.lock() {
            renderer.play()?;
        }
        active.insert(monitor_id, renderer);
        Ok(name)
    }

    pub fn pause_all(&self) {
        *self.paused.lock() = true;
        let mut active = self.active.lock();
        for r in active.values_mut() {
            r.pause();
        }
    }

    pub fn resume_all(&self) {
        *self.paused.lock() = false;
        let mut active = self.active.lock();
        for r in active.values_mut() {
            let _ = r.play();
        }
    }

    pub fn is_paused(&self) -> bool {
        *self.paused.lock()
    }

    pub fn dispose_all(&self) {
        let mut active = self.active.lock();
        for (_, mut r) in active.drain() {
            r.dispose();
        }
    }
}
