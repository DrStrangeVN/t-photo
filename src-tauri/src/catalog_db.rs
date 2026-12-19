// language: Rust, file: src-tauri/src/catalog_db.rs, target: macOS aarch64
use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tphoto_engine::{DevelopParams, ExifMetadata};
use tphoto_presets::PhotoPreset;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogPhoto {
    pub id: String,
    pub path: String,
    pub filename: String,
    pub width: u32,
    pub height: u32,
    pub file_size: u64,
    pub format_label: String,
    pub rating: u8,          // 0..=5
    pub flag: String,        // "none" | "pick" | "reject"
    pub color_label: String, // "none" | "red" | "yellow" | "green" | "blue" | "purple"
    pub edited: bool,
    pub develop: DevelopParams,
    pub exif: ExifMetadata,
    pub imported_at: String,
    #[serde(default)]
    pub stack_id: Option<String>,
    #[serde(default)]
    pub parent_photo_id: Option<String>,
    #[serde(default)]
    pub copy_name: Option<String>,
}

/// Strip virtual copy `#vc=...` suffix to resolve the actual image file path on disk.
pub fn resolve_disk_path(stored_path: &str) -> &str {
    stored_path.split("#vc=").next().unwrap_or(stored_path)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogCollection {
    pub id: String,
    pub name: String,
    pub kind: String, // "manual" | "smart"
    pub query_json: Option<String>,
    pub photo_count: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoSnapshot {
    pub id: String,
    pub photo_id: String,
    pub name: String,
    pub develop: DevelopParams,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpLogEntry {
    pub id: i64,
    pub action: String,
    pub summary: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StyleProfileSummary {
    pub id: String,
    pub name: String,
    pub sample_count: usize,
    pub bw_ratio: f32,
    pub preferred_lut_id: Option<String>,
    pub created_at: String,
}

pub struct CatalogDb {
    conn: Connection,
}

impl CatalogDb {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS photos (
                id TEXT PRIMARY KEY,
                path TEXT UNIQUE NOT NULL,
                filename TEXT NOT NULL,
                width INTEGER NOT NULL,
                height INTEGER NOT NULL,
                file_size INTEGER NOT NULL,
                format_label TEXT NOT NULL,
                rating INTEGER NOT NULL DEFAULT 0,
                flag TEXT NOT NULL DEFAULT 'none',
                color_label TEXT NOT NULL DEFAULT 'none',
                edited INTEGER NOT NULL DEFAULT 0,
                develop_json TEXT NOT NULL,
                exif_json TEXT NOT NULL,
                imported_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS snapshots (
                id TEXT PRIMARY KEY,
                photo_id TEXT NOT NULL,
                name TEXT NOT NULL,
                develop_json TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS user_presets (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                category TEXT NOT NULL,
                description TEXT NOT NULL,
                tags_json TEXT NOT NULL,
                source TEXT NOT NULL,
                favorite INTEGER NOT NULL DEFAULT 0,
                params_json TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS favorite_presets (
                preset_id TEXT PRIMARY KEY
            );
            CREATE TABLE IF NOT EXISTS mcp_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                action TEXT NOT NULL,
                summary TEXT NOT NULL,
                timestamp TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS app_meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS collections (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT 'manual',
                query_json TEXT,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS collection_photos (
                collection_id TEXT NOT NULL,
                photo_id TEXT NOT NULL,
                added_at TEXT NOT NULL,
                PRIMARY KEY (collection_id, photo_id)
            );
            CREATE TABLE IF NOT EXISTS style_profiles (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                sample_count INTEGER NOT NULL,
                profile_json TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            ",
        )
        .map_err(|e| e.to_string())?;

        // Safe additive column migrations for existing T-Photo v1.0.0 SQLite catalogs
        for stmt in [
            "ALTER TABLE photos ADD COLUMN stack_id TEXT",
            "ALTER TABLE photos ADD COLUMN parent_photo_id TEXT",
            "ALTER TABLE photos ADD COLUMN copy_name TEXT",
        ] {
            let _ = conn.execute(stmt, []);
        }

        Ok(Self { conn })
    }

    pub fn upsert_photo(&self, photo: &CatalogPhoto) -> Result<(), String> {
        let dev_json = serde_json::to_string(&photo.develop).map_err(|e| e.to_string())?;
        let exif_json = serde_json::to_string(&photo.exif).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT INTO photos (id, path, filename, width, height, file_size, format_label, rating, flag, color_label, edited, develop_json, exif_json, imported_at, stack_id, parent_photo_id, copy_name)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                 ON CONFLICT(path) DO UPDATE SET
                   width=excluded.width,
                   height=excluded.height,
                   file_size=excluded.file_size,
                   exif_json=excluded.exif_json",
                params![
                    photo.id,
                    photo.path,
                    photo.filename,
                    photo.width,
                    photo.height,
                    photo.file_size as i64,
                    photo.format_label,
                    photo.rating as i64,
                    photo.flag,
                    photo.color_label,
                    if photo.edited { 1 } else { 0 },
                    dev_json,
                    exif_json,
                    photo.imported_at,
                    photo.stack_id,
                    photo.parent_photo_id,
                    photo.copy_name,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn row_to_catalog_photo(row: &rusqlite::Row<'_>) -> rusqlite::Result<CatalogPhoto> {
        let dev_str: String = row.get(11)?;
        let exif_str: String = row.get(12)?;
        let develop = serde_json::from_str(&dev_str).unwrap_or_default();
        let exif = serde_json::from_str(&exif_str).unwrap_or_default();
        Ok(CatalogPhoto {
            id: row.get(0)?,
            path: row.get(1)?,
            filename: row.get(2)?,
            width: row.get::<_, i64>(3)? as u32,
            height: row.get::<_, i64>(4)? as u32,
            file_size: row.get::<_, i64>(5)? as u64,
            format_label: row.get(6)?,
            rating: row.get::<_, i64>(7)? as u8,
            flag: row.get(8)?,
            color_label: row.get(9)?,
            edited: row.get::<_, i64>(10)? != 0,
            develop,
            exif,
            imported_at: row.get(13)?,
            stack_id: row.get(14).ok().flatten(),
            parent_photo_id: row.get(15).ok().flatten(),
            copy_name: row.get(16).ok().flatten(),
        })
    }

    pub fn list_photos(&self) -> Result<Vec<CatalogPhoto>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, path, filename, width, height, file_size, format_label, rating, flag, color_label, edited, develop_json, exif_json, imported_at, stack_id, parent_photo_id, copy_name
                 FROM photos ORDER BY imported_at DESC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], Self::row_to_catalog_photo)
            .map_err(|e| e.to_string())?;

        Ok(rows.flatten().collect())
    }

    pub fn get_photo(&self, photo_id: &str) -> Result<Option<CatalogPhoto>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, path, filename, width, height, file_size, format_label, rating, flag, color_label, edited, develop_json, exif_json, imported_at, stack_id, parent_photo_id, copy_name
                 FROM photos WHERE id = ?1 LIMIT 1",
            )
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![photo_id], Self::row_to_catalog_photo)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(Ok(photo)) => Ok(Some(photo)),
            Some(Err(e)) => Err(e.to_string()),
            None => Ok(None),
        }
    }

    pub fn get_photo_by_path(&self, path: &str) -> Result<Option<CatalogPhoto>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, path, filename, width, height, file_size, format_label, rating, flag, color_label, edited, develop_json, exif_json, imported_at, stack_id, parent_photo_id, copy_name
                 FROM photos WHERE path = ?1 LIMIT 1",
            )
            .map_err(|e| e.to_string())?;
        let mut rows = stmt
            .query_map(params![path], Self::row_to_catalog_photo)
            .map_err(|e| e.to_string())?;
        match rows.next() {
            Some(Ok(photo)) => Ok(Some(photo)),
            Some(Err(e)) => Err(e.to_string()),
            None => Ok(None),
        }
    }

    pub fn count_photos(&self) -> Result<usize, String> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM photos", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        Ok(count.max(0) as usize)
    }

    pub fn update_develop(&self, photo_id: &str, develop: &DevelopParams) -> Result<(), String> {
        let dev_json = serde_json::to_string(develop).map_err(|e| e.to_string())?;
        let edited = *develop != DevelopParams::default();
        self.conn
            .execute(
                "UPDATE photos SET develop_json = ?1, edited = ?2 WHERE id = ?3",
                params![dev_json, if edited { 1 } else { 0 }, photo_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_photo_path(
        &self,
        photo_id: &str,
        new_path: &str,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE photos SET path = ?1, width = ?2, height = ?3, edited = 1 WHERE id = ?4",
                params![new_path, width as i64, height as i64, photo_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_metadata(
        &self,
        photo_id: &str,
        rating: Option<u8>,
        flag: Option<&str>,
        color_label: Option<&str>,
    ) -> Result<(), String> {
        if let Some(r) = rating {
            self.conn
                .execute(
                    "UPDATE photos SET rating = ?1 WHERE id = ?2",
                    params![r.min(5) as i64, photo_id],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(f) = flag {
            self.conn
                .execute(
                    "UPDATE photos SET flag = ?1 WHERE id = ?2",
                    params![f, photo_id],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(c) = color_label {
            self.conn
                .execute(
                    "UPDATE photos SET color_label = ?1 WHERE id = ?2",
                    params![c, photo_id],
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn delete_photo(&self, photo_id: &str) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM snapshots WHERE photo_id = ?1",
                params![photo_id],
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "DELETE FROM collection_photos WHERE photo_id = ?1",
                params![photo_id],
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .execute("DELETE FROM photos WHERE id = ?1", params![photo_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Create a zero-disk-cost Virtual Copy referencing the same source file with independent DevelopParams.
    pub fn create_virtual_copy(
        &self,
        source_photo_id: &str,
        copy_name: Option<&str>,
    ) -> Result<CatalogPhoto, String> {
        let src = self
            .get_photo(source_photo_id)?
            .ok_or_else(|| format!("Source photo not found: {source_photo_id}"))?;
        let new_id = uuid::Uuid::new_v4().to_string();
        let disk_path = resolve_disk_path(&src.path);
        let label = copy_name
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "Copy".to_string());
        let copy = CatalogPhoto {
            id: new_id.clone(),
            path: format!("{disk_path}#vc={}", &new_id[..8]),
            filename: format!("{} ({label})", src.filename),
            width: src.width,
            height: src.height,
            file_size: src.file_size,
            format_label: src.format_label,
            rating: src.rating,
            flag: src.flag,
            color_label: src.color_label,
            edited: src.edited,
            develop: src.develop,
            exif: src.exif,
            imported_at: Utc::now().to_rfc3339(),
            stack_id: src.stack_id.or_else(|| Some(src.id.clone())),
            parent_photo_id: Some(src.parent_photo_id.unwrap_or(src.id)),
            copy_name: Some(label),
        };
        self.upsert_photo(&copy)?;
        Ok(copy)
    }

    pub fn set_photo_stack(
        &self,
        photo_ids: &[String],
        stack_id: Option<&str>,
    ) -> Result<(), String> {
        for id in photo_ids {
            self.conn
                .execute(
                    "UPDATE photos SET stack_id = ?1 WHERE id = ?2",
                    params![stack_id, id],
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn list_collections(&self) -> Result<Vec<CatalogCollection>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT c.id, c.name, c.kind, c.query_json, c.created_at,
                        (SELECT COUNT(*) FROM collection_photos cp WHERE cp.collection_id = c.id)
                 FROM collections c ORDER BY c.created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(CatalogCollection {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    kind: row.get(2)?,
                    query_json: row.get(3)?,
                    created_at: row.get(4)?,
                    photo_count: row.get::<_, i64>(5).unwrap_or(0).max(0) as usize,
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(rows.flatten().collect())
    }

    pub fn create_collection(
        &self,
        name: &str,
        kind: &str,
        query_json: Option<&str>,
    ) -> Result<CatalogCollection, String> {
        let col = CatalogCollection {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.trim().to_string(),
            kind: if kind == "smart" {
                "smart".to_string()
            } else {
                "manual".to_string()
            },
            query_json: query_json.map(|s| s.to_string()),
            photo_count: 0,
            created_at: Utc::now().to_rfc3339(),
        };
        self.conn
            .execute(
                "INSERT INTO collections (id, name, kind, query_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![col.id, col.name, col.kind, col.query_json, col.created_at],
            )
            .map_err(|e| e.to_string())?;
        Ok(col)
    }

    pub fn delete_collection(&self, collection_id: &str) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM collection_photos WHERE collection_id = ?1",
                params![collection_id],
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "DELETE FROM collections WHERE id = ?1",
                params![collection_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_photos_to_collection(
        &self,
        collection_id: &str,
        photo_ids: &[String],
    ) -> Result<usize, String> {
        let now = Utc::now().to_rfc3339();
        let mut count = 0usize;
        for pid in photo_ids {
            count += self
                .conn
                .execute(
                    "INSERT OR IGNORE INTO collection_photos (collection_id, photo_id, added_at) VALUES (?1, ?2, ?3)",
                    params![collection_id, pid, now],
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(count)
    }

    pub fn remove_photo_from_collection(
        &self,
        collection_id: &str,
        photo_id: &str,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM collection_photos WHERE collection_id = ?1 AND photo_id = ?2",
                params![collection_id, photo_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_collection_photo_ids(&self, collection_id: &str) -> Result<Vec<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT photo_id FROM collection_photos WHERE collection_id = ?1 ORDER BY added_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![collection_id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        Ok(rows.flatten().collect())
    }

    pub fn add_snapshot(
        &self,
        photo_id: &str,
        name: &str,
        develop: &DevelopParams,
    ) -> Result<PhotoSnapshot, String> {
        let snap = PhotoSnapshot {
            id: uuid::Uuid::new_v4().to_string(),
            photo_id: photo_id.to_string(),
            name: name.to_string(),
            develop: develop.clone(),
            created_at: Utc::now().to_rfc3339(),
        };
        let dev_json = serde_json::to_string(&snap.develop).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT INTO snapshots (id, photo_id, name, develop_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![snap.id, snap.photo_id, snap.name, dev_json, snap.created_at],
            )
            .map_err(|e| e.to_string())?;
        Ok(snap)
    }

    pub fn list_snapshots(&self, photo_id: &str) -> Result<Vec<PhotoSnapshot>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, photo_id, name, develop_json, created_at FROM snapshots WHERE photo_id = ?1 ORDER BY created_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![photo_id], |row| {
                let dev_str: String = row.get(3)?;
                Ok(PhotoSnapshot {
                    id: row.get(0)?,
                    photo_id: row.get(1)?,
                    name: row.get(2)?,
                    develop: serde_json::from_str(&dev_str).unwrap_or_default(),
                    created_at: row.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(rows.flatten().collect())
    }

    pub fn save_user_preset(&self, preset: &PhotoPreset) -> Result<(), String> {
        let tags_json = serde_json::to_string(&preset.tags).map_err(|e| e.to_string())?;
        let params_json = serde_json::to_string(&preset.params).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO user_presets (id, name, category, description, tags_json, source, favorite, params_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    preset.id,
                    preset.name,
                    preset.category,
                    preset.description,
                    tags_json,
                    preset.source,
                    if preset.favorite { 1 } else { 0 },
                    params_json,
                    Utc::now().to_rfc3339(),
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn save_user_presets_batch(&self, presets: &[PhotoPreset]) -> Result<usize, String> {
        if presets.is_empty() {
            return Ok(0);
        }
        self.conn
            .execute_batch("BEGIN IMMEDIATE;")
            .map_err(|e| e.to_string())?;
        let now = Utc::now().to_rfc3339();
        let mut inserted = 0usize;
        let res: Result<(), String> = (|| {
            let mut stmt = self
                .conn
                .prepare(
                    "INSERT OR REPLACE INTO user_presets (id, name, category, description, tags_json, source, favorite, params_json, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )
                .map_err(|e| e.to_string())?;
            for preset in presets {
                let tags_json = serde_json::to_string(&preset.tags).map_err(|e| e.to_string())?;
                let params_json =
                    serde_json::to_string(&preset.params).map_err(|e| e.to_string())?;
                stmt.execute(params![
                    preset.id,
                    preset.name,
                    preset.category,
                    preset.description,
                    tags_json,
                    preset.source,
                    if preset.favorite { 1 } else { 0 },
                    params_json,
                    now,
                ])
                .map_err(|e| e.to_string())?;
                inserted += 1;
            }
            Ok(())
        })();
        match res {
            Ok(()) => {
                self.conn
                    .execute_batch("COMMIT;")
                    .map_err(|e| e.to_string())?;
                Ok(inserted)
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(err)
            }
        }
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM app_meta WHERE key = ?1")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt.query(params![key]).map_err(|e| e.to_string())?;
        if let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let val: String = row.get(0).map_err(|e| e.to_string())?;
            Ok(Some(val))
        } else {
            Ok(None)
        }
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO app_meta (key, value) VALUES (?1, ?2)",
                params![key, value],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_user_presets(&self) -> Result<Vec<PhotoPreset>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, category, description, tags_json, source, favorite, params_json FROM user_presets ORDER BY created_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                let tags_str: String = row.get(4)?;
                let params_str: String = row.get(7)?;
                Ok(PhotoPreset {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    category: row.get(2)?,
                    description: row.get(3)?,
                    tags: serde_json::from_str(&tags_str).unwrap_or_default(),
                    source: row.get(5)?,
                    favorite: row.get::<_, i64>(6)? != 0,
                    params: serde_json::from_str(&params_str).unwrap_or_default(),
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(rows.flatten().collect())
    }

    pub fn toggle_favorite_preset(&self, preset_id: &str) -> Result<bool, String> {
        let exists: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM favorite_presets WHERE preset_id = ?1",
                params![preset_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if exists > 0 {
            self.conn
                .execute(
                    "DELETE FROM favorite_presets WHERE preset_id = ?1",
                    params![preset_id],
                )
                .map_err(|e| e.to_string())?;
            Ok(false)
        } else {
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO favorite_presets (preset_id) VALUES (?1)",
                    params![preset_id],
                )
                .map_err(|e| e.to_string())?;
            Ok(true)
        }
    }

    pub fn list_favorite_preset_ids(&self) -> Result<Vec<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT preset_id FROM favorite_presets")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        Ok(rows.flatten().collect())
    }

    pub fn log_mcp(&self, action: &str, summary: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO mcp_logs (action, summary, timestamp) VALUES (?1, ?2, ?3)",
                params![action, summary, Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_mcp_logs(&self, limit: usize) -> Result<Vec<McpLogEntry>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, action, summary, timestamp FROM mcp_logs ORDER BY id DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(McpLogEntry {
                    id: row.get(0)?,
                    action: row.get(1)?,
                    summary: row.get(2)?,
                    timestamp: row.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(rows.flatten().collect())
    }

    pub fn save_style_profile(
        &self,
        profile: &tphoto_ai::PersonalStyleProfile,
    ) -> Result<StyleProfileSummary, String> {
        let p_json = serde_json::to_string(profile).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO style_profiles (id, name, sample_count, profile_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    profile.id,
                    profile.name,
                    profile.sample_count as i64,
                    p_json,
                    profile.created_at,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(StyleProfileSummary {
            id: profile.id.clone(),
            name: profile.name.clone(),
            sample_count: profile.sample_count,
            bw_ratio: profile.bw_ratio,
            preferred_lut_id: profile.preferred_lut_id.clone(),
            created_at: profile.created_at.clone(),
        })
    }

    pub fn list_style_profiles(&self) -> Result<Vec<StyleProfileSummary>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, sample_count, profile_json, created_at
                 FROM style_profiles ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                let id: String = row.get(0)?;
                let name: String = row.get(1)?;
                let sample_count = row.get::<_, i64>(2)?.max(0) as usize;
                let p_json: String = row.get(3)?;
                let created_at: String = row.get(4)?;
                let parsed: Option<tphoto_ai::PersonalStyleProfile> =
                    serde_json::from_str(&p_json).ok();
                Ok(StyleProfileSummary {
                    id,
                    name,
                    sample_count,
                    bw_ratio: parsed.as_ref().map(|p| p.bw_ratio).unwrap_or(0.0),
                    preferred_lut_id: parsed.and_then(|p| p.preferred_lut_id),
                    created_at,
                })
            })
            .map_err(|e| e.to_string())?;
        Ok(rows.flatten().collect())
    }

    pub fn get_style_profile(
        &self,
        profile_id: &str,
    ) -> Result<Option<tphoto_ai::PersonalStyleProfile>, String> {
        let res = self.conn.query_row(
            "SELECT profile_json FROM style_profiles WHERE id = ?1 LIMIT 1",
            params![profile_id],
            |row| row.get::<_, String>(0),
        );
        match res {
            Ok(s) => serde_json::from_str(&s)
                .map(Some)
                .map_err(|e| format!("Corrupt T-Style profile JSON: {e}")),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn delete_style_profile(&self, profile_id: &str) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM style_profiles WHERE id = ?1",
                params![profile_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tphoto_engine::ExifMetadata;

    #[test]
    fn sqlite_catalog_crud_snapshots_favorites_and_mcp_logs() {
        let dir = std::env::temp_dir().join(format!("tphoto_db_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let img_path = dir.join("dummy.jpg");
        std::fs::write(&img_path, b"dummy").expect("write dummy");

        let db = CatalogDb::open(&dir.join("cat.sqlite3")).expect("open db");
        let photo = CatalogPhoto {
            id: "p1".into(),
            path: img_path.display().to_string(),
            filename: "dummy.jpg".into(),
            width: 1200,
            height: 800,
            file_size: 5,
            format_label: "JPG".into(),
            rating: 0,
            flag: "none".into(),
            color_label: "none".into(),
            edited: false,
            develop: DevelopParams::default(),
            exif: ExifMetadata::default(),
            imported_at: Utc::now().to_rfc3339(),
            stack_id: None,
            parent_photo_id: None,
            copy_name: None,
        };
        db.upsert_photo(&photo).expect("upsert");
        assert_eq!(db.list_photos().expect("list").len(), 1);

        let dev = DevelopParams {
            exposure: 0.75,
            contrast: 20.0,
            ..DevelopParams::default()
        };
        db.update_develop("p1", &dev).expect("update dev");
        db.update_metadata("p1", Some(5), Some("pick"), Some("red"))
            .expect("update meta");
        let fetched = db.get_photo("p1").expect("get").expect("exists");
        assert!(fetched.edited);
        assert_eq!(fetched.rating, 5);
        assert_eq!(fetched.flag, "pick");
        assert_eq!(fetched.color_label, "red");
        assert!((fetched.develop.exposure - 0.75).abs() < 1e-4);

        let snap = db.add_snapshot("p1", "Warm V1", &dev).expect("add snap");
        assert_eq!(snap.name, "Warm V1");
        assert_eq!(db.list_snapshots("p1").expect("list snaps").len(), 1);

        assert!(db.toggle_favorite_preset("vn-dalat-mist").expect("fav on"));
        assert_eq!(db.list_favorite_preset_ids().expect("favs").len(), 1);
        assert!(!db.toggle_favorite_preset("vn-dalat-mist").expect("fav off"));

        db.log_mcp("apply_preset", "Applied vn-dalat-mist")
            .expect("log mcp");
        assert_eq!(db.list_mcp_logs(10).expect("list logs").len(), 1);

        db.delete_photo("p1").expect("delete");
        assert!(db.list_photos().expect("empty").is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
