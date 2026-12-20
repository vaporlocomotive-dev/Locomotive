use std::collections::HashSet;
use std::env;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use tracing::warn;
use url::Url;
use uuid::Uuid;

pub const MIN_SESSION_SECRET_LEN: usize = 32;

const WEAK_SECRET_PATTERNS: &[&str] = &[
    "change-me",
    "changeme",
    "replace-me",
    "replaceme",
    "placeholder",
    "your-secret",
    "default-secret",
    "example-secret",
    "session-secret",
    "secret-key",
    "super-secret",
    "00000000",
    "12345678",
];

#[derive(Clone)]
pub struct AppConfig {
    pub bind_addr: IpAddr,
    pub port: u16,
    pub public_url: String,
    pub steam_api_key: Option<String>,
    pub session_secret: String,
    pub database_path: String,
    pub frontend_dist_dir: PathBuf,
}

impl fmt::Debug for AppConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppConfig")
            .field("bind_addr", &self.bind_addr)
            .field("port", &self.port)
            .field("public_url", &self.public_url)
            .field(
                "steam_api_key",
                &self.steam_api_key.as_ref().map(|_| "[REDACTED]"),
            )
            .field("session_secret", &"[REDACTED]")
            .field("database_path", &self.database_path)
            .field("frontend_dist_dir", &self.frontend_dist_dir)
            .finish()
    }
}

pub fn is_weak_session_secret(secret: &str) -> bool {
    let trimmed = secret.trim();
    if trimmed.len() < MIN_SESSION_SECRET_LEN {
        return true;
    }

    let lower = trimmed.to_ascii_lowercase();
    if WEAK_SECRET_PATTERNS.iter().any(|p| lower.contains(p)) {
        return true;
    }

    let unique_bytes: HashSet<u8> = trimmed.bytes().collect();
    unique_bytes.len() < 8
}

pub fn generate_ephemeral_session_secret() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub fn resolve_session_secret(raw: Option<&str>) -> String {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(secret) if !is_weak_session_secret(secret) => secret.to_string(),
        Some(_) => {
            warn!(
                "SESSION_SECRET is weak or uses a placeholder value (requires >= {} random chars); generating an ephemeral secret for this runtime",
                MIN_SESSION_SECRET_LEN
            );
            generate_ephemeral_session_secret()
        }
        None => {
            warn!("SESSION_SECRET is not set; generating an ephemeral secret for this runtime");
            generate_ephemeral_session_secret()
        }
    }
}

pub fn parse_bind_addr(raw: Option<&str>) -> IpAddr {
    let default_addr = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let Some(value) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return default_addr;
    };
    match value.parse::<IpAddr>() {
        Ok(ip) => ip,
        Err(_) => {
            warn!(
                bind_addr = %value,
                "Invalid BIND_ADDR/HOST value; falling back to 127.0.0.1"
            );
            default_addr
        }
    }
}

pub fn normalize_public_url(raw: Option<&str>) -> String {
    const DEFAULT_PUBLIC_URL: &str = "http://localhost:5173";
    let Some(candidate) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return DEFAULT_PUBLIC_URL.to_string();
    };

    let Ok(parsed) = Url::parse(candidate) else {
        warn!("Invalid PUBLIC_URL; falling back to {DEFAULT_PUBLIC_URL}");
        return DEFAULT_PUBLIC_URL.to_string();
    };

    let valid_scheme = parsed.scheme() == "http" || parsed.scheme() == "https";
    if !valid_scheme
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        warn!("Unsafe PUBLIC_URL configuration; falling back to {DEFAULT_PUBLIC_URL}");
        return DEFAULT_PUBLIC_URL.to_string();
    }

    parsed.as_str().trim_end_matches('/').to_string()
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

        let bind_env = env::var("BIND_ADDR")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| env::var("HOST").ok());
        let bind_addr = parse_bind_addr(bind_env.as_deref());

        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.trim().parse::<u16>().ok())
            .unwrap_or(3001);

        let public_url_env = env::var("PUBLIC_URL").ok();
        let public_url = normalize_public_url(public_url_env.as_deref());

        let steam_api_key = env::var("STEAM_API_KEY")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        let session_secret_env = env::var("SESSION_SECRET").ok();
        let session_secret = resolve_session_secret(session_secret_env.as_deref());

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
            bind_addr,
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

    pub fn public_origin(&self) -> Option<String> {
        let parsed = Url::parse(&self.public_url).ok()?;
        let scheme = parsed.scheme();
        let host = parsed.host_str()?;
        match parsed.port() {
            Some(port) => Some(format!("{scheme}://{host}:{port}")),
            None => Some(format!("{scheme}://{host}")),
        }
    }

    pub fn is_local_dev(&self) -> bool {
        Url::parse(&self.public_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .is_some_and(|host| host == "localhost" || host == "127.0.0.1" || host == "[::1]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_secrets() {
        let cfg = AppConfig {
            bind_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 3001,
            public_url: "http://localhost:5173".to_string(),
            steam_api_key: Some("0123456789ABCDEF0123456789ABCDEF".to_string()),
            session_secret: "f9b2c4e18a6d3f7091b4c2e5a8d7f0139c6e2b4a1f8d7c5e".to_string(),
            database_path: ":memory:".to_string(),
            frontend_dist_dir: PathBuf::from("../frontend/dist"),
        };

        let formatted = format!("{cfg:?}");
        assert!(!formatted.contains("0123456789ABCDEF0123456789ABCDEF"));
        assert!(!formatted.contains(&cfg.session_secret));
        assert!(formatted.contains("[REDACTED]"));
    }

    #[test]
    fn rejects_placeholder_and_weak_session_secrets() {
        assert!(is_weak_session_secret(""));
        assert!(is_weak_session_secret("short-secret"));
        assert!(is_weak_session_secret("change-me-to-a-long-random-secret"));
        assert!(is_weak_session_secret(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        ));

        let resolved_placeholder =
            resolve_session_secret(Some("change-me-to-a-long-random-secret"));
        assert_ne!(resolved_placeholder, "change-me-to-a-long-random-secret");
        assert!(!is_weak_session_secret(&resolved_placeholder));

        let strong = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        assert!(!is_weak_session_secret(strong));
        assert_eq!(resolve_session_secret(Some(strong)), strong);
    }

    #[test]
    fn bind_addr_defaults_to_loopback_and_supports_explicit_opt_in() {
        assert_eq!(parse_bind_addr(None), IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_eq!(
            parse_bind_addr(Some("invalid-ip")),
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        assert_eq!(
            parse_bind_addr(Some("0.0.0.0")),
            IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        );
    }

    #[test]
    fn public_url_validation_rejects_unsafe_values() {
        assert_eq!(
            normalize_public_url(Some("https://example.com/")),
            "https://example.com"
        );
        assert_eq!(
            normalize_public_url(Some("javascript:alert(1)")),
            "http://localhost:5173"
        );
        assert_eq!(
            normalize_public_url(Some("https://user:pass@example.com")),
            "http://localhost:5173"
        );
    }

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
