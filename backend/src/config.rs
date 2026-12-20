use std::env;
use std::path::PathBuf;
use tracing::warn;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub port: u16,
    pub public_url: String,
    pub steam_api_key: Option<String>,
    pub session_secret: String,
    pub database_path: String,
    pub frontend_dist_dir: PathBuf,
}

pub fn candidate_env_files(env_file: Option<&str>, app_env: Option<&str>) -> Vec<String> {
    if let Some(explicit) = env_file.map(str::trim).filter(|v| !v.is_empty()) {
        return vec![explicit.to_string()];
    }
    if let Some(env_name) = app_env.map(str::trim).filter(|v| !v.is_empty()) {
        return vec![
            format!(".env.{env_name}"),
            format!("../.env.{env_name}"),
            ".env".to_string(),
            "../.env".to_string(),
        ];
    }
    vec![".env".to_string(), "../.env".to_string()]
}

impl AppConfig {
    /// Load configuration from environment variables and optional `.env` files.
    ///
    /// Precedence (highest first): process env vars -> `ENV_FILE` (strict single file)
    /// -> `.env.{APP_ENV}` / `../.env.{APP_ENV}` -> `.env` / `../.env`.
    pub fn from_env() -> Self {
        let env_file = env::var("ENV_FILE").ok();
        let app_env = env::var("APP_ENV").ok();
        for path in candidate_env_files(env_file.as_deref(), app_env.as_deref()) {
            let _ = dotenvy::from_filename(&path);
        }

        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.trim().parse::<u16>().ok())
            .unwrap_or(3001);

        let public_url = env::var("PUBLIC_URL")
            .ok()
            .map(|v| v.trim().trim_end_matches('/').to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "http://localhost:5173".to_string());

        let steam_api_key = env::var("STEAM_API_KEY")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        let session_secret = env::var("SESSION_SECRET")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| {
                warn!("SESSION_SECRET is not set; generating an ephemeral secret for this runtime");
                format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
            });

        let database_path = env::var("DATABASE_PATH")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "data/cache.db".to_string());

        let frontend_dist_dir = env::var("FRONTEND_DIST_DIR")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("../frontend/dist"));

        Self {
            port,
            public_url,
            steam_api_key,
            session_secret,
            database_path,
            frontend_dist_dir,
        }
    }

    pub fn is_https(&self) -> bool {
        self.public_url.starts_with("https://")
    }
}

#[cfg(test)]
mod tests {
    use super::candidate_env_files;

    #[test]
    fn candidate_env_files_defaults_to_dotenv_pair() {
        assert_eq!(candidate_env_files(None, None), vec![".env", "../.env"]);
        assert_eq!(
            candidate_env_files(Some("  "), Some("")),
            vec![".env", "../.env"]
        );
    }

    #[test]
    fn candidate_env_files_prefers_app_env_specific_files() {
        assert_eq!(
            candidate_env_files(None, Some("development")),
            vec![".env.development", "../.env.development", ".env", "../.env"]
        );
        assert_eq!(
            candidate_env_files(None, Some(" production ")),
            vec![".env.production", "../.env.production", ".env", "../.env"]
        );
    }

    #[test]
    fn candidate_env_files_uses_only_explicit_env_file() {
        assert_eq!(
            candidate_env_files(Some(" /etc/locomotive.env "), Some("production")),
            vec!["/etc/locomotive.env"]
        );
    }
}
