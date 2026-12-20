use std::env;
use std::io::ErrorKind;
use std::path::PathBuf;
use url::{Host, Url};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub app_env: Option<String>,
    pub port: u16,
    pub public_url: String,
    pub steam_api_key: Option<String>,
    pub session_secret: String,
    pub database_path: String,
    pub frontend_dist_dir: PathBuf,
}

pub fn validate_app_env(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("APP_ENV must not be empty".to_string());
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(format!(
            "Invalid APP_ENV '{trimmed}': only ASCII letters, digits, '_' and '-' are allowed"
        ));
    }
    Ok(trimmed.to_string())
}

fn normalize_app_env(app_env: Option<&str>) -> Result<Option<String>, String> {
    let Some(trimmed) = app_env.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    validate_app_env(trimmed).map(Some)
}

pub fn validate_and_normalize_public_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("PUBLIC_URL must not be empty".to_string());
    }
    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid PUBLIC_URL '{trimmed}': {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "Invalid PUBLIC_URL '{trimmed}': scheme must be http or https"
        ));
    }
    if parsed.host_str().is_none() || parsed.origin().ascii_serialization() == "null" {
        return Err(format!(
            "Invalid PUBLIC_URL '{trimmed}': host must be present"
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(format!(
            "Invalid PUBLIC_URL '{trimmed}': userinfo is not allowed"
        ));
    }
    if parsed.query().is_some() {
        return Err(format!(
            "Invalid PUBLIC_URL '{trimmed}': query string is not allowed"
        ));
    }
    if parsed.fragment().is_some() {
        return Err(format!(
            "Invalid PUBLIC_URL '{trimmed}': fragment is not allowed"
        ));
    }
    Ok(parsed.as_str().trim_end_matches('/').to_string())
}

pub fn candidate_env_files(
    env_file: Option<&str>,
    app_env: Option<&str>,
) -> Result<Vec<String>, String> {
    let normalized_app_env = normalize_app_env(app_env)?;
    if let Some(explicit) = env_file.map(str::trim).filter(|v| !v.is_empty()) {
        return Ok(vec![explicit.to_string()]);
    }
    if let Some(env_name) = normalized_app_env {
        if env_name.eq_ignore_ascii_case("production") {
            return Ok(vec![
                format!(".env.{env_name}"),
                format!("../.env.{env_name}"),
            ]);
        }
        return Ok(vec![
            format!(".env.{env_name}"),
            format!("../.env.{env_name}"),
            ".env".to_string(),
            "../.env".to_string(),
        ]);
    }
    Ok(vec![".env".to_string(), "../.env".to_string()])
}

fn load_env_files(env_file: Option<&str>, app_env: Option<&str>) -> Result<(), String> {
    let normalized_app_env = normalize_app_env(app_env)?;
    if let Some(explicit) = env_file.map(str::trim).filter(|v| !v.is_empty()) {
        dotenvy::from_path(explicit)
            .map_err(|e| format!("Failed to load ENV_FILE '{explicit}': {e}"))?;
        return Ok(());
    }
    for path in candidate_env_files(None, normalized_app_env.as_deref())? {
        match dotenvy::from_path(&path) {
            Ok(()) => {}
            Err(dotenvy::Error::Io(io_err)) if io_err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(format!("Failed to load env file '{path}': {err}")),
        }
    }
    Ok(())
}

impl AppConfig {
    /// Load configuration from environment variables and optional `.env` files.
    ///
    /// Precedence (highest first): process env vars -> `ENV_FILE` (strict single file)
    /// -> `.env.{APP_ENV}` / `../.env.{APP_ENV}` -> `.env` / `../.env` (non-production only).
    ///
    /// Returns `(AppConfig, warnings)` so callers can log warnings after tracing is initialized.
    pub fn from_env() -> Result<(Self, Vec<String>), String> {
        let env_file = env::var("ENV_FILE").ok();
        let app_env = env::var("APP_ENV").ok();
        load_env_files(env_file.as_deref(), app_env.as_deref())?;

        Self::from_lookup(|key| env::var(key).ok())
    }

    fn from_lookup<F>(lookup: F) -> Result<(Self, Vec<String>), String>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut warnings = Vec::new();
        let app_env = normalize_app_env(lookup("APP_ENV").as_deref())?;
        let is_production = app_env
            .as_deref()
            .is_some_and(|env_name| env_name.eq_ignore_ascii_case("production"));

        let port = match lookup("PORT").map(|v| v.trim().to_string()) {
            Some(v) if !v.is_empty() => match v.parse::<u16>() {
                Ok(parsed) => parsed,
                Err(_) => {
                    warnings.push(format!("Invalid PORT '{v}'; falling back to default 3001"));
                    3001
                }
            },
            _ => 3001,
        };

        let public_url = match lookup("PUBLIC_URL").map(|v| v.trim().to_string()) {
            Some(v) if !v.is_empty() => validate_and_normalize_public_url(&v)?,
            _ => "http://localhost:5173".to_string(),
        };

        let steam_api_key = lookup("STEAM_API_KEY")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        let session_secret = match lookup("SESSION_SECRET")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
        {
            Some(secret) => secret,
            None if is_production => {
                return Err("SESSION_SECRET must be set when APP_ENV=production".to_string());
            }
            None => {
                warnings.push(
                    "SESSION_SECRET is not set; generating an ephemeral secret for this runtime"
                        .to_string(),
                );
                format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
            }
        };

        let database_path = lookup("DATABASE_PATH")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "data/cache.db".to_string());

        let frontend_dist_dir = lookup("FRONTEND_DIST_DIR")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("../frontend/dist"));

        Ok((
            Self {
                app_env,
                port,
                public_url,
                steam_api_key,
                session_secret,
                database_path,
                frontend_dist_dir,
            },
            warnings,
        ))
    }

    pub fn is_https(&self) -> bool {
        self.public_url.starts_with("https://")
    }

    pub fn is_production(&self) -> bool {
        self.app_env
            .as_deref()
            .is_some_and(|env_name| env_name.eq_ignore_ascii_case("production"))
    }

    pub fn is_local_dev(&self) -> bool {
        if self.is_production() {
            return false;
        }
        let Ok(parsed) = Url::parse(&self.public_url) else {
            return false;
        };
        match parsed.host() {
            Some(Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        }
    }

    pub fn cookie_path(&self) -> String {
        crate::auth::cookie_path_from_public_url(&self.public_url)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{
        candidate_env_files, load_env_files, validate_and_normalize_public_url, validate_app_env,
        AppConfig,
    };

    #[test]
    fn candidate_env_files_defaults_to_dotenv_pair() {
        assert_eq!(
            candidate_env_files(None, None).unwrap(),
            vec![".env", "../.env"]
        );
        assert_eq!(
            candidate_env_files(Some("  "), Some("")).unwrap(),
            vec![".env", "../.env"]
        );
    }

    #[test]
    fn candidate_env_files_prefers_app_env_specific_files() {
        assert_eq!(
            candidate_env_files(None, Some("development")).unwrap(),
            vec![".env.development", "../.env.development", ".env", "../.env"]
        );
        assert_eq!(
            candidate_env_files(None, Some("test")).unwrap(),
            vec![".env.test", "../.env.test", ".env", "../.env"]
        );
    }

    #[test]
    fn candidate_env_files_production_does_not_fall_back_to_dev_dotenv() {
        assert_eq!(
            candidate_env_files(None, Some(" production ")).unwrap(),
            vec![".env.production", "../.env.production"]
        );
        assert_eq!(
            candidate_env_files(None, Some("PRODUCTION")).unwrap(),
            vec![".env.PRODUCTION", "../.env.PRODUCTION"]
        );
    }

    #[test]
    fn candidate_env_files_uses_only_explicit_env_file() {
        assert_eq!(
            candidate_env_files(Some(" /etc/locomotive.env "), Some("production")).unwrap(),
            vec!["/etc/locomotive.env"]
        );
    }

    #[test]
    fn validate_app_env_rejects_traversal_and_unsafe_chars() {
        assert_eq!(validate_app_env("development").unwrap(), "development");
        assert_eq!(validate_app_env(" production ").unwrap(), "production");
        assert_eq!(validate_app_env("staging_1-a").unwrap(), "staging_1-a");

        for invalid in [
            "",
            "   ",
            "../prod",
            "prod/sub",
            "prod\\sub",
            "..",
            "prod.local",
            "prod env",
        ] {
            assert!(
                validate_app_env(invalid).is_err(),
                "expected APP_ENV '{invalid}' to be rejected"
            );
            if !invalid.trim().is_empty() {
                assert!(candidate_env_files(None, Some(invalid)).is_err());
            }
        }
    }

    #[test]
    fn explicit_missing_env_file_returns_error() {
        let missing = "/nonexistent-locomotive-dir-should-not-exist/custom.env";
        let err = load_env_files(Some(missing), None).unwrap_err();
        assert!(err.contains(missing));
    }

    #[test]
    fn validate_and_normalize_public_url_cases() {
        assert_eq!(
            validate_and_normalize_public_url("http://localhost:5173/").unwrap(),
            "http://localhost:5173"
        );
        assert_eq!(
            validate_and_normalize_public_url("https://vaporlocomotive.dev/treasure-hunter///")
                .unwrap(),
            "https://vaporlocomotive.dev/treasure-hunter"
        );
        assert_eq!(
            validate_and_normalize_public_url("HTTPS://VaporLocomotive.DEV:443/app/").unwrap(),
            "https://vaporlocomotive.dev/app"
        );
        assert_eq!(
            validate_and_normalize_public_url("http://[::1]:5173/").unwrap(),
            "http://[::1]:5173"
        );

        for invalid in [
            "",
            "not-a-url",
            "ftp://example.com",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "https://user@example.com",
            "https://user:pass@example.com/app",
            "https://example.com/app?foo=bar",
            "https://example.com/app?",
            "https://example.com/app#section",
            "https://example.com/app#",
        ] {
            assert!(
                validate_and_normalize_public_url(invalid).is_err(),
                "expected PUBLIC_URL '{invalid}' to be rejected"
            );
        }
    }

    #[test]
    fn from_lookup_enforces_prod_session_secret_and_collects_dev_warnings() {
        let dev_env: HashMap<&str, &str> = HashMap::from([("PUBLIC_URL", "http://localhost:5173")]);
        let (dev_cfg, dev_warnings) =
            AppConfig::from_lookup(|k| dev_env.get(k).map(|v| (*v).to_string())).unwrap();
        assert!(dev_cfg.is_local_dev());
        assert!(!dev_cfg.is_production());
        assert!(!dev_cfg.session_secret.is_empty());
        assert_eq!(dev_warnings.len(), 1);
        assert!(dev_warnings[0].contains("SESSION_SECRET"));

        let prod_missing_secret: HashMap<&str, &str> = HashMap::from([
            ("APP_ENV", "production"),
            ("PUBLIC_URL", "https://vaporlocomotive.dev/treasure-hunter"),
        ]);
        let err = AppConfig::from_lookup(|k| prod_missing_secret.get(k).map(|v| (*v).to_string()))
            .unwrap_err();
        assert!(err.contains("SESSION_SECRET"));

        let prod_valid: HashMap<&str, &str> = HashMap::from([
            ("APP_ENV", "production"),
            ("PUBLIC_URL", "https://vaporlocomotive.dev/treasure-hunter/"),
            ("SESSION_SECRET", "super-secret-prod-value"),
        ]);
        let (prod_cfg, prod_warnings) =
            AppConfig::from_lookup(|k| prod_valid.get(k).map(|v| (*v).to_string())).unwrap();
        assert!(prod_cfg.is_production());
        assert!(!prod_cfg.is_local_dev());
        assert_eq!(
            prod_cfg.public_url,
            "https://vaporlocomotive.dev/treasure-hunter"
        );
        assert_eq!(prod_cfg.cookie_path(), "/treasure-hunter");
        assert!(prod_warnings.is_empty());

        // Even with APP_ENV=production on localhost, is_local_dev must be false
        let prod_localhost: HashMap<&str, &str> = HashMap::from([
            ("APP_ENV", "production"),
            ("PUBLIC_URL", "http://localhost:3001"),
            ("SESSION_SECRET", "prod-secret"),
        ]);
        let (prod_local_cfg, _) =
            AppConfig::from_lookup(|k| prod_localhost.get(k).map(|v| (*v).to_string())).unwrap();
        assert!(!prod_local_cfg.is_local_dev());

        // Non-localhost HTTPS deploy without APP_ENV is still not local dev
        let https_no_env: HashMap<&str, &str> = HashMap::from([
            ("PUBLIC_URL", "https://vaporlocomotive.dev/treasure-hunter"),
            ("SESSION_SECRET", "prod-secret"),
        ]);
        let (https_cfg, _) =
            AppConfig::from_lookup(|k| https_no_env.get(k).map(|v| (*v).to_string())).unwrap();
        assert!(!https_cfg.is_local_dev());
    }
}
