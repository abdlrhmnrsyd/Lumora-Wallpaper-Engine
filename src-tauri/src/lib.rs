pub mod desktop;
pub mod monitors;
pub mod performance;
pub mod renderers;
pub mod storage;

use chrono::Utc;
use monitors::{enumerate_monitors, MonitorInfo};
use performance::{collect_system_metrics, PerformanceProfile, SystemMetrics};
use renderers::{RendererConfig, RendererManager};
use std::path::PathBuf;
use std::sync::Arc;
use storage::{Database, MediaType, MonitorAssignment, WallpaperRecord};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Manager, State,
};
use tracing::info;
use uuid::Uuid;

pub struct AppState {
    pub db: Arc<Database>,
    pub renderers: Arc<RendererManager>,
}

#[tauri::command]
fn get_monitors() -> Vec<MonitorInfo> {
    enumerate_monitors()
}

#[tauri::command]
fn list_wallpapers(state: State<'_, AppState>) -> Result<Vec<WallpaperRecord>, String> {
    state.db.list_wallpapers().map_err(|e| e.to_string())
}

#[tauri::command]
fn import_wallpaper(
    file_path: String,
    category: Option<String>,
    state: State<'_, AppState>,
) -> Result<WallpaperRecord, String> {
    let path = PathBuf::from(&file_path);
    if !path.exists() || !path.is_file() {
        return Err(format!("File does not exist: {}", file_path));
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "File has no extension".to_string())?;
    let media_type = MediaType::from_extension(ext)
        .ok_or_else(|| format!("Unsupported wallpaper format: .{}", ext))?;

    let metadata = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    let (width, height) = if media_type == MediaType::StaticImage || media_type == MediaType::Gif {
        image::image_dimensions(&path)
            .map(|(w, h)| (Some(w), Some(h)))
            .unwrap_or((None, None))
    } else {
        (None, None)
    };

    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string();

    let record = WallpaperRecord {
        id: Uuid::new_v4().to_string(),
        title,
        file_path,
        media_type,
        width,
        height,
        file_size: metadata.len(),
        category: category.unwrap_or_else(|| "Uncategorized".into()),
        is_favorite: false,
        created_at: Utc::now().to_rfc3339(),
        last_used_at: None,
    };

    state
        .db
        .insert_wallpaper(&record)
        .map_err(|e| e.to_string())?;
    Ok(record)
}

