use std::collections::HashMap;

use axum::http::header::COOKIE;
use axum::http::HeaderMap;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use url::Url;

use crate::error::AppError;

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE_NAME: &str = "steam_backlog_session";
pub const SESSION_TTL_SECS: i64 = 7 * 86_400;

const STEAM_OPENID_ENDPOINT: &str = "https://steamcommunity.com/openid/login";
const OPENID_NS: &str = "http://specs.openid.net/auth/2.0";
const OPENID_IDENTIFIER_SELECT: &str = "http://specs.openid.net/auth/2.0/identifier_select";

pub fn is_valid_steam_id64(s: &str) -> bool {
    s.len() == 17 && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn create_session_token(steam_id: &str, secret: &str, now: i64) -> Result<String, AppError> {
    if !is_valid_steam_id64(steam_id) {
        return Err(AppError::BadRequest(
            "유효하지 않은 SteamID64입니다.".to_string(),
        ));
    }
    let expires_at = now + SESSION_TTL_SECS;
    let payload = format!("{steam_id}.{expires_at}");

    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|e| AppError::Internal(format!("세션 서명 초기화 실패: {e}")))?;
    mac.update(payload.as_bytes());
    let sig_hex = hex::encode(mac.finalize().into_bytes());

    Ok(format!("{payload}.{sig_hex}"))
}

pub fn verify_session_token(token: &str, secret: &str, now: i64) -> Option<String> {
    let mut parts = token.split('.');
    let steam_id = parts.next()?;
    let expires_str = parts.next()?;
    let sig_hex = parts.next()?;
    if parts.next().is_some() {
        return None;
    }

    if !is_valid_steam_id64(steam_id) {
        return None;
    }

    let expires_at: i64 = expires_str.parse().ok()?;
    if expires_at <= now {
        return None;
    }

    let sig_bytes = hex::decode(sig_hex).ok()?;
    let payload = format!("{steam_id}.{expires_str}");
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(payload.as_bytes());
    mac.verify_slice(&sig_bytes).ok()?;

    Some(steam_id.to_string())
}

pub fn extract_session_steam_id(headers: &HeaderMap, secret: &str, now: i64) -> Option<String> {
    for header_value in headers.get_all(COOKIE) {
        let Ok(cookie_str) = header_value.to_str() else {
            continue;
        };
        for pair in cookie_str.split(';') {
            let trimmed = pair.trim();
            if let Some((name, value)) = trimmed.split_once('=') {
                if name.trim() == SESSION_COOKIE_NAME {
                    if let Some(steam_id) = verify_session_token(value.trim(), secret, now) {
                        return Some(steam_id);
                    }
                }
            }
        }
    }
    None
}

fn normalize_cookie_path(raw: &str) -> &str {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty()
        || !trimmed.starts_with('/')
        || trimmed.bytes().any(|b| b == b';' || b.is_ascii_control())
    {
        "/"
    } else {
        trimmed
    }
}

pub fn cookie_path_from_public_url(public_url: &str) -> String {
    let Ok(parsed) = Url::parse(public_url.trim()) else {
        return "/".to_string();
    };
    normalize_cookie_path(parsed.path()).to_string()
}

pub fn build_set_cookie_header(token: &str, is_https: bool, cookie_path: &str) -> String {
    let path = normalize_cookie_path(cookie_path);
    let secure = if is_https { "; Secure" } else { "" };
    format!(
        "{SESSION_COOKIE_NAME}={token}; HttpOnly; Path={path}; SameSite=Lax; Max-Age={SESSION_TTL_SECS}{secure}"
    )
}

pub fn build_clear_cookie_header(is_https: bool, cookie_path: &str) -> String {
    let path = normalize_cookie_path(cookie_path);
    let secure = if is_https { "; Secure" } else { "" };
    format!("{SESSION_COOKIE_NAME}=; HttpOnly; Path={path}; SameSite=Lax; Max-Age=0{secure}")
}

