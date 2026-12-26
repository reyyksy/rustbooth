use anyhow::{Context, Result};
use chrono::{Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

use crate::models::{
    AppSettings, AssetPlacement, CanvasSpec, DeviceTokenPublic, ExportSpec, PhotoSlot,
    PrintLayoutSpec, SessionFileRecord, SessionRecord, TemplateRecord, TemplateSpec, TextElement,
    UserPublic,
};

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)
            .with_context(|| format!("Failed to open SQLite database at {}", path.display()))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;
            PRAGMA synchronous = NORMAL;
            ",
        )?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        db.seed_defaults()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS users (
                id TEXT PRIMARY KEY,
                username TEXT UNIQUE NOT NULL,
                password_hash TEXT NOT NULL,
                role TEXT NOT NULL DEFAULT 'operator',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS auth_sessions (
                token_hash TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                created_at TEXT NOT NULL,
                expires_at TEXT NOT NULL,
                FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS device_tokens (
                id TEXT PRIMARY KEY,
                label TEXT NOT NULL,
                token_hash TEXT UNIQUE NOT NULL,
                created_by TEXT NOT NULL,
                created_at TEXT NOT NULL,
                last_used_at TEXT,
                revoked INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS templates (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                category TEXT NOT NULL DEFAULT 'strip',
                version INTEGER NOT NULL DEFAULT 1,
                is_default INTEGER NOT NULL DEFAULT 0,
                spec_json TEXT NOT NULL,
                overlay_file TEXT,
                logo_file TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                seq_number INTEGER NOT NULL DEFAULT 0,
                gallery_token TEXT UNIQUE NOT NULL,
                event_name TEXT NOT NULL DEFAULT '',
                template_id TEXT,
                template_name TEXT NOT NULL DEFAULT '',
                template_version INTEGER NOT NULL DEFAULT 1,
                template_snapshot_json TEXT,
                status TEXT NOT NULL DEFAULT 'pending',
                filter_used TEXT NOT NULL DEFAULT 'none',
                photo_count INTEGER NOT NULL DEFAULT 0,
                total_bytes INTEGER NOT NULL DEFAULT 0,
                has_gif INTEGER NOT NULL DEFAULT 0,
                has_print INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                completed_at TEXT,
                expires_at TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_sessions_gallery_token ON sessions(gallery_token);
            CREATE INDEX IF NOT EXISTS idx_sessions_created_at ON sessions(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_sessions_status ON sessions(status);

            CREATE TABLE IF NOT EXISTS session_files (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                filename TEXT NOT NULL,
                kind TEXT NOT NULL,
                mime_type TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                UNIQUE(session_id, filename),
                FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )?;

        // Safe migration: add seq_number to existing sessions tables & backfill
        let has_seq: bool = {
            let mut stmt = conn.prepare("PRAGMA table_info(sessions)")?;
            let cols = stmt
                .query_map([], |r| r.get::<_, String>(1))?
                .filter_map(|r| r.ok())
                .collect::<Vec<_>>();
            cols.iter().any(|c| c == "seq_number")
        };
        if !has_seq {
            conn.execute(
                "ALTER TABLE sessions ADD COLUMN seq_number INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        let unnumbered: Vec<String> = {
            let mut stmt = conn.prepare(
                "SELECT id FROM sessions WHERE seq_number <= 0 ORDER BY created_at ASC, rowid ASC",
            )?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))?
                .filter_map(|r| r.ok())
                .collect::<Vec<_>>();
            rows
        };
        if !unnumbered.is_empty() {
            let mut next_seq: i64 = conn.query_row(
                "SELECT COALESCE(MAX(seq_number), 0) FROM sessions",
                [],
                |r| r.get(0),
            )?;
            for sid in unnumbered {
                next_seq += 1;
                conn.execute(
                    "UPDATE sessions SET seq_number = ?1 WHERE id = ?2",
                    params![next_seq, sid],
                )?;
            }
        }
        Ok(())
    }

    fn seed_defaults(&self) -> Result<()> {
        let defaults = [
            ("public_base_url", ""),
            ("default_event_name", "RustBooth Session"),
            ("default_countdown_sec", "3"),
            ("retention_days", "30"),
            ("gif_enabled_default", "true"),
            ("auto_cleanup_enabled", "true"),
        ];
        {
            let conn = self.conn.lock().unwrap();
            for (k, v) in defaults {
                conn.execute(
                    "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
                    params![k, v],
                )?;
            }
            let template_count: i64 =
                conn.query_row("SELECT COUNT(*) FROM templates", [], |r| r.get(0))?;
            if template_count > 0 {
                return Ok(());
            }
        }

        let now = Utc::now().to_rfc3339();
        let seed_templates = default_templates();
        let conn = self.conn.lock().unwrap();
        for (id, name, desc, category, spec) in seed_templates {
            let spec_json = serde_json::to_string(&spec)?;
            conn.execute(
                "INSERT INTO templates (id, name, description, category, version, is_default, spec_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 1, 1, ?5, ?6, ?6)",
                params![id, name, desc, category, spec_json, now],
            )?;
        }
        Ok(())
    }

    // ---- Users & Auth ----

    pub fn has_admin(&self) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM users WHERE role = 'admin'",
            [],
            |r| r.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn upsert_admin(&self, username: &str, password_hash: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM users WHERE username = ?1",
                params![username],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            conn.execute(
                "UPDATE users SET password_hash = ?1, role = 'admin' WHERE id = ?2",
                params![password_hash, id],
            )?;
        } else {
            let id = Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO users (id, username, password_hash, role, created_at) VALUES (?1, ?2, ?3, 'admin', ?4)",
                params![id, username, password_hash, now],
            )?;
        }
        Ok(())
    }

    pub fn create_user(&self, username: &str, password_hash: &str, role: &str) -> Result<UserPublic> {
        let conn = self.conn.lock().unwrap();
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let normalized_role = if role == "admin" { "admin" } else { "operator" };
        conn.execute(
            "INSERT INTO users (id, username, password_hash, role, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, username, password_hash, normalized_role, now],
        )?;
        Ok(UserPublic {
            id,
            username: username.to_string(),
            role: normalized_role.to_string(),
            created_at: now,
        })
    }

    pub fn find_user_for_login(&self, username: &str) -> Result<Option<(String, String, String, String)>> {
        let conn = self.conn.lock().unwrap();
        let res = conn
            .query_row(
                "SELECT id, username, password_hash, role FROM users WHERE username = ?1",
                params![username],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        Ok(res)
    }

    pub fn list_users(&self) -> Result<Vec<UserPublic>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, username, role, created_at FROM users ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(UserPublic {
                id: r.get(0)?,
                username: r.get(1)?,
                role: r.get(2)?,
                created_at: r.get(3)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn delete_user_by_id(&self, user_id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("DELETE FROM users WHERE id = ?1", params![user_id])?;
        Ok(affected > 0)
    }

    pub fn delete_user_by_username(&self, username: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("DELETE FROM users WHERE username = ?1", params![username])?;
        Ok(affected > 0)
    }

    pub fn count_admins(&self) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let c: i64 = conn.query_row(
            "SELECT COUNT(*) FROM users WHERE role = 'admin'",
            [],
            |r| r.get(0),
        )?;
        Ok(c)
    }

    pub fn create_auth_session(&self, token_hash: &str, user_id: &str, hours: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now();
        let exp = now + Duration::hours(hours);
        // Prune expired sessions opportunistically
        let _ = conn.execute(
            "DELETE FROM auth_sessions WHERE expires_at < ?1",
            params![now.to_rfc3339()],
        );
        conn.execute(
            "INSERT INTO auth_sessions (token_hash, user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
            params![token_hash, user_id, now.to_rfc3339(), exp.to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn validate_auth_session(&self, token_hash: &str) -> Result<Option<(String, String, String)>> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        let res = conn
            .query_row(
                "SELECT u.id, u.username, u.role
                 FROM auth_sessions s
                 JOIN users u ON u.id = s.user_id
                 WHERE s.token_hash = ?1 AND s.expires_at > ?2",
                params![token_hash, now],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        Ok(res)
    }

    pub fn delete_auth_session(&self, token_hash: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM auth_sessions WHERE token_hash = ?1", params![token_hash])?;
        Ok(())
    }

    // ---- Device Tokens ----

    pub fn create_device_token(&self, label: &str, token_hash: &str, created_by: &str) -> Result<DeviceTokenPublic> {
        let conn = self.conn.lock().unwrap();
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO device_tokens (id, label, token_hash, created_by, created_at, revoked)
             VALUES (?1, ?2, ?3, ?4, ?5, 0)",
            params![id, label, token_hash, created_by, now],
        )?;
        Ok(DeviceTokenPublic {
            id,
            label: label.to_string(),
            created_by: created_by.to_string(),
            created_at: now,
            last_used_at: None,
            revoked: false,
        })
    }

    pub fn list_device_tokens(&self) -> Result<Vec<DeviceTokenPublic>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, label, created_by, created_at, last_used_at, revoked
             FROM device_tokens ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let revoked_int: i64 = r.get(5)?;
            Ok(DeviceTokenPublic {
                id: r.get(0)?,
                label: r.get(1)?,
                created_by: r.get(2)?,
                created_at: r.get(3)?,
                last_used_at: r.get(4)?,
                revoked: revoked_int != 0,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn revoke_device_token(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute(
            "UPDATE device_tokens SET revoked = 1 WHERE id = ?1",
            params![id],
        )?;
        Ok(affected > 0)
    }

    pub fn validate_and_touch_device_token(&self, token_hash: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let row: Option<(String, String)> = conn
            .query_row(
                "SELECT id, label FROM device_tokens WHERE token_hash = ?1 AND revoked = 0",
                params![token_hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((id, label)) = row {
            let now = Utc::now().to_rfc3339();
            let _ = conn.execute(
                "UPDATE device_tokens SET last_used_at = ?1 WHERE id = ?2",
                params![now, id],
            );
            return Ok(Some(label));
        }
        Ok(None)
    }

    // ---- Settings ----

    pub fn get_settings(&self, env_public_base: Option<&str>) -> Result<AppSettings> {
        let conn = self.conn.lock().unwrap();
        let get = |key: &str, fallback: &str| -> String {
            conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
                .unwrap_or_else(|_| fallback.to_string())
        };
        let mut public_base = get("public_base_url", "");
        if public_base.is_empty() {
            if let Some(env_url) = env_public_base {
                public_base = env_url.to_string();
            }
        }
        Ok(AppSettings {
            public_base_url: public_base,
            default_event_name: get("default_event_name", "RustBooth Session"),
            default_countdown_sec: get("default_countdown_sec", "3").parse().unwrap_or(3).clamp(1, 15),
            retention_days: get("retention_days", "30").parse().unwrap_or(30),
            gif_enabled_default: get("gif_enabled_default", "true") == "true",
            auto_cleanup_enabled: get("auto_cleanup_enabled", "true") == "true",
        })
    }

    pub fn save_settings(&self, s: &AppSettings) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let pairs = [
            ("public_base_url", s.public_base_url.trim().trim_end_matches('/').to_string()),
            ("default_event_name", s.default_event_name.trim().to_string()),
            ("default_countdown_sec", s.default_countdown_sec.clamp(1, 15).to_string()),
            ("retention_days", s.retention_days.min(3650).to_string()),
            ("gif_enabled_default", if s.gif_enabled_default { "true" } else { "false" }.to_string()),
            ("auto_cleanup_enabled", if s.auto_cleanup_enabled { "true" } else { "false" }.to_string()),
        ];
        for (k, v) in pairs {
            conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![k, v],
            )?;
        }
        Ok(())
    }

    // ---- Templates ----

    pub fn list_templates(&self) -> Result<Vec<TemplateRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, description, category, version, is_default, spec_json, overlay_file, logo_file, created_at, updated_at
             FROM templates ORDER BY is_default DESC, updated_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let spec_json: String = r.get(6)?;
            let is_def: i64 = r.get(5)?;
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                is_def != 0,
                spec_json,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, Option<String>>(8)?,
                r.get::<_, String>(9)?,
                r.get::<_, String>(10)?,
            ))
        })?;

        let mut list = Vec::new();
        for item in rows.flatten() {
            if let Ok(spec) = serde_json::from_str::<TemplateSpec>(&item.6) {
                let overlay_url = item
                    .7
                    .as_ref()
                    .map(|f| format!("/api/templates/{}/file/{}", item.0, f));
                let logo_url = item
                    .8
                    .as_ref()
                    .map(|f| format!("/api/templates/{}/file/{}", item.0, f));
                list.push(TemplateRecord {
                    id: item.0,
                    name: item.1,
                    description: item.2,
                    category: item.3,
                    version: item.4,
                    is_default: item.5,
                    spec,
                    overlay_file: item.7,
                    logo_file: item.8,
                    overlay_url,
                    logo_url,
                    created_at: item.9,
                    updated_at: item.10,
                });
            }
        }
        Ok(list)
    }

    pub fn get_template(&self, id: &str) -> Result<Option<TemplateRecord>> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT id, name, description, category, version, is_default, spec_json, overlay_file, logo_file, created_at, updated_at
                 FROM templates WHERE id = ?1",
                params![id],
                |r| {
                    let is_def: i64 = r.get(5)?;
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                        is_def != 0,
                        r.get::<_, String>(6)?,
                        r.get::<_, Option<String>>(7)?,
                        r.get::<_, Option<String>>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, String>(10)?,
                    ))
                },
            )
            .optional()?;

        if let Some(item) = row {
            let spec: TemplateSpec = serde_json::from_str(&item.6)?;
            let overlay_url = item
                .7
                .as_ref()
                .map(|f| format!("/api/templates/{}/file/{}", item.0, f));
            let logo_url = item
                .8
                .as_ref()
                .map(|f| format!("/api/templates/{}/file/{}", item.0, f));
            return Ok(Some(TemplateRecord {
                id: item.0,
                name: item.1,
                description: item.2,
                category: item.3,
                version: item.4,
                is_default: item.5,
                spec,
                overlay_file: item.7,
                logo_file: item.8,
                overlay_url,
                logo_url,
                created_at: item.9,
                updated_at: item.10,
            }));
        }
        Ok(None)
    }

    pub fn create_template(
        &self,
        name: &str,
        description: &str,
        category: &str,
        spec: &TemplateSpec,
    ) -> Result<TemplateRecord> {
        let id = format!("tpl-{}", &Uuid::new_v4().to_string()[..8]);
        let now = Utc::now().to_rfc3339();
        let spec_json = serde_json::to_string(spec)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO templates (id, name, description, category, version, is_default, spec_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 1, 0, ?5, ?6, ?6)",
            params![id, name, description, category, spec_json, now],
        )?;
        Ok(TemplateRecord {
            id,
            name: name.to_string(),
            description: description.to_string(),
            category: category.to_string(),
            version: 1,
            is_default: false,
            spec: spec.clone(),
            overlay_file: None,
            logo_file: None,
            overlay_url: None,
            logo_url: None,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn update_template(
        &self,
        id: &str,
        name: &str,
        description: &str,
        category: &str,
        spec: &TemplateSpec,
    ) -> Result<Option<TemplateRecord>> {
        let now = Utc::now().to_rfc3339();
        let spec_json = serde_json::to_string(spec)?;
        let affected = {
            let conn = self.conn.lock().unwrap();
            conn.execute(
                "UPDATE templates
                 SET name = ?1, description = ?2, category = ?3, spec_json = ?4, version = version + 1, updated_at = ?5
                 WHERE id = ?6",
                params![name, description, category, spec_json, now, id],
            )?
        };
        if affected == 0 {
            return Ok(None);
        }
        self.get_template(id)
    }

    pub fn set_template_asset(&self, id: &str, kind: &str, filename: Option<&str>) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        let affected = if kind == "overlay" {
            conn.execute(
                "UPDATE templates SET overlay_file = ?1, version = version + 1, updated_at = ?2 WHERE id = ?3",
                params![filename, now, id],
            )?
        } else {
            conn.execute(
                "UPDATE templates SET logo_file = ?1, version = version + 1, updated_at = ?2 WHERE id = ?3",
                params![filename, now, id],
            )?
        };
        Ok(affected > 0)
    }

    pub fn delete_template(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("DELETE FROM templates WHERE id = ?1", params![id])?;
        Ok(affected > 0)
    }

    // ---- Sessions ----

    #[allow(clippy::too_many_arguments)]
    pub fn create_session(
        &self,
        id: &str,
        gallery_token: &str,
        event_name: &str,
        template_id: Option<&str>,
        template_name: &str,
        template_version: i64,
        template_snapshot_json: Option<&str>,
        filter_used: &str,
        retention_days: u32,
    ) -> Result<i64> {
        let now = Utc::now();
        let expires_at = if retention_days > 0 {
            Some((now + Duration::days(retention_days as i64)).to_rfc3339())
        } else {
            None
        };
        let conn = self.conn.lock().unwrap();
        let next_seq: i64 = conn.query_row(
            "SELECT COALESCE(MAX(seq_number), 0) + 1 FROM sessions",
            [],
            |r| r.get(0),
        )?;
        conn.execute(
            "INSERT INTO sessions (
                id, seq_number, gallery_token, event_name, template_id, template_name, template_version,
                template_snapshot_json, status, filter_used, created_at, expires_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9, ?10, ?11)",
            params![
                id,
                next_seq,
                gallery_token,
                event_name,
                template_id,
                template_name,
                template_version,
                template_snapshot_json,
                filter_used,
                now.to_rfc3339(),
                expires_at
            ],
        )?;
        Ok(next_seq)
    }

    pub fn record_session_file(
        &self,
        session_id: &str,
        filename: &str,
        kind: &str,
        mime_type: &str,
        size_bytes: i64,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO session_files (session_id, filename, kind, mime_type, size_bytes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(session_id, filename) DO UPDATE SET
               kind = excluded.kind,
               mime_type = excluded.mime_type,
               size_bytes = excluded.size_bytes,
               created_at = excluded.created_at",
            params![session_id, filename, kind, mime_type, size_bytes, now],
        )?;
        Ok(())
    }

    pub fn finalize_session_stats(&self, session_id: &str, mark_ready: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let total_bytes: i64 = conn.query_row(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM session_files WHERE session_id = ?1",
            params![session_id],
            |r| r.get(0),
        )?;
        let raw_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM session_files WHERE session_id = ?1 AND kind = 'raw'",
            params![session_id],
            |r| r.get(0),
        )?;
        let has_gif: i64 = conn.query_row(
            "SELECT COUNT(*) FROM session_files WHERE session_id = ?1 AND kind = 'gif'",
            params![session_id],
            |r| r.get(0),
        )?;
        let has_print: i64 = conn.query_row(
            "SELECT COUNT(*) FROM session_files WHERE session_id = ?1 AND kind = 'print'",
            params![session_id],
            |r| r.get(0),
        )?;
        let now = Utc::now().to_rfc3339();
        if mark_ready {
            conn.execute(
                "UPDATE sessions
                 SET status = 'ready', photo_count = ?1, total_bytes = ?2, has_gif = ?3, has_print = ?4, completed_at = ?5
                 WHERE id = ?6",
                params![raw_count, total_bytes, (has_gif > 0) as i64, (has_print > 0) as i64, now, session_id],
            )?;
        } else {
            conn.execute(
                "UPDATE sessions
                 SET photo_count = ?1, total_bytes = ?2, has_gif = ?3, has_print = ?4
                 WHERE id = ?5",
                params![raw_count, total_bytes, (has_gif > 0) as i64, (has_print > 0) as i64, session_id],
            )?;
        }
        Ok(())
    }

    pub fn list_session_files(&self, session_id: &str) -> Result<Vec<SessionFileRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT filename, kind, mime_type, size_bytes, created_at
             FROM session_files WHERE session_id = ?1
             ORDER BY CASE kind WHEN 'final' THEN 0 WHEN 'gif' THEN 1 WHEN 'raw' THEN 2 WHEN 'print' THEN 3 ELSE 4 END, filename ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |r| {
            Ok(SessionFileRecord {
                filename: r.get(0)?,
                kind: r.get(1)?,
                mime_type: r.get(2)?,
                size_bytes: r.get(3)?,
                created_at: r.get(4)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn get_session_by_id(&self, id: &str, public_base: &str) -> Result<Option<SessionRecord>> {
        let row = {
            let conn = self.conn.lock().unwrap();
            conn.query_row(
                "SELECT id, seq_number, gallery_token, event_name, template_id, template_name, template_version,
                        template_snapshot_json, status, filter_used, photo_count, total_bytes,
                        has_gif, has_print, created_at, completed_at, expires_at
                 FROM sessions WHERE id = ?1",
                params![id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, i64>(6)?,
                        r.get::<_, Option<String>>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, i64>(10)?,
                        r.get::<_, i64>(11)?,
                        r.get::<_, i64>(12)? != 0,
                        r.get::<_, i64>(13)? != 0,
                        r.get::<_, String>(14)?,
                        r.get::<_, Option<String>>(15)?,
                        r.get::<_, Option<String>>(16)?,
                    ))
                },
            )
            .optional()?
        };

        if let Some(item) = row {
            let files = self.list_session_files(&item.0)?;
            let snapshot = item.7.and_then(|s| serde_json::from_str::<TemplateSpec>(&s).ok());
            let gallery_url = format!("{}/p/{}", public_base.trim_end_matches('/'), item.2);
            return Ok(Some(SessionRecord {
                id: item.0,
                seq_number: item.1,
                gallery_token: item.2,
                gallery_url,
                event_name: item.3,
                template_id: item.4,
                template_name: item.5,
                template_version: item.6,
                template_snapshot: snapshot,
                status: item.8,
                filter_used: item.9,
                photo_count: item.10,
                total_bytes: item.11,
                has_gif: item.12,
                has_print: item.13,
                created_at: item.14,
                completed_at: item.15,
                expires_at: item.16,
                files,
            }));
        }
        Ok(None)
    }

    pub fn get_session_by_gallery_token(&self, token: &str, public_base: &str) -> Result<Option<SessionRecord>> {
        let id: Option<String> = {
            let conn = self.conn.lock().unwrap();
            conn.query_row(
                "SELECT id FROM sessions WHERE gallery_token = ?1",
                params![token],
                |r| r.get(0),
            )
            .optional()?
        };
        if let Some(sid) = id {
            self.get_session_by_id(&sid, public_base)
        } else {
            Ok(None)
        }
    }

    pub fn list_sessions(&self, public_base: &str, limit: i64, status_filter: Option<&str>) -> Result<Vec<SessionRecord>> {
        let ids: Vec<String> = {
            let conn = self.conn.lock().unwrap();
            let mut out = Vec::new();
            if let Some(st) = status_filter.filter(|s| !s.is_empty() && *s != "all") {
                let mut stmt = conn.prepare(
                    "SELECT id FROM sessions WHERE status = ?1 ORDER BY created_at DESC LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![st, limit], |r| r.get::<_, String>(0))?;
                for r in rows.flatten() {
                    out.push(r);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id FROM sessions ORDER BY created_at DESC LIMIT ?1",
                )?;
                let rows = stmt.query_map(params![limit], |r| r.get::<_, String>(0))?;
                for r in rows.flatten() {
                    out.push(r);
                }
            }
            out
        };

        let mut records = Vec::with_capacity(ids.len());
        for sid in ids {
            if let Ok(Some(rec)) = self.get_session_by_id(&sid, public_base) {
                records.push(rec);
            }
        }
        Ok(records)
    }

    pub fn delete_session(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        Ok(affected > 0)
    }

    pub fn find_expired_session_ids(&self) -> Result<Vec<String>> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id FROM sessions WHERE expires_at IS NOT NULL AND expires_at < ?1",
        )?;
        let rows = stmt.query_map(params![now], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn find_sessions_older_than_days(&self, days: i64) -> Result<Vec<String>> {
        let cutoff = (Utc::now() - Duration::days(days)).to_rfc3339();
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id FROM sessions WHERE created_at < ?1",
        )?;
        let rows = stmt.query_map(params![cutoff], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn count_summary(&self) -> Result<(i64, i64, i64, i64, i64)> {
        let conn = self.conn.lock().unwrap();
        let total: i64 = conn.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))?;
        let ready: i64 = conn.query_row("SELECT COUNT(*) FROM sessions WHERE status = 'ready'", [], |r| r.get(0))?;
        let pending: i64 = conn.query_row("SELECT COUNT(*) FROM sessions WHERE status = 'pending'", [], |r| r.get(0))?;
        let tpls: i64 = conn.query_row("SELECT COUNT(*) FROM templates", [], |r| r.get(0))?;
        let bytes: i64 = conn.query_row("SELECT COALESCE(SUM(total_bytes), 0) FROM sessions", [], |r| r.get(0))?;
        Ok((total, ready, pending, tpls, bytes))
    }

    pub fn count_session_files(&self) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let files: i64 = conn.query_row("SELECT COUNT(*) FROM session_files", [], |r| r.get(0))?;
        Ok(files)
    }
}