#[tauri::command]
fn delete_wallpaper(id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.db.delete_wallpaper(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn toggle_favorite(id: String, state: State<'_, AppState>) -> Result<bool, String> {
    state.db.toggle_favorite(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn apply_wallpaper(
    app: tauri::AppHandle,
    wallpaper_id: String,
    monitor_id: String,
    scaling_mode: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let wp = state
        .db
        .get_wallpaper(&wallpaper_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Wallpaper not found".to_string())?;

    let monitors = enumerate_monitors();
    let monitor = monitors
        .into_iter()
        .find(|m| m.id == monitor_id)
        .ok_or_else(|| format!("Monitor {} not found", monitor_id))?;

    let scaling = scaling_mode.unwrap_or_else(|| "fill".into());
    let renderer_name = match state.renderers.apply_wallpaper(RendererConfig {
        monitor: monitor.clone(),
        file_path: PathBuf::from(&wp.file_path),
        media_type: wp.media_type.clone(),
        scaling_mode: scaling.clone(),
        fps_cap: 30,
        muted: true,
        volume: 0.0,
    }) {
        Ok(name) => name,
        Err(e) if wp.media_type == MediaType::Video => {
            // Built-in WebView2 video fallback (zero external dependencies)
            let label = format!("lumora-wp-{}", monitor.id.replace('\\', "_"));
            if let Some(existing) = app.get_webview_window(&label) {
                let _ = existing.close();
            }
            let file_url = format!("file:///{}", wp.file_path.replace('\\', "/"));
            let html = format!(
                r#"<!DOCTYPE html><html><body style="margin:0;overflow:hidden;background:#000"><video src="{}" autoplay loop muted playsinline style="width:100vw;height:100vh;object-fit:cover"></video></body></html>"#,
                file_url
            );
            let data_url = format!("data:text/html;charset=utf-8,{}", html);
            let win = tauri::WebviewWindowBuilder::new(
                &app,
                label,
                tauri::WebviewUrl::External(data_url.parse().map_err(|err| format!("{}", err))?),
            )
            .decorations(false)
            .skip_taskbar(true)
            .position(monitor.x as f64, monitor.y as f64)
            .inner_size(monitor.width as f64, monitor.height as f64)
            .build()
            .map_err(|err| format!("WebView2 fallback failed: {} (original: {})", err, e))?;

            #[cfg(windows)]
            if let Ok(hwnd) = win.hwnd() {
                let _ = desktop::attach_child_to_desktop(
                    hwnd.0 as isize,
                    monitor.x,
                    monitor.y,
                    monitor.width as i32,
                    monitor.height as i32,
                );
            }
            "WebView2VideoFallback".to_string()
        }
        Err(e) => return Err(e.to_string()),
    };

    state
        .db
        .set_assignment(&MonitorAssignment {
            monitor_id,
            wallpaper_id,
            scaling_mode: scaling,
            volume: 0.0,
            muted: true,
            updated_at: Utc::now().to_rfc3339(),
        })
        .map_err(|e| e.to_string())?;

    Ok(renderer_name)
}

#[tauri::command]
fn list_assignments(state: State<'_, AppState>) -> Result<Vec<MonitorAssignment>, String> {
    state.db.list_assignments().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_system_metrics() -> SystemMetrics {
    collect_system_metrics()
}

#[tauri::command]
fn get_setting(key: String, state: State<'_, AppState>) -> Result<Option<String>, String> {
    state.db.get_setting(&key).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_setting(key: String, value: String, state: State<'_, AppState>) -> Result<(), String> {
    state.db.set_setting(&key, &value).map_err(|e| e.to_string())
}

#[tauri::command]
fn toggle_pause(state: State<'_, AppState>) -> bool {
    if state.renderers.is_paused() {
        state.renderers.resume_all();
        false
    } else {
        state.renderers.pause_all();
        true
    }
}

#[tauri::command]
fn get_performance_profile(state: State<'_, AppState>) -> String {
    state
        .db
        .get_setting("performance_profile")
        .ok()
        .flatten()
        .unwrap_or_else(|| PerformanceProfile::Balanced.as_str().to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter("lumora=info,warn")
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let db_path = data_dir.join("lumora.db");
            info!("Opening Lumora database at {}", db_path.display());

            let db = Arc::new(Database::open(&db_path)?);
            let renderers = Arc::new(RendererManager::new());

            // Restore persisted wallpaper assignments on startup
            if let Ok(assignments) = db.list_assignments() {
                let monitors = enumerate_monitors();
                for a in assignments {
                    if let (Some(wp), Some(mon)) = (
                        db.get_wallpaper(&a.wallpaper_id).ok().flatten(),
                        monitors.iter().find(|m| m.id == a.monitor_id).cloned(),
                    ) {
                        let _ = renderers.apply_wallpaper(RendererConfig {
                            monitor: mon,
                            file_path: PathBuf::from(&wp.file_path),
                            media_type: wp.media_type,
                            scaling_mode: a.scaling_mode,
                            fps_cap: 30,
                            muted: a.muted,
                            volume: a.volume,
                        });
                    }
                }
            }

            app.manage(AppState {
                db: db.clone(),
                renderers: renderers.clone(),
            });

            // System Tray
            let open_i = MenuItem::with_id(app, "open", "Open Lumora", true, None::<&str>)?;
            let pause_i = MenuItem::with_id(app, "pause", "Pause / Resume", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Exit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &pause_i, &quit_i])?;

            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Lumora Wallpaper Engine")
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "open" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "pause" => {
                        let state = app.state::<AppState>();
                        if state.renderers.is_paused() {
                            state.renderers.resume_all();
                        } else {
                            state.renderers.pause_all();
                        }
                    }
                    "quit" => {
                        let state = app.state::<AppState>();
                        state.renderers.dispose_all();
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Keep wallpaper engine running in system tray when dashboard closes
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_monitors,
            list_wallpapers,
            import_wallpaper,
            delete_wallpaper,
            toggle_favorite,
            apply_wallpaper,
            list_assignments,
            get_system_metrics,
            get_setting,
            set_setting,
            toggle_pause,
            get_performance_profile,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Lumora");
}
