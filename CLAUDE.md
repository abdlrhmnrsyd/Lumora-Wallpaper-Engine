# CLAUDE.md — Lumora Project Instructions

## Project Overview
**Lumora** is a native-first, ultra-lightweight Windows desktop wallpaper engine built with **Tauri 2**, **Rust**, **React**, **TypeScript**, and **Win32/DirectX/wgpu**.

## Mandatory Architecture & Conventions
1. **Strict Separation of UI and Rendering:**
   - The Tauri/React dashboard is strictly for management, library browsing, monitor configuration, and settings.
   - Actual desktop wallpapers are rendered by native Rust backends attached to the Windows desktop host (`WorkerW`/`Progman`) or isolated `WebView2` hosts.
2. **Lazy Initialization & Event-Driven:**
   - Never initialize all rendering backends at startup. Only initialize the renderer required by the active wallpaper.
   - No busy-waiting or infinite polling loops. Use event-driven notifications (Win32 hooks/messages, power/session events, Tokio channels).
3. **Performance First:**
   - Static image wallpapers must NOT run a continuous render loop. Decode once, upload/paint once, and repaint only on resize/display change.
   - Target baseline hardware: Intel Core i5-8265U, Intel UHD Graphics 620, 8 GB RAM, Windows 10/11.
4. **Security:**
   - Validate all imported files and paths.
   - HTML/CSS/JS wallpapers run in an isolated WebView2 context with no access to privileged Tauri commands or arbitrary filesystem paths.
5. **UI/UX (Windows 11 Fluent Design):**
   - Clean typography, hairline borders (`1px`), restrained shadows, Lucide vector icons (no emojis as UI icons), dark and light themes, WCAG AA contrast.
6. **Verification:**
   - Always run `cargo test` and `cargo check` in `src-tauri/` and `npm run build` in root before marking any subsystem complete.
   - Update `docs/IMPLEMENTATION_STATUS.md` with actual verified status.
