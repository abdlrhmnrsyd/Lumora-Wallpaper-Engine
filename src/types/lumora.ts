export type MediaType = "static_image" | "video" | "gif" | "html" | "shader";

export interface WallpaperRecord {
  id: string;
  title: string;
  filePath: string;
  mediaType: MediaType;
  width: number | null;
  height: number | null;
  fileSize: number;
  category: string;
  isFavorite: boolean;
  createdAt: string;
  lastUsedAt: string | null;
}

export interface MonitorInfo {
  id: string;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  isPrimary: boolean;
  dpiScale: number;
}

export interface MonitorAssignment {
  monitorId: string;
  wallpaperId: string;
  scalingMode: string;
  volume: number;
  muted: boolean;
  updatedAt: string;
}

export interface SystemMetrics {
  processRamMb: number;
  cpuUsagePercent: number;
  onBattery: boolean;
  batteryPercent: number | null;
  fullscreenAppDetected: boolean;
}