pub fn build_steam_openid_login_url(public_url: &str) -> Result<String, AppError> {
    let trimmed = public_url.trim();
    let parsed = Url::parse(trimmed)
        .map_err(|e| AppError::Internal(format!("PUBLIC_URL 파싱 실패: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::Internal(
            "PUBLIC_URL은 http 또는 https 스킴이어야 합니다.".to_string(),
        ));
    }
    let origin = parsed.origin().ascii_serialization();
    if origin == "null" {
        return Err(AppError::Internal(
            "PUBLIC_URL의 origin을 확인할 수 없습니다.".to_string(),
        ));
    }

    let base = trimmed.trim_end_matches('/');
    let return_to = format!("{base}/api/auth/steam/callback");
    // Steam OpenID 2.0 expects realm to be the site origin with a trailing slash.
    let realm = format!("{origin}/");

    let mut url = Url::parse(STEAM_OPENID_ENDPOINT)
        .map_err(|e| AppError::Internal(format!("OpenID URL 생성 실패: {e}")))?;
    url.query_pairs_mut()
        .append_pair("openid.ns", OPENID_NS)
        .append_pair("openid.mode", "checkid_setup")
        .append_pair("openid.return_to", &return_to)
        .append_pair("openid.realm", &realm)
        .append_pair("openid.identity", OPENID_IDENTIFIER_SELECT)
        .append_pair("openid.claimed_id", OPENID_IDENTIFIER_SELECT);

    Ok(url.to_string())
}

pub fn extract_steam_id_from_claimed_id(claimed_id: &str) -> Option<String> {
    let parsed = Url::parse(claimed_id).ok()?;
    let host = parsed.host_str()?;
    if host != "steamcommunity.com" && host != "www.steamcommunity.com" {
        return None;
    }

    let segments: Vec<&str> = parsed.path_segments()?.collect();
    if segments.len() == 3 && segments[0] == "openid" && segments[1] == "id" {
        let candidate = segments[2];
        if is_valid_steam_id64(candidate) {
            return Some(candidate.to_string());
        }
    }
    None
}

pub fn validate_openid_callback_params(
    public_url: &str,
    params: &HashMap<String, String>,
) -> Result<String, AppError> {
    let mode = params.get("openid.mode").map(String::as_str).unwrap_or("");
    if mode == "cancel" {
        return Err(AppError::Unauthorized(
            "Steam 로그인이 취소되었습니다.".to_string(),
        ));
    }
    if mode != "id_res" {
        return Err(AppError::Unauthorized(
            "유효하지 않은 Steam OpenID 응답 모드입니다.".to_string(),
        ));
    }

    let op_endpoint = params
        .get("openid.op_endpoint")
        .map(String::as_str)
        .unwrap_or("");
    if op_endpoint != STEAM_OPENID_ENDPOINT {
        return Err(AppError::Unauthorized(
            "신뢰할 수 없는 OpenID 공급자 응답입니다.".to_string(),
        ));
    }

    let expected_return_to = format!(
        "{}/api/auth/steam/callback",
        public_url.trim_end_matches('/')
    );
    let expected_url = Url::parse(&expected_return_to)
        .map_err(|e| AppError::Internal(format!("return_to URL 파싱 실패: {e}")))?;

    let return_to = params
        .get("openid.return_to")
        .map(String::as_str)
        .unwrap_or("");
    let actual_url = Url::parse(return_to).map_err(|_| {
        AppError::Unauthorized("OpenID return_to 주소가 유효하지 않습니다.".to_string())
    })?;

    if actual_url.scheme() != expected_url.scheme()
        || actual_url.host_str() != expected_url.host_str()
        || actual_url.port_or_known_default() != expected_url.port_or_known_default()
        || actual_url.path() != expected_url.path()
    {
        return Err(AppError::Unauthorized(
            "OpenID return_to 주소가 일치하지 않습니다.".to_string(),
        ));
    }

    let claimed_id = params
        .get("openid.claimed_id")
        .map(String::as_str)
        .unwrap_or("");
    let steam_id = extract_steam_id_from_claimed_id(claimed_id).ok_or_else(|| {
        AppError::Unauthorized("Steam OpenID 응답에서 SteamID64를 추출할 수 없습니다.".to_string())
    })?;

    if let Some(identity) = params.get("openid.identity") {
        if identity != claimed_id {
            return Err(AppError::Unauthorized(
                "Steam OpenID identity와 claimed_id가 일치하지 않습니다.".to_string(),
            ));
        }
    }

    let signed_fields: Vec<&str> = params
        .get("openid.signed")
        .map(String::as_str)
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .collect();
    for required in ["op_endpoint", "return_to", "claimed_id", "identity"] {
        if !signed_fields.contains(&required) {
            return Err(AppError::Unauthorized(format!(
                "Steam OpenID 서명 필드({required})가 누락되었습니다."
            )));
        }
    }

    Ok(steam_id)
}

