use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub host: String,
    pub operator_port: u16,
    pub gallery_port: u16,
    pub data_dir: PathBuf,
    pub web_dir: PathBuf,
    pub max_upload_bytes: usize,
    pub cookie_secure: bool,
    pub public_base_url_env: Option<String>,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let operator_port = std::env::var("OPERATOR_PORT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(8080);
        let gallery_port = std::env::var("GALLERY_PORT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(8081);

        let data_dir = std::env::var("RUSTBOOTH_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("./data"));

        let web_dir = std::env::var("RUSTBOOTH_WEB_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("./web"));

        let max_upload_mb: usize = std::env::var("RUSTBOOTH_MAX_UPLOAD_MB")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &usize| *v >= 5 && *v <= 500)
            .unwrap_or(50);

        let cookie_secure = std::env::var("RUSTBOOTH_COOKIE_SECURE")
            .map(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);

        let public_base_url_env = std::env::var("RUSTBOOTH_PUBLIC_BASE_URL")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());

        Self {
            host,
            operator_port,
            gallery_port,
            data_dir,
            web_dir,
            max_upload_bytes: max_upload_mb * 1024 * 1024,
            cookie_secure,
            public_base_url_env,
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("rustbooth.db")
    }

    pub fn sessions_dir(&self) -> PathBuf {
        self.data_dir.join("sessions")
    }

    pub fn templates_dir(&self) -> PathBuf {
        self.data_dir.join("templates")
    }

    pub fn operator_web_dir(&self) -> PathBuf {
        self.web_dir.join("operator")
    }

    pub fn gallery_web_dir(&self) -> PathBuf {
        self.web_dir.join("gallery")
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::create_dir_all(self.sessions_dir())?;
        std::fs::create_dir_all(self.templates_dir())?;
        Ok(())
    }
}