fn default_templates() -> Vec<(&'static str, &'static str, &'static str, &'static str, TemplateSpec)> {
    vec![
        (
            "tpl-strip-classic",
            "Strip Klasik 3-Foto",
            "Photostrip vertikal 2x6 inci bergaya editorial hangat dengan 3 slot foto.",
            "strip",
            TemplateSpec {
                canvas: CanvasSpec {
                    width: 600,
                    height: 1800,
                    background: "#FAF9F5".to_string(),
                    background_end: None,
                    border_color: Some("#DEDAD0".to_string()),
                    border_width: Some(6.0),
                    corner_radius: Some(0.0),
                    overlay_layer: "over".to_string(),
                    overlay_fit: "fill".to_string(),
                    overlay_opacity: 1.0,
                },
                slots: vec![
                    PhotoSlot { id: "s1".into(), x: 40.0, y: 120.0, width: 520.0, height: 420.0, rotation: 0.0, radius: 14.0, fit: "cover".into(), label: Some("Foto 1".into()), frame_color: None, frame_width: None },
                    PhotoSlot { id: "s2".into(), x: 40.0, y: 568.0, width: 520.0, height: 420.0, rotation: 0.0, radius: 14.0, fit: "cover".into(), label: Some("Foto 2".into()), frame_color: None, frame_width: None },
                    PhotoSlot { id: "s3".into(), x: 40.0, y: 1016.0, width: 520.0, height: 420.0, rotation: 0.0, radius: 14.0, fit: "cover".into(), label: Some("Foto 3".into()), frame_color: None, frame_width: None },
                ],
                texts: vec![
                    TextElement { id: "t1".into(), text: "{event}".into(), x: 300.0, y: 74.0, size: 30.0, color: "#1A1918".into(), font: "Georgia, serif".into(), align: "center".into(), weight: "700".into(), letter_spacing: 1.5 },
                    TextElement { id: "t2".into(), text: "{date}".into(), x: 300.0, y: 1506.0, size: 22.0, color: "#D97757".into(), font: "ui-monospace, monospace".into(), align: "center".into(), weight: "600".into(), letter_spacing: 1.0 },
                    TextElement { id: "t3".into(), text: "RUSTBOOTH STUDIO".into(), x: 300.0, y: 1548.0, size: 16.0, color: "#5F5C55".into(), font: "system-ui, sans-serif".into(), align: "center".into(), weight: "500".into(), letter_spacing: 3.0 },
                ],
                logo: None::<AssetPlacement>,
                export: ExportSpec { format: "png".into(), quality: 0.92, gif_enabled: true, gif_delay_ms: 550, gif_width: 480 },
                print: PrintLayoutSpec {
                    paper_name: "2x6".into(),
                    paper_width_mm: 50.8,
                    paper_height_mm: 152.4,
                    copies: 1,
                    show_qr: true,
                    qr_size_mm: 15.0,
                    qr_x_mm: 17.9,
                    qr_y_mm: 132.5,
                    qr_position_mode: "bottom-center".into(),
                    background: "#FFFFFF".into(),
                    footer_text: "Scan untuk unduh foto".into(),
                    footer_color: "#3F3D39".into(),
                    footer_y_mm: Some(150.0),
                    show_cut_guide: true,
                    show_session_code: false,
                    margin_mm: 0.0,
                    gap_mm: 0.0,
                },
            },
        ),
        (
            "tpl-dual-4r",
            "Dual Strip 4R (Potong 2)",
            "Dua strip 3-foto identik berdampingan di atas kertas 4R (10x15 cm), siap potong.",
            "dual",
            TemplateSpec {
                canvas: CanvasSpec {
                    width: 600,
                    height: 1800,
                    background: "#1A1918".to_string(),
                    background_end: Some("#262420".to_string()),
                    border_color: Some("#D97757".to_string()),
                    border_width: Some(4.0),
                    corner_radius: Some(0.0),
                    overlay_layer: "over".to_string(),
                    overlay_fit: "fill".to_string(),
                    overlay_opacity: 1.0,
                },
                slots: vec![
                    PhotoSlot { id: "s1".into(), x: 42.0, y: 120.0, width: 516.0, height: 420.0, rotation: 0.0, radius: 10.0, fit: "cover".into(), label: Some("Foto 1".into()), frame_color: Some("#33322E".into()), frame_width: Some(3.0) },
                    PhotoSlot { id: "s2".into(), x: 42.0, y: 568.0, width: 516.0, height: 420.0, rotation: 0.0, radius: 10.0, fit: "cover".into(), label: Some("Foto 2".into()), frame_color: Some("#33322E".into()), frame_width: Some(3.0) },
                    PhotoSlot { id: "s3".into(), x: 42.0, y: 1016.0, width: 516.0, height: 420.0, rotation: 0.0, radius: 10.0, fit: "cover".into(), label: Some("Foto 3".into()), frame_color: Some("#33322E".into()), frame_width: Some(3.0) },
                ],
                texts: vec![
                    TextElement { id: "t1".into(), text: "{event}".into(), x: 300.0, y: 74.0, size: 28.0, color: "#FAF9F5".into(), font: "system-ui, sans-serif".into(), align: "center".into(), weight: "700".into(), letter_spacing: 2.0 },
                    TextElement { id: "t2".into(), text: "{date}".into(), x: 300.0, y: 1500.0, size: 20.0, color: "#D97757".into(), font: "ui-monospace, monospace".into(), align: "center".into(), weight: "600".into(), letter_spacing: 1.5 },
                ],
                logo: None::<AssetPlacement>,
                export: ExportSpec { format: "png".into(), quality: 0.92, gif_enabled: true, gif_delay_ms: 500, gif_width: 480 },
                print: PrintLayoutSpec {
                    paper_name: "2x6_dual".into(),
                    paper_width_mm: 101.6,
                    paper_height_mm: 152.4,
                    copies: 2,
                    show_qr: true,
                    qr_size_mm: 14.0,
                    qr_x_mm: 18.4,
                    qr_y_mm: 133.5,
                    qr_position_mode: "bottom-center".into(),
                    background: "#FFFFFF".into(),
                    footer_text: "Scan QR".into(),
                    footer_color: "#3F3D39".into(),
                    footer_y_mm: Some(150.0),
                    show_cut_guide: true,
                    show_session_code: false,
                    margin_mm: 0.0,
                    gap_mm: 0.0,
                },
            },
        ),
        (
            "tpl-grid-4r",
            "Grid 4R (4 Foto)",
            "Layout 2x2 modern di kertas 4R dengan ruang QR Code & caption di bagian bawah.",
            "grid",
            TemplateSpec {
                canvas: CanvasSpec {
                    width: 1200,
                    height: 1800,
                    background: "#FAF9F5".to_string(),
                    background_end: None,
                    border_color: Some("#DEDAD0".to_string()),
                    border_width: Some(8.0),
                    corner_radius: Some(0.0),
                    overlay_layer: "over".to_string(),
                    overlay_fit: "fill".to_string(),
                    overlay_opacity: 1.0,
                },
                slots: vec![
                    PhotoSlot { id: "s1".into(), x: 60.0, y: 165.0, width: 520.0, height: 610.0, rotation: 0.0, radius: 18.0, fit: "cover".into(), label: Some("Foto 1".into()), frame_color: None, frame_width: None },
                    PhotoSlot { id: "s2".into(), x: 620.0, y: 165.0, width: 520.0, height: 610.0, rotation: 0.0, radius: 18.0, fit: "cover".into(), label: Some("Foto 2".into()), frame_color: None, frame_width: None },
                    PhotoSlot { id: "s3".into(), x: 60.0, y: 815.0, width: 520.0, height: 610.0, rotation: 0.0, radius: 18.0, fit: "cover".into(), label: Some("Foto 3".into()), frame_color: None, frame_width: None },
                    PhotoSlot { id: "s4".into(), x: 620.0, y: 815.0, width: 520.0, height: 610.0, rotation: 0.0, radius: 18.0, fit: "cover".into(), label: Some("Foto 4".into()), frame_color: None, frame_width: None },
                ],
                texts: vec![
                    TextElement { id: "t1".into(), text: "{event}".into(), x: 600.0, y: 98.0, size: 52.0, color: "#1A1918".into(), font: "Georgia, serif".into(), align: "center".into(), weight: "700".into(), letter_spacing: 1.0 },
                    TextElement { id: "t2".into(), text: "{date}".into(), x: 80.0, y: 1560.0, size: 30.0, color: "#D97757".into(), font: "ui-monospace, monospace".into(), align: "left".into(), weight: "600".into(), letter_spacing: 1.0 },
                    TextElement { id: "t3".into(), text: "Captured with RustBooth".into(), x: 80.0, y: 1612.0, size: 24.0, color: "#5F5C55".into(), font: "system-ui, sans-serif".into(), align: "left".into(), weight: "500".into(), letter_spacing: 0.5 },
                ],
                logo: None::<AssetPlacement>,
                export: ExportSpec { format: "png".into(), quality: 0.92, gif_enabled: true, gif_delay_ms: 550, gif_width: 540 },
                print: PrintLayoutSpec {
                    paper_name: "4R".into(),
                    paper_width_mm: 101.6,
                    paper_height_mm: 152.4,
                    copies: 1,
                    show_qr: true,
                    qr_size_mm: 21.0,
                    qr_x_mm: 74.0,
                    qr_y_mm: 125.0,
                    qr_position_mode: "bottom-right".into(),
                    background: "#FFFFFF".into(),
                    footer_text: "Scan untuk galeri & GIF".into(),
                    footer_color: "#3F3D39".into(),
                    footer_y_mm: Some(149.2),
                    show_cut_guide: false,
                    show_session_code: true,
                    margin_mm: 0.0,
                    gap_mm: 0.0,
                },
            },
        ),
        (
            "tpl-polaroid-trio",
            "Polaroid Trio (4R)",
            "Tiga kartu polaroid sedikit miring di atas kanvas krem hangat.",
            "creative",
            TemplateSpec {
                canvas: CanvasSpec {
                    width: 1200,
                    height: 1800,
                    background: "#F2EDE4".to_string(),
                    background_end: Some("#E8DFD1".to_string()),
                    border_color: None,
                    border_width: Some(0.0),
                    corner_radius: Some(0.0),
                    overlay_layer: "over".to_string(),
                    overlay_fit: "fill".to_string(),
                    overlay_opacity: 1.0,
                },
                slots: vec![
                    PhotoSlot { id: "s1".into(), x: 110.0, y: 120.0, width: 540.0, height: 500.0, rotation: -3.5, radius: 6.0, fit: "cover".into(), label: Some("Pose 1".into()), frame_color: Some("#FFFFFF".into()), frame_width: Some(26.0) },
                    PhotoSlot { id: "s2".into(), x: 540.0, y: 490.0, width: 540.0, height: 500.0, rotation: 3.0, radius: 6.0, fit: "cover".into(), label: Some("Pose 2".into()), frame_color: Some("#FFFFFF".into()), frame_width: Some(26.0) },
                    PhotoSlot { id: "s3".into(), x: 130.0, y: 890.0, width: 540.0, height: 500.0, rotation: -2.0, radius: 6.0, fit: "cover".into(), label: Some("Pose 3".into()), frame_color: Some("#FFFFFF".into()), frame_width: Some(26.0) },
                ],
                texts: vec![
                    TextElement { id: "t1".into(), text: "{event}".into(), x: 1090.0, y: 1580.0, size: 42.0, color: "#1A1918".into(), font: "Georgia, serif".into(), align: "right".into(), weight: "700".into(), letter_spacing: 0.5 },
                    TextElement { id: "t2".into(), text: "{date}".into(), x: 1090.0, y: 1638.0, size: 26.0, color: "#C8603C".into(), font: "ui-monospace, monospace".into(), align: "right".into(), weight: "600".into(), letter_spacing: 1.0 },
                ],
                logo: None::<AssetPlacement>,
                export: ExportSpec { format: "png".into(), quality: 0.92, gif_enabled: true, gif_delay_ms: 600, gif_width: 540 },
                print: PrintLayoutSpec {
                    paper_name: "4R".into(),
                    paper_width_mm: 101.6,
                    paper_height_mm: 152.4,
                    copies: 1,
                    show_qr: true,
                    qr_size_mm: 20.0,
                    qr_x_mm: 8.0,
                    qr_y_mm: 126.0,
                    qr_position_mode: "custom".into(),
                    background: "#FFFFFF".into(),
                    footer_text: "Scan untuk simpan".into(),
                    footer_color: "#5F5C55".into(),
                    footer_y_mm: Some(149.2),
                    show_cut_guide: false,
                    show_session_code: true,
                    margin_mm: 0.0,
                    gap_mm: 0.0,
                },
            },
        ),
    ]
}