pub async fn verify_steam_openid_callback(
    http: &reqwest::Client,
    public_url: &str,
    params: &HashMap<String, String>,
) -> Result<String, AppError> {
    let steam_id = validate_openid_callback_params(public_url, params)?;

    let mut form_params: Vec<(String, String)> = Vec::new();
    for (k, v) in params {
        if k.starts_with("openid.") {
            if k == "openid.mode" {
                form_params.push((k.clone(), "check_authentication".to_string()));
            } else {
                form_params.push((k.clone(), v.clone()));
            }
        }
    }

    let resp = http
        .post(STEAM_OPENID_ENDPOINT)
        .form(&form_params)
        .send()
        .await
        .map_err(|e| AppError::SteamUpstream(format!("Steam OpenID 검증 요청 실패: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::SteamUpstream(format!(
            "Steam OpenID 검증 HTTP 오류: {}",
            resp.status()
        )));
    }

    let body = resp
        .text()
        .await
        .map_err(|e| AppError::SteamUpstream(format!("Steam OpenID 검증 응답 읽기 실패: {e}")))?;

    let is_valid = body.lines().any(|line| line.trim() == "is_valid:true");
    if !is_valid {
        return Err(AppError::Unauthorized(
            "Steam OpenID 서명 검증에 실패했습니다.".to_string(),
        ));
    }

    Ok(steam_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_token_sign_verify_tamper_and_expiry() {
        let secret = "super-secret-test-key";
        let now = 1_700_000_000;
        let steam_id = "76561198000000001";

        let token = create_session_token(steam_id, secret, now).expect("create token");
        assert_eq!(
            verify_session_token(&token, secret, now + 10).as_deref(),
            Some(steam_id)
        );

        // Wrong secret fails
        assert_eq!(verify_session_token(&token, "wrong-secret", now + 10), None);

        // Expired token fails
        assert_eq!(
            verify_session_token(&token, secret, now + SESSION_TTL_SECS + 1),
            None
        );

        // Tampered payload fails
        let tampered = token.replacen("76561198000000001", "76561198000000002", 1);
        assert_eq!(verify_session_token(&tampered, secret, now + 10), None);
    }

    #[test]
    fn extract_steam_id_from_claimed_id_cases() {
        assert_eq!(
            extract_steam_id_from_claimed_id(
                "https://steamcommunity.com/openid/id/76561198012345678"
            )
            .as_deref(),
            Some("76561198012345678")
        );
        assert_eq!(
            extract_steam_id_from_claimed_id("https://evil.example/openid/id/76561198012345678"),
            None
        );
        assert_eq!(
            extract_steam_id_from_claimed_id("https://steamcommunity.com/openid/id/notanid"),
            None
        );
    }

    fn sample_openid_params() -> HashMap<String, String> {
        let claimed = "https://steamcommunity.com/openid/id/76561198012345678".to_string();
        HashMap::from([
            ("openid.ns".to_string(), OPENID_NS.to_string()),
            ("openid.mode".to_string(), "id_res".to_string()),
            (
                "openid.op_endpoint".to_string(),
                STEAM_OPENID_ENDPOINT.to_string(),
            ),
            (
                "openid.return_to".to_string(),
                "http://localhost:5173/api/auth/steam/callback".to_string(),
            ),
            ("openid.claimed_id".to_string(), claimed.clone()),
            ("openid.identity".to_string(), claimed),
            (
                "openid.signed".to_string(),
                "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle"
                    .to_string(),
            ),
        ])
    }

    #[test]
    fn validate_openid_callback_params_security_checks() {
        let valid = sample_openid_params();
        assert_eq!(
            validate_openid_callback_params("http://localhost:5173", &valid)
                .expect("valid openid")
                .as_str(),
            "76561198012345678"
        );

        let mut cancelled = valid.clone();
        cancelled.insert("openid.mode".to_string(), "cancel".to_string());
        assert!(validate_openid_callback_params("http://localhost:5173", &cancelled).is_err());

        // Reject host/path prefix spoofing (e.g. callback.evil.com or /callback-spoof)
        let mut spoofed_return = valid.clone();
        spoofed_return.insert(
            "openid.return_to".to_string(),
            "http://localhost:5173/api/auth/steam/callback.evil".to_string(),
        );
        assert!(validate_openid_callback_params("http://localhost:5173", &spoofed_return).is_err());

        let mut wrong_port = valid.clone();
        wrong_port.insert(
            "openid.return_to".to_string(),
            "http://localhost:9999/api/auth/steam/callback".to_string(),
        );
        assert!(validate_openid_callback_params("http://localhost:5173", &wrong_port).is_err());

        let mut mismatched_identity = valid.clone();
        mismatched_identity.insert(
            "openid.identity".to_string(),
            "https://steamcommunity.com/openid/id/76561198999999999".to_string(),
        );
        assert!(
            validate_openid_callback_params("http://localhost:5173", &mismatched_identity).is_err()
        );

        let mut missing_signed = valid.clone();
        missing_signed.insert(
            "openid.signed".to_string(),
            "op_endpoint,return_to,identity".to_string(),
        );
        assert!(validate_openid_callback_params("http://localhost:5173", &missing_signed).is_err());
    }

    #[test]
    fn extract_session_steam_id_from_multiple_cookies() {
        let secret = "cookie-secret";
        let now = 1_700_000_000;
        let token = create_session_token("76561198012345678", secret, now).expect("token");

        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            format!("other=abc; {SESSION_COOKIE_NAME}={token}; theme=dark")
                .parse()
                .unwrap(),
        );
        assert_eq!(
            extract_session_steam_id(&headers, secret, now + 1).as_deref(),
            Some("76561198012345678")
        );
    }

    #[test]
    fn session_cookie_headers_scope_path_to_public_url() {
        assert_eq!(
            cookie_path_from_public_url("https://vaporlocomotive.dev"),
            "/"
        );
        assert_eq!(
            cookie_path_from_public_url("https://vaporlocomotive.dev/"),
            "/"
        );
        assert_eq!(
            cookie_path_from_public_url("https://vaporlocomotive.dev/treasure-hunter"),
            "/treasure-hunter"
        );
        assert_eq!(
            cookie_path_from_public_url("https://vaporlocomotive.dev/treasure-hunter/"),
            "/treasure-hunter"
        );

        let root_set = build_set_cookie_header("tok", false, "/");
        assert!(root_set.contains("Path=/;"));
        assert!(!root_set.contains("; Secure"));

        let subpath_set = build_set_cookie_header("tok", true, "/treasure-hunter/");
        assert!(subpath_set.contains("Path=/treasure-hunter;"));
        assert!(subpath_set.ends_with("; Secure"));

        let subpath_clear = build_clear_cookie_header(true, "/treasure-hunter");
        assert!(subpath_clear.contains("Path=/treasure-hunter;"));
        assert!(subpath_clear.contains("Max-Age=0"));
        assert!(subpath_clear.ends_with("; Secure"));

        let root_clear = build_clear_cookie_header(false, "/");
        assert!(root_clear.contains("Path=/;"));
        assert!(!root_clear.contains("; Secure"));
    }

    #[test]
    fn openid_login_url_uses_origin_trailing_slash_realm_and_rejects_opaque_urls() {
        let subpath_url =
            build_steam_openid_login_url("https://vaporlocomotive.dev/treasure-hunter")
                .expect("subpath login url");
        let parsed = Url::parse(&subpath_url).unwrap();
        let params: HashMap<String, String> = parsed.query_pairs().into_owned().collect();
        assert_eq!(
            params.get("openid.realm").map(String::as_str),
            Some("https://vaporlocomotive.dev/")
        );
        assert_eq!(
            params.get("openid.return_to").map(String::as_str),
            Some("https://vaporlocomotive.dev/treasure-hunter/api/auth/steam/callback")
        );

        assert!(build_steam_openid_login_url("not-a-url").is_err());
        assert!(build_steam_openid_login_url("data:text/plain,hello").is_err());
        assert!(build_steam_openid_login_url("file:///etc/passwd").is_err());
    }
}
