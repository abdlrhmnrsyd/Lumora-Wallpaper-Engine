import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  LayoutDashboard,
  Images,
  Monitor,
  Gauge,
  Settings,
  Plus,
  Play,
  Pause,
  Heart,
  Trash2,
  CheckCircle2,
  AlertCircle,
} from "lucide-react";
import { lumoraApi } from "@/services/lumoraApi";
import type {
  MonitorAssignment,
  MonitorInfo,
  SystemMetrics,
  WallpaperRecord,
} from "@/types/lumora";

type Tab = "dashboard" | "library" | "monitors" | "performance" | "settings";

export default function App() {
  const [tab, setTab] = useState<Tab>("dashboard");
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [wallpapers, setWallpapers] = useState<WallpaperRecord[]>([]);
  const [assignments, setAssignments] = useState<MonitorAssignment[]>([]);
  const [metrics, setMetrics] = useState<SystemMetrics | null>(null);
  const [profile, setProfile] = useState<string>("balanced");
  const [paused, setPaused] = useState(false);
  const [selectedMonitor, setSelectedMonitor] = useState<string>("");
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [search, setSearch] = useState("");

  async function refreshAll() {
    try {
      const [mons, wps, assigns, prof, sys] = await Promise.all([
        lumoraApi.getMonitors(),
        lumoraApi.listWallpapers(),
        lumoraApi.listAssignments(),
        lumoraApi.getPerformanceProfile(),
        lumoraApi.getSystemMetrics(),
      ]);
      setMonitors(mons);
      if (mons.length > 0 && !selectedMonitor) {
        setSelectedMonitor(mons.find((m) => m.isPrimary)?.id ?? mons[0].id);
      }
      setWallpapers(wps);
      setAssignments(assigns);
      setProfile(prof);
      setMetrics(sys);
    } catch (err) {
      setErrorMsg(String(err));
    }
  }

  useEffect(() => {
    refreshAll();
    const timer = setInterval(async () => {
      try {
        setMetrics(await lumoraApi.getSystemMetrics());
      } catch {
        // ignore transient metric poll errors
      }
    }, 3000);
    return () => clearInterval(timer);
  }, []);

  async function handleImport() {
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const selected = await open({
        multiple: true,
        filters: [
          {
            name: "Wallpapers",
            extensions: ["png", "jpg", "jpeg", "webp", "bmp", "gif", "mp4", "webm", "wgsl", "html"],
          },
        ],
      });
      if (!selected) return;
      const paths = Array.isArray(selected) ? selected : [selected];
      for (const p of paths) {
        await lumoraApi.importWallpaper(p);
      }
      setStatusMsg(`Imported ${paths.length} wallpaper(s).`);
      await refreshAll();
    } catch (err) {
      setErrorMsg(String(err));
    }
  }

  async function handleApply(wallpaperId: string) {
    setErrorMsg(null);
    setStatusMsg(null);
    const targetMonitor = selectedMonitor || monitors[0]?.id;
    if (!targetMonitor) {
      setErrorMsg("No monitor detected.");
      return;
    }
    try {
      const renderer = await lumoraApi.applyWallpaper(wallpaperId, targetMonitor, "fill");
      setStatusMsg(`Applied to ${targetMonitor} using ${renderer}.`);
      await refreshAll();
    } catch (err) {
      setErrorMsg(String(err));
    }
  }

  async function handleTogglePause() {
    const next = await lumoraApi.togglePause();
    setPaused(next);
  }

  async function handleProfileChange(next: string) {
    await lumoraApi.setSetting("performance_profile", next);
    setProfile(next);
    setStatusMsg(`Performance profile set to ${next.replace("_", " ")}.`);
  }

  const filteredWallpapers = wallpapers.filter((w) =>
    w.title.toLowerCase().includes(search.toLowerCase())
  );

  const navItems: { id: Tab; label: string; icon: typeof LayoutDashboard }[] = [
    { id: "dashboard", label: "Dashboard", icon: LayoutDashboard },
    { id: "library", label: "Library", icon: Images },
    { id: "monitors", label: "Monitors", icon: Monitor },
    { id: "performance", label: "Performance", icon: Gauge },
    { id: "settings", label: "Settings", icon: Settings },
  ];

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-zinc-950 text-zinc-100">
      {/* Fluent Sidebar */}
      <aside className="flex w-56 flex-col border-r border-zinc-800 bg-zinc-900/60 p-3">
        <div className="mb-6 flex items-center gap-2.5 px-2 pt-1">
          <div className="flex h-7 w-7 items-center justify-center rounded-md bg-sky-500/15 text-sky-400 border border-sky-500/30">
            <Monitor className="h-4 w-4" />
          </div>
          <div>
            <div className="text-sm font-semibold tracking-tight">Lumora</div>
            <div className="text-[11px] text-zinc-400">Wallpaper Engine</div>
          </div>
        </div>

        <nav className="flex-1 space-y-1">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setTab(item.id)}
                className={`flex w-full items-center gap-2.5 rounded-md px-3 py-2 text-sm transition-colors ${
                  active
                    ? "bg-zinc-800 text-zinc-100 font-medium"
                    : "text-zinc-400 hover:bg-zinc-800/50 hover:text-zinc-200"
                }`}
              >
                <Icon className="h-4 w-4 shrink-0" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>

        <div className="border-t border-zinc-800 pt-3 text-xs text-zinc-400 space-y-1 px-2">
          <div className="flex justify-between">
            <span>RAM</span>
            <span className="font-mono text-zinc-200">
              {metrics ? `${metrics.processRamMb.toFixed(1)} MB` : "—"}
            </span>
          </div>
          <div className="flex justify-between">
            <span>Profile</span>
            <span className="capitalize text-zinc-200">{profile.replace("_", " ")}</span>
          </div>
        </div>
      </aside>

      {/* Main Content */}
      <main className="flex flex-1 flex-col overflow-hidden">
        {/* Top Action Bar */}
        <header className="flex h-14 items-center justify-between border-b border-zinc-800 px-6">
          <h1 className="text-base font-semibold capitalize tracking-tight">{tab}</h1>
          <div className="flex items-center gap-2">
            <button
              onClick={handleTogglePause}
              className="inline-flex items-center gap-1.5 rounded-md border border-zinc-700 bg-zinc-900 px-3 py-1.5 text-xs font-medium text-zinc-200 hover:bg-zinc-800"
            >
              {paused ? <Play className="h-3.5 w-3.5" /> : <Pause className="h-3.5 w-3.5" />}
              {paused ? "Resume" : "Pause"}
            </button>
            <button
              onClick={handleImport}
              className="inline-flex items-center gap-1.5 rounded-md bg-sky-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-sky-500"
            >
              <Plus className="h-3.5 w-3.5" />
              Import Wallpaper
            </button>
          </div>
        </header>

        {/* Status / Error Banner */}
        {(statusMsg || errorMsg) && (
          <div className="px-6 pt-3">
            {errorMsg && (
              <div className="flex items-center gap-2 rounded-md border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-300">
                <AlertCircle className="h-4 w-4 shrink-0" />
                <span>{errorMsg}</span>
              </div>
            )}
            {statusMsg && !errorMsg && (
              <div className="flex items-center gap-2 rounded-md border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-300">
                <CheckCircle2 className="h-4 w-4 shrink-0" />
                <span>{statusMsg}</span>
              </div>
            )}
          </div>
        )}

        {/* Tab Views */}
        <div className="flex-1 overflow-y-auto p-6">
          {tab === "dashboard" && (
            <div className="space-y-6">
              <div className="grid grid-cols-3 gap-4">
                <div className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-4">
                  <div className="text-xs text-zinc-400">Detected Monitors</div>
                  <div className="mt-1 text-2xl font-semibold">{monitors.length}</div>
                </div>
                <div className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-4">
                  <div className="text-xs text-zinc-400">Library Wallpapers</div>
                  <div className="mt-1 text-2xl font-semibold">{wallpapers.length}</div>
                </div>
                <div className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-4">
                  <div className="text-xs text-zinc-400">Active Assignments</div>
                  <div className="mt-1 text-2xl font-semibold">{assignments.length}</div>
                </div>
              </div>

              <div className="rounded-lg border border-zinc-800 bg-zinc-900/40 p-4">
                <h2 className="text-sm font-medium text-zinc-200 mb-3">Active Monitors</h2>
                <div className="space-y-2">
                  {monitors.map((m) => {
                    const assign = assignments.find((a) => a.monitorId === m.id);
                    const wp = wallpapers.find((w) => w.id === assign?.wallpaperId);
                    return (
                      <div
                        key={m.id}
                        className="flex items-center justify-between rounded-md border border-zinc-800 bg-zinc-950/60 px-3 py-2.5 text-sm"
                      >
                        <div>
                          <div className="font-medium">{m.name}</div>
                          <div className="text-xs text-zinc-400">
                            {m.width} × {m.height} • Scale {Math.round(m.dpiScale * 100)}%
                          </div>
                        </div>
                        <div className="text-xs text-zinc-300">
                          {wp ? wp.title : "No wallpaper assigned"}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            </div>
          )}

          {tab === "library" && (
            <div className="space-y-4">
              <div className="flex items-center gap-3">
                <input
                  type="text"
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                  placeholder="Search wallpapers..."
                  className="w-64 rounded-md border border-zinc-800 bg-zinc-900 px-3 py-1.5 text-sm text-zinc-100 placeholder:text-zinc-500"
                />
                <select
                  value={selectedMonitor}
                  onChange={(e) => setSelectedMonitor(e.target.value)}
                  className="rounded-md border border-zinc-800 bg-zinc-900 px-3 py-1.5 text-sm text-zinc-100"
                >
                  {monitors.map((m) => (
                    <option key={m.id} value={m.id}>
                      Target: {m.name}
                    </option>
                  ))}
                </select>
              </div>

              {filteredWallpapers.length === 0 ? (
                <div className="rounded-lg border border-dashed border-zinc-800 p-12 text-center text-sm text-zinc-400">
                  No wallpapers in library. Click "Import Wallpaper" to add images.
                </div>
              ) : (
                <div className="grid grid-cols-3 gap-4">
                  {filteredWallpapers.map((wp) => (
                    <div
                      key={wp.id}
                      className="overflow-hidden rounded-lg border border-zinc-800 bg-zinc-900/50"
                    >
                      <div className="aspect-video bg-zinc-950 flex items-center justify-center overflow-hidden">
                        {wp.mediaType === "static_image" || wp.mediaType === "gif" ? (
                          <img
                            src={convertFileSrc(wp.filePath)}
                            alt={wp.title}
                            className="h-full w-full object-cover"
                            loading="lazy"
                          />
                        ) : (
                          <span className="text-xs uppercase tracking-wider text-zinc-500">
                            {wp.mediaType}
                          </span>
                        )}
                      </div>
                      <div className="p-3 space-y-2">
                        <div className="flex items-center justify-between">
                          <div className="truncate text-sm font-medium">{wp.title}</div>
                          <button
                            onClick={async () => {
                              await lumoraApi.toggleFavorite(wp.id);
                              refreshAll();
                            }}
                            className={`p-1 rounded ${
                              wp.isFavorite ? "text-rose-400" : "text-zinc-500 hover:text-zinc-300"
                            }`}
                            aria-label="Toggle favorite"
                          >
                            <Heart className="h-4 w-4" />
                          </button>
                        </div>
                        <div className="text-xs text-zinc-400">
                          {wp.width && wp.height ? `${wp.width}×${wp.height}` : wp.mediaType}
                        </div>
                        <div className="flex items-center gap-2 pt-1">
                          <button
                            onClick={() => handleApply(wp.id)}
                            className="flex-1 rounded-md bg-sky-600 px-2.5 py-1.5 text-xs font-medium text-white hover:bg-sky-500"
                          >
                            Apply
                          </button>
                          <button
                            onClick={async () => {
                              await lumoraApi.deleteWallpaper(wp.id);
                              refreshAll();
                            }}
                            className="rounded-md border border-zinc-800 p-1.5 text-zinc-400 hover:text-red-400"
                            aria-label="Delete wallpaper"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {tab === "monitors" && (
            <div className="space-y-3">
              {monitors.map((m) => (
                <div
                  key={m.id}
                  className="flex items-center justify-between rounded-lg border border-zinc-800 bg-zinc-900/50 p-4"
                >
                  <div>
                    <div className="text-sm font-medium">{m.name}</div>
                    <div className="text-xs text-zinc-400">
                      Position ({m.x}, {m.y}) • {m.width}×{m.height} • DPI {Math.round(m.dpiScale * 100)}%
                    </div>
                  </div>
                  <span className="rounded border border-zinc-700 px-2 py-0.5 text-xs text-zinc-300">
                    {m.isPrimary ? "Primary" : "Secondary"}
                  </span>
                </div>
              ))}
            </div>
          )}

          {tab === "performance" && (
            <div className="space-y-6">
              <div className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-4 space-y-3">
                <h2 className="text-sm font-medium">Performance Profile</h2>
                <div className="grid grid-cols-3 gap-3">
                  {[
                    { id: "ultra_saver", title: "Ultra Saver", desc: "Lowest RAM & battery" },
                    { id: "balanced", title: "Balanced", desc: "Recommended default" },
                    { id: "performance", title: "Performance", desc: "Max FPS & quality" },
                  ].map((p) => (
                    <button
                      key={p.id}
                      onClick={() => handleProfileChange(p.id)}
                      className={`rounded-md border p-3 text-left transition-colors ${
                        profile === p.id
                          ? "border-sky-500 bg-sky-500/10"
                          : "border-zinc-800 bg-zinc-950/50 hover:border-zinc-700"
                      }`}
                    >
                      <div className="text-sm font-medium">{p.title}</div>
                      <div className="text-xs text-zinc-400">{p.desc}</div>
                    </button>
                  ))}
                </div>
              </div>

              {metrics && (
                <div className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-4 space-y-2 text-sm">
                  <h2 className="font-medium mb-2">Live Process Telemetry</h2>
                  <div className="flex justify-between text-zinc-300">
                    <span>Process RAM</span>
                    <span className="font-mono">{metrics.processRamMb.toFixed(1)} MB</span>
                  </div>
                  <div className="flex justify-between text-zinc-300">
                    <span>CPU Usage</span>
                    <span className="font-mono">{metrics.cpuUsagePercent.toFixed(1)}%</span>
                  </div>
                  <div className="flex justify-between text-zinc-300">
                    <span>Power Source</span>
                    <span>{metrics.onBattery ? `Battery (${metrics.batteryPercent ?? "?"}%)` : "AC Power"}</span>
                  </div>
                  <div className="flex justify-between text-zinc-300">
                    <span>Fullscreen App Detected</span>
                    <span>{metrics.fullscreenAppDetected ? "Yes" : "No"}</span>
                  </div>
                </div>
              )}
            </div>
          )}

          {tab === "settings" && (
            <div className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-4 text-sm text-zinc-300 space-y-2">
              <div className="font-medium text-zinc-100">About Lumora</div>
              <p className="text-xs text-zinc-400">
                Lumora v0.1.0 — Native-first Windows wallpaper engine built with Tauri 2, Rust, Win32 WorkerW, and SQLite.
              </p>
            </div>
          )}
        </div>
      </main>
    </div>
  );
}
