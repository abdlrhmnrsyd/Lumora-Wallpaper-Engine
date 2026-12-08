import { invoke } from "@tauri-apps/api/core";
import type {
  MonitorAssignment,
  MonitorInfo,
  SystemMetrics,
  WallpaperRecord,
} from "@/types/lumora";

export const lumoraApi = {
  getMonitors: () => invoke<MonitorInfo[]>("get_monitors"),
  listWallpapers: () => invoke<WallpaperRecord[]>("list_wallpapers"),
  importWallpaper: (filePath: string, category?: string) =>
    invoke<WallpaperRecord>("import_wallpaper", { filePath, category }),
  deleteWallpaper: (id: string) => invoke<void>("delete_wallpaper", { id }),
  toggleFavorite: (id: string) => invoke<boolean>("toggle_favorite", { id }),
  applyWallpaper: (wallpaperId: string, monitorId: string, scalingMode?: string) =>
    invoke<string>("apply_wallpaper", { wallpaperId, monitorId, scalingMode }),
  listAssignments: () => invoke<MonitorAssignment[]>("list_assignments"),
  getSystemMetrics: () => invoke<SystemMetrics>("get_system_metrics"),
  getSetting: (key: string) => invoke<string | null>("get_setting", { key }),
  setSetting: (key: string, value: string) =>
    invoke<void>("set_setting", { key, value }),
  togglePause: () => invoke<boolean>("toggle_pause"),
  getPerformanceProfile: () => invoke<string>("get_performance_profile"),
};
