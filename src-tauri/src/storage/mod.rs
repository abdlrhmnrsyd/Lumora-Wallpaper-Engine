use anyhow::{Context, Result};
use chrono::Utc;
use parking_lot::Mutex;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tracing::info;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MediaType {
    StaticImage,
    Video,
    Gif,
    Html,
    Shader,
}

impl MediaType {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaType::StaticImage => "static_image",
            MediaType::Video => "video",
            MediaType::Gif => "gif",
            MediaType::Html => "html",
            MediaType::Shader => "shader",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "video" => MediaType::Video,
            "gif" => MediaType::Gif,
            "html" => MediaType::Html,
            "shader" => MediaType::Shader,
            _ => MediaType::StaticImage,
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" => Some(MediaType::StaticImage),
            "mp4" | "webm" | "mkv" | "mov" | "avi" => Some(MediaType::Video),
            "gif" => Some(MediaType::Gif),
            "html" | "htm" => Some(MediaType::Html),
            "wgsl" => Some(MediaType::Shader),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperRecord {
    pub id: String,
    pub title: String,
    pub file_path: String,
    pub media_type: MediaType,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub file_size: u64,
    pub category: String,
    pub is_favorite: bool,
    pub created_at: String,
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorAssignment {
    pub monitor_id: String,
    pub wallpaper_id: String,
    pub scaling_mode: String,
    pub volume: f32,
    pub muted: bool,
    pub updated_at: String,
}

pub struct Database {
    conn: Mutex<Connection>,
    db_path: PathBuf,
}

impl Database {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create database directory: {}", parent.display()))?;
        }
        let conn = Connection::open(db_path)
            .with_context(|| format!("Failed to open SQLite database: {}", db_path.display()))?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;

        let db = Self {
            conn: Mutex::new(conn),
            db_path: db_path.to_path_buf(),
        };
        db.run_migrations()?;
        Ok(db)
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    fn run_migrations(&self) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );",
        )?;

        let current_version: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);

        if current_version < 1 {
            info!("Applying SQLite migration v1");
            conn.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS wallpapers (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    file_path TEXT NOT NULL UNIQUE,
                    media_type TEXT NOT NULL,
                    width INTEGER,
                    height INTEGER,
                    file_size INTEGER NOT NULL DEFAULT 0,
                    category TEXT NOT NULL DEFAULT 'Uncategorized',
                    is_favorite INTEGER NOT NULL DEFAULT 0,
                    created_at TEXT NOT NULL,
                    last_used_at TEXT
                );

                CREATE TABLE IF NOT EXISTS assignments (
                    monitor_id TEXT PRIMARY KEY,
                    wallpaper_id TEXT NOT NULL,
                    scaling_mode TEXT NOT NULL DEFAULT 'fill',
                    volume REAL NOT NULL DEFAULT 0.0,
                    muted INTEGER NOT NULL DEFAULT 1,
                    updated_at TEXT NOT NULL,
                    FOREIGN KEY (wallpaper_id) REFERENCES wallpapers(id) ON DELETE CASCADE
                );

                CREATE TABLE IF NOT EXISTS settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );

                INSERT OR IGNORE INTO settings (key, value) VALUES
                    ('performance_profile', 'balanced'),
                    ('pause_on_fullscreen', 'true'),
                    ('pause_on_battery', 'false'),
                    ('theme', 'dark'),
                    ('launch_on_startup', 'false');

                INSERT INTO schema_migrations (version, applied_at) VALUES (1, datetime('now'));
                ",
            )?;
        }
        Ok(())
    }

    pub fn insert_wallpaper(&self, record: &WallpaperRecord) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO wallpapers (id, title, file_path, media_type, width, height, file_size, category, is_favorite, created_at, last_used_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(file_path) DO UPDATE SET
                title = excluded.title,
                width = excluded.width,
                height = excluded.height,
                file_size = excluded.file_size",
            params![
                record.id,
                record.title,
                record.file_path,
                record.media_type.as_str(),
                record.width,
                record.height,
                record.file_size as i64,
                record.category,
                record.is_favorite as i32,
                record.created_at,
                record.last_used_at,
            ],
        )?;
        Ok(())
    }

    pub fn list_wallpapers(&self) -> Result<Vec<WallpaperRecord>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, title, file_path, media_type, width, height, file_size, category, is_favorite, created_at, last_used_at
             FROM wallpapers
             ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let media_str: String = row.get(3)?;
            Ok(WallpaperRecord {
                id: row.get(0)?,
                title: row.get(1)?,
                file_path: row.get(2)?,
                media_type: MediaType::from_str(&media_str),
                width: row.get(4)?,
                height: row.get(5)?,
                file_size: row.get::<_, i64>(6)? as u64,
                category: row.get(7)?,
                is_favorite: row.get::<_, i32>(8)? != 0,
                created_at: row.get(9)?,
                last_used_at: row.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_wallpaper(&self, id: &str) -> Result<Option<WallpaperRecord>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, title, file_path, media_type, width, height, file_size, category, is_favorite, created_at, last_used_at
             FROM wallpapers WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            let media_str: String = row.get(3)?;
            Ok(Some(WallpaperRecord {
                id: row.get(0)?,
                title: row.get(1)?,
                file_path: row.get(2)?,
                media_type: MediaType::from_str(&media_str),
                width: row.get(4)?,
                height: row.get(5)?,
                file_size: row.get::<_, i64>(6)? as u64,
                category: row.get(7)?,
                is_favorite: row.get::<_, i32>(8)? != 0,
                created_at: row.get(9)?,
                last_used_at: row.get(10)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn delete_wallpaper(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM wallpapers WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn toggle_favorite(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE wallpapers SET is_favorite = CASE WHEN is_favorite = 0 THEN 1 ELSE 0 END WHERE id = ?1",
            params![id],
        )?;
        let fav: i32 = conn.query_row(
            "SELECT is_favorite FROM wallpapers WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )?;
        Ok(fav != 0)
    }

    pub fn set_assignment(&self, assignment: &MonitorAssignment) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO assignments (monitor_id, wallpaper_id, scaling_mode, volume, muted, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(monitor_id) DO UPDATE SET
                wallpaper_id = excluded.wallpaper_id,
                scaling_mode = excluded.scaling_mode,
                volume = excluded.volume,
                muted = excluded.muted,
                updated_at = excluded.updated_at",
            params![
                assignment.monitor_id,
                assignment.wallpaper_id,
                assignment.scaling_mode,
                assignment.volume,
                assignment.muted as i32,
                assignment.updated_at,
            ],
        )?;
        conn.execute(
            "UPDATE wallpapers SET last_used_at = ?1 WHERE id = ?2",
            params![Utc::now().to_rfc3339(), assignment.wallpaper_id],
        )?;
        Ok(())
    }

    pub fn list_assignments(&self) -> Result<Vec<MonitorAssignment>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT monitor_id, wallpaper_id, scaling_mode, volume, muted, updated_at FROM assignments",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(MonitorAssignment {
                monitor_id: row.get(0)?,
                wallpaper_id: row.get(1)?,
                scaling_mode: row.get(2)?,
                volume: row.get(3)?,
                muted: row.get::<_, i32>(4)? != 0,
                updated_at: row.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_database_migrations_and_crud() {
        let temp_dir = std::env::temp_dir().join(format!("lumora_test_{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("lumora.db");
        let db = Database::open(&db_path).expect("open db");

        let wp = WallpaperRecord {
            id: "wp-1".into(),
            title: "Test Wallpaper".into(),
            file_path: "C:\\wallpapers\\test.png".into(),
            media_type: MediaType::StaticImage,
            width: Some(1920),
            height: Some(1080),
            file_size: 1024,
            category: "Nature".into(),
            is_favorite: false,
            created_at: Utc::now().to_rfc3339(),
            last_used_at: None,
        };
        db.insert_wallpaper(&wp).expect("insert");
        let list = db.list_wallpapers().expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Test Wallpaper");

        let fav = db.toggle_favorite("wp-1").expect("toggle fav");
        assert!(fav);

        db.set_assignment(&MonitorAssignment {
            monitor_id: "DISPLAY1".into(),
            wallpaper_id: "wp-1".into(),
            scaling_mode: "fill".into(),
            volume: 0.0,
            muted: true,
            updated_at: Utc::now().to_rfc3339(),
        })
        .expect("assign");
        let assignments = db.list_assignments().expect("list assignments");
        assert_eq!(assignments.len(), 1);

        db.delete_wallpaper("wp-1").expect("delete");
        assert!(db.list_wallpapers().expect("list").is_empty());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
