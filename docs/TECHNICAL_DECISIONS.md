# Technical Decisions — Lumora

## 1. Desktop Application Shell: Tauri 2 + React + TypeScript + Vite
- **Decision:** Use Tauri 2 (`tauri = "2"`) with React 19, TypeScript, Tailwind CSS, Zustand, and Lucide icons.
- **Rationale:** Minimal memory footprint compared to Electron, native Rust backend for Win32/wgpu/SQLite, built-in system tray (`tray-icon`), and WebView2-based dashboard.

## 2. Windows Desktop Integration: `windows` crate (Win32 API)
- **Decision:** Use `windows` crate (`0.58+` / `0.59`) for `Progman` / `WorkerW` / `SHELLDLL_DefView` discovery, `SetParent`, `SetWindowPos`, `EnumDisplayMonitors`, `WM_DISPLAYCHANGE`, and `RegisterPowerSettingNotification` / `WTSRegisterSessionNotification`.
- **Risk:** Windows 11 24H2+ / 26xxx builds can alter `Progman`/`WorkerW` hierarchy.
- **Mitigation:** Implement topology detection that inspects `Progman` -> `SHELLDLL_DefView` -> `WorkerW` dynamically, validates parent-child attachment, and falls back gracefully with diagnostics if attachment fails.

## 3. Storage: SQLite via `rusqlite` (bundled)
- **Decision:** Use `rusqlite` with `bundled` feature so no external `sqlite3.dll` is required.
- **Rationale:** Zero-config deployment, ACID transactions, versioned schema migrations, and fast local queries.

## 4. Rendering Backends
- **Static Images:** `image` crate for decoding + native Win32 GDI/Direct2D or `wgpu` single-frame present (no continuous loop).
- **Animated GIF:** `image` / `gif` crate with bounded frame buffer.
- **Shaders:** `wgpu` (D3D12 primary, DX11/Vulkan fallback) with WGSL validation and configurable FPS cap.
- **Video:** `libmpv` (or Windows Media Foundation / `mpv` IPC/libmpv) — requires `libmpv-2.dll` / `mpv-1.dll` at runtime; fallback/diagnostics if DLL is absent.
- **Web Wallpapers:** Isolated `WebView2` child window with restricted navigation and no Tauri IPC bridge.

## 5. Unresolved Risks
- `libmpv` native DLL bundling on Windows: `libmpv` is not bundled by Cargo automatically; we will support dynamic loading / `mpv` integration with clear diagnostics if `libmpv-2.dll` is not present on PATH or next to the executable.
