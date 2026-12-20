use std::collections::HashMap;

use axum::http::header::COOKIE;
use axum::http::HeaderMap;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use url::Url;
use uuid::Uuid;

use crate::config::is_weak_session_secret;
use crate::db::Db;
use crate::error::{sanitize_reqwest_error, AppError};
use crate::steam::read_response_bytes_limited;

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE_NAME: &str = "steam_backlog_session";
pub const SESSION_TTL_SECS: i64 = 7 * 86_400;
pub const OPENID_STATE_COOKIE_NAME: &str = "steam_openid_state";
pub const OPENID_STATE_TTL_SECS: i64 = 300;
pub const OPENID_NONCE_WINDOW_SECS: i64 = 300;

const STEAM_OPENID_ENDPOINT: &str = "https://steamcommunity.com/openid/login";
const OPENID_NS: &str = "http://specs.openid.net/auth/2.0";
const OPENID_IDENTIFIER_SELECT: &str = "http://specs.openid.net/auth/2.0/identifier_select";
const MAX_OPENID_VERIFY_RESPONSE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenIdErrorCode {
    Cancelled,
    InvalidState,
    InvalidResponse,
    ReplayDetected,
    UpstreamError,
}

impl OpenIdErrorCode {
    pub fn as_query_value(self) -> &'static str {
        match self {
            OpenIdErrorCode::Cancelled => "cancelled",
            OpenIdErrorCode::InvalidState => "invalid_state",
            OpenIdErrorCode::InvalidResponse => "invalid_response",
            OpenIdErrorCode::ReplayDetected => "replay_detected",
            OpenIdErrorCode::UpstreamError => "upstream_error",
        }
    }
}

#[derive(Debug)]
pub struct OpenIdError {
    pub code: OpenIdErrorCode,
    pub detail: String,
}

impl OpenIdError {
    fn new(code: OpenIdErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
}

pub fn is_valid_steam_id64(s: &str) -> bool {
    s.len() == 17 && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn is_valid_openid_state(s: &str) -> bool {
    (16..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    if a_bytes.len() != b_bytes.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a_bytes.iter().zip(b_bytes.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn generate_openid_state() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub fn create_session_token(steam_id: &str, secret: &str, now: i64) -> Result<String, AppError> {
    if !is_valid_steam_id64(steam_id) {
        return Err(AppError::BadRequest(
            "유효하지 않은 SteamID64입니다.".to_string(),
        ));
    }
    if is_weak_session_secret(secret) {
        return Err(AppError::Internal(
            "SESSION_SECRET does not meet minimum strength requirements".to_string(),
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
    if is_weak_session_secret(secret) {
        return None;
    }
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

fn extract_cookie_values(headers: &HeaderMap, cookie_name: &str) -> Vec<String> {
    let mut values = Vec::new();
    for header_value in headers.get_all(COOKIE) {
        let Ok(cookie_str) = header_value.to_str() else {
            continue;
        };
        for pair in cookie_str.split(';') {
            let trimmed = pair.trim();
            if let Some((name, value)) = trimmed.split_once('=') {
                if name.trim() == cookie_name {
                    values.push(value.trim().to_string());
                }
            }
        }
    }
    values
}

pub fn extract_session_steam_id(headers: &HeaderMap, secret: &str, now: i64) -> Option<String> {
    for value in extract_cookie_values(headers, SESSION_COOKIE_NAME) {
        if let Some(steam_id) = verify_session_token(&value, secret, now) {
            return Some(steam_id);
        }
    }
    None
}

pub fn extract_openid_state_cookie(headers: &HeaderMap) -> Option<String> {
    extract_cookie_values(headers, OPENID_STATE_COOKIE_NAME)
        .into_iter()
        .find(|v| is_valid_openid_state(v))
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

pub fn openid_state_cookie_path(public_url: &str) -> String {
    let base_path = cookie_path_from_public_url(public_url);
    if base_path == "/" {
        "/api/auth/steam/callback".to_string()
    } else {
        format!("{base_path}/api/auth/steam/callback")
    }
}

pub fn build_openid_state_cookie_header(state: &str, public_url: &str, is_https: bool) -> String {
    let secure = if is_https { "; Secure" } else { "" };
    let path = openid_state_cookie_path(public_url);
    format!(
        "{OPENID_STATE_COOKIE_NAME}={state}; HttpOnly; Path={path}; SameSite=Lax; Max-Age={OPENID_STATE_TTL_SECS}{secure}"
    )
}

pub fn build_clear_openid_state_cookie_header(public_url: &str, is_https: bool) -> String {
    let secure = if is_https { "; Secure" } else { "" };
    let path = openid_state_cookie_path(public_url);
    format!("{OPENID_STATE_COOKIE_NAME}=; HttpOnly; Path={path}; SameSite=Lax; Max-Age=0{secure}")
}

pub fn build_steam_openid_login_url(public_url: &str, state: &str) -> Result<String, AppError> {
    if !is_valid_openid_state(state) {
        return Err(AppError::Internal("Invalid OpenID state token".to_string()));
    }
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
    let mut return_to_url = Url::parse(&format!("{base}/api/auth/steam/callback"))
        .map_err(|e| AppError::Internal(format!("OpenID return_to URL 생성 실패: {e}")))?;
    return_to_url.query_pairs_mut().append_pair("state", state);
    // Steam OpenID 2.0 expects realm to be the site origin with a trailing slash.
    let realm = format!("{origin}/");

    let mut url = Url::parse(STEAM_OPENID_ENDPOINT)
        .map_err(|e| AppError::Internal(format!("OpenID URL 생성 실패: {e}")))?;
    url.query_pairs_mut()
        .append_pair("openid.ns", OPENID_NS)
        .append_pair("openid.mode", "checkid_setup")
        .append_pair("openid.return_to", return_to_url.as_str())
        .append_pair("openid.realm", &realm)
        .append_pair("openid.identity", OPENID_IDENTIFIER_SELECT)
        .append_pair("openid.claimed_id", OPENID_IDENTIFIER_SELECT);

    Ok(url.to_string())
}

pub fn extract_steam_id_from_claimed_id(claimed_id: &str) -> Option<String> {
    let parsed = Url::parse(claimed_id).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    if parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }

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

fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap {
                29
            } else {
                28
            }
        }
        _ => return None,
    };
    if day < 1 || day > max_day {
        return None;
    }

    // Howard Hinnant's civil-from-days inverse algorithm (days since 1970-01-01).
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Parse an OpenID 2.0 `response_nonce` (`YYYY-MM-DDTHH:MM:SSZ<unique>`) into Unix seconds.
pub fn parse_openid_nonce_timestamp(response_marker: &str) -> Option<i64> {
    if response_marker.len() < 21 || response_marker.len() > 255 {
        return None;
    }
    if !response_marker.is_ascii() || response_marker.bytes().any(|b| !(0x21..=0x7e).contains(&b)) {
        return None;
    }

    let ts = &response_marker[..20];
    let bytes = ts.as_bytes();
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[19] != b'Z'
    {
        return None;
    }

    if !bytes[0..4]
        .iter()
        .chain(&bytes[5..7])
        .chain(&bytes[8..10])
        .chain(&bytes[11..13])
        .chain(&bytes[14..16])
        .chain(&bytes[17..19])
        .all(u8::is_ascii_digit)
    {
        return None;
    }

    let year: i64 = ts[0..4].parse().ok()?;
    let month: u32 = ts[5..7].parse().ok()?;
    let day: u32 = ts[8..10].parse().ok()?;
    let hour: u32 = ts[11..13].parse().ok()?;
    let minute: u32 = ts[14..16].parse().ok()?;
    let second: u32 = ts[17..19].parse().ok()?;

    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }

    let days = days_from_civil(year, month, day)?;
    days.checked_mul(86_400)?
        .checked_add(i64::from(hour) * 3_600 + i64::from(minute) * 60 + i64::from(second))
}

pub fn validate_openid_callback_params(
    public_url: &str,
    expected_state: &str,
    params: &HashMap<String, String>,
    now: i64,
) -> Result<(String, String), OpenIdError> {
    let mode = params.get("openid.mode").map(String::as_str).unwrap_or("");
    if mode == "cancel" {
        return Err(OpenIdError::new(
            OpenIdErrorCode::Cancelled,
            "Steam login cancelled by user",
        ));
    }

    if !is_valid_openid_state(expected_state) {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidState,
            "Missing or invalid OpenID state cookie",
        ));
    }

    let actual_state = params.get("state").map(String::as_str).unwrap_or("");
    if !constant_time_eq(expected_state, actual_state) {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidState,
            "OpenID state parameter does not match cookie",
        ));
    }

    let ns = params.get("openid.ns").map(String::as_str).unwrap_or("");
    if ns != OPENID_NS {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Invalid or missing openid.ns",
        ));
    }

    if mode != "id_res" {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Invalid openid.mode",
        ));
    }

    let op_endpoint = params
        .get("openid.op_endpoint")
        .map(String::as_str)
        .unwrap_or("");
    if op_endpoint != STEAM_OPENID_ENDPOINT {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Untrusted openid.op_endpoint",
        ));
    }

    let expected_return_to = format!(
        "{}/api/auth/steam/callback",
        public_url.trim_end_matches('/')
    );
    let expected_url = Url::parse(&expected_return_to).map_err(|_| {
        OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Server public_url is invalid",
        )
    })?;

    let return_to = params
        .get("openid.return_to")
        .map(String::as_str)
        .unwrap_or("");
    let actual_url = Url::parse(return_to).map_err(|_| {
        OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Malformed openid.return_to",
        )
    })?;

    if actual_url.scheme() != expected_url.scheme()
        || actual_url.host_str() != expected_url.host_str()
        || actual_url.port_or_known_default() != expected_url.port_or_known_default()
        || actual_url.path() != expected_url.path()
        || !actual_url.username().is_empty()
        || actual_url.password().is_some()
        || actual_url.fragment().is_some()
    {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "openid.return_to origin or path mismatch",
        ));
    }

    let return_to_pairs: Vec<(String, String)> = actual_url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if return_to_pairs.len() != 1
        || return_to_pairs[0].0 != "state"
        || !constant_time_eq(&return_to_pairs[0].1, expected_state)
    {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidState,
            "openid.return_to state query mismatch",
        ));
    }

    let claimed_id = params
        .get("openid.claimed_id")
        .map(String::as_str)
        .unwrap_or("");
    let steam_id = extract_steam_id_from_claimed_id(claimed_id).ok_or_else(|| {
        OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Invalid openid.claimed_id",
        )
    })?;

    let Some(identity) = params.get("openid.identity").map(String::as_str) else {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Missing openid.identity",
        ));
    };
    if identity != claimed_id {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "openid.identity does not match openid.claimed_id",
        ));
    }

    let sig = params.get("openid.sig").map(String::as_str).unwrap_or("");
    let assoc_handle = params
        .get("openid.assoc_handle")
        .map(String::as_str)
        .unwrap_or("");
    if sig.trim().is_empty() || assoc_handle.trim().is_empty() {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Missing openid.sig or openid.assoc_handle",
        ));
    }

    let signed_fields: Vec<&str> = params
        .get("openid.signed")
        .map(String::as_str)
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .collect();
    for required in [
        "op_endpoint",
        "return_to",
        "claimed_id",
        "identity",
        "response_nonce",
        "assoc_handle",
    ] {
        if !signed_fields.contains(&required) {
            return Err(OpenIdError::new(
                OpenIdErrorCode::InvalidResponse,
                format!("Missing required signed field: {required}"),
            ));
        }
    }

    let Some(raw_marker) = params.get("openid.response_nonce").map(String::as_str) else {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Missing openid.response_nonce",
        ));
    };
    let marker_ts = parse_openid_nonce_timestamp(raw_marker).ok_or_else(|| {
        OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Invalid openid.response_nonce format",
        )
    })?;
    if (now - marker_ts).abs() > OPENID_NONCE_WINDOW_SECS {
        return Err(OpenIdError::new(
            OpenIdErrorCode::ReplayDetected,
            "openid.response_nonce timestamp outside allowed window",
        ));
    }

    Ok((steam_id, raw_marker.to_string()))
}

pub fn parse_check_authentication_response(body: &str) -> bool {
    let mut has_ns = false;
    let mut is_valid = false;
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed == format!("ns:{OPENID_NS}") {
            has_ns = true;
        } else if trimmed == "is_valid:true" {
            is_valid = true;
        } else if trimmed == "is_valid:false" {
            return false;
        }
    }
    has_ns && is_valid
}

/// Compute replay-marker persistence expiry covering positive clock skew within the allowed window.
pub fn openid_nonce_expires_at(now: i64, response_marker: &str) -> i64 {
    let base = parse_openid_nonce_timestamp(response_marker)
        .map(|ts| now.max(ts))
        .unwrap_or(now);
    base.saturating_add(OPENID_NONCE_WINDOW_SECS + 1)
}

pub async fn verify_steam_openid_callback(
    http: &reqwest::Client,
    db: &Db,
    public_url: &str,
    expected_state: &str,
    params: &HashMap<String, String>,
    now: i64,
) -> Result<String, OpenIdError> {
    let (steam_id, response_marker) =
        validate_openid_callback_params(public_url, expected_state, params, now)?;

    let already_used = db
        .has_openid_nonce(&response_marker, now)
        .await
        .map_err(|_| {
            OpenIdError::new(
                OpenIdErrorCode::UpstreamError,
                "Failed to check OpenID nonce store",
            )
        })?;
    if already_used {
        return Err(OpenIdError::new(
            OpenIdErrorCode::ReplayDetected,
            "OpenID response_nonce replay detected",
        ));
    }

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
        .map_err(|e| {
            OpenIdError::new(
                OpenIdErrorCode::UpstreamError,
                format!(
                    "Steam OpenID verification request failed: {}",
                    sanitize_reqwest_error(&e)
                ),
            )
        })?;

    if !resp.status().is_success() {
        return Err(OpenIdError::new(
            OpenIdErrorCode::UpstreamError,
            format!("Steam OpenID verification HTTP error: {}", resp.status()),
        ));
    }

    let bytes = read_response_bytes_limited(resp, MAX_OPENID_VERIFY_RESPONSE_BYTES, "Steam OpenID")
        .await
        .map_err(|e| {
            OpenIdError::new(
                OpenIdErrorCode::UpstreamError,
                format!("Steam OpenID response read error: {e:?}"),
            )
        })?;
    let body = String::from_utf8(bytes).map_err(|_| {
        OpenIdError::new(
            OpenIdErrorCode::UpstreamError,
            "Steam OpenID response was not valid UTF-8",
        )
    })?;

    if !parse_check_authentication_response(&body) {
        return Err(OpenIdError::new(
            OpenIdErrorCode::InvalidResponse,
            "Steam OpenID signature verification failed",
        ));
    }

    let expires_at = openid_nonce_expires_at(now, &response_marker);
    let consumed = db
        .consume_openid_nonce(&response_marker, now, expires_at)
        .await
        .map_err(|_| {
            OpenIdError::new(
                OpenIdErrorCode::UpstreamError,
                "Failed to persist consumed OpenID nonce",
            )
        })?;
    if !consumed {
        return Err(OpenIdError::new(
            OpenIdErrorCode::ReplayDetected,
            "Concurrent OpenID response_nonce replay detected",
        ));
    }

    Ok(steam_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_STATE: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90";

    #[test]
    fn session_token_sign_verify_tamper_expiry_and_weak_secret_rejection() {
        let now = 1_700_000_000;
        let steam_id = "76561198000000001";
        let secret = crate::config::generate_ephemeral_session_secret();
        let wrong_secret = crate::config::generate_ephemeral_session_secret();
        let weak_secret = format!("change-me-{}", Uuid::new_v4().simple());

        let token = create_session_token(steam_id, &secret, now).expect("create token");
        assert_eq!(
            verify_session_token(&token, &secret, now + 10).as_deref(),
            Some(steam_id)
        );

        // Wrong secret fails
        assert_eq!(verify_session_token(&token, &wrong_secret, now + 10), None);

        // Weak / placeholder secret rejected on both sign and verify
        assert!(create_session_token(steam_id, &weak_secret, now).is_err());
        assert_eq!(verify_session_token(&token, &weak_secret, now + 10), None);

        // Expired token fails
        assert_eq!(
            verify_session_token(&token, &secret, now + SESSION_TTL_SECS + 1),
            None
        );

        // Tampered payload fails
        let tampered = token.replacen("76561198000000001", "76561198000000002", 1);
        assert_eq!(verify_session_token(&tampered, &secret, now + 10), None);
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
        // Reject non-HTTPS scheme
        assert_eq!(
            extract_steam_id_from_claimed_id(
                "http://steamcommunity.com/openid/id/76561198012345678"
            ),
            None
        );
        // Reject query/fragment/port/userinfo
        assert_eq!(
            extract_steam_id_from_claimed_id(
                "https://steamcommunity.com/openid/id/76561198012345678?foo=1"
            ),
            None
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

    #[test]
    fn openid_nonce_timestamp_parsing() {
        // 2025-06-15T12:00:00Z == 1749988800
        assert_eq!(
            parse_openid_nonce_timestamp("2025-06-15T12:00:00Zuniq123"),
            Some(1_749_988_800)
        );
        assert_eq!(parse_openid_nonce_timestamp("2025-06-15T12:00:00Z"), None);
        assert_eq!(
            parse_openid_nonce_timestamp("2025-02-29T00:00:00Zabc"),
            None
        );
        assert_eq!(
            parse_openid_nonce_timestamp("2024-02-29T00:00:00Zabc"),
            Some(1_709_164_800)
        );
        assert_eq!(parse_openid_nonce_timestamp("not-a-nonce"), None);
        assert_eq!(
            parse_openid_nonce_timestamp("2025-+6-+5T+1:+2:+3Zabc"),
            None
        );
    }

    fn sample_openid_params() -> HashMap<String, String> {
        let claimed = "https://steamcommunity.com/openid/id/76561198012345678".to_string();
        HashMap::from([
            ("state".to_string(), TEST_STATE.to_string()),
            ("openid.ns".to_string(), OPENID_NS.to_string()),
            ("openid.mode".to_string(), "id_res".to_string()),
            (
                "openid.op_endpoint".to_string(),
                STEAM_OPENID_ENDPOINT.to_string(),
            ),
            (
                "openid.return_to".to_string(),
                format!("http://localhost:5173/api/auth/steam/callback?state={TEST_STATE}"),
            ),
            ("openid.claimed_id".to_string(), claimed.clone()),
            ("openid.identity".to_string(), claimed),
            (
                "openid.response_nonce".to_string(),
                "2025-06-15T12:00:00Zabc123unique".to_string(),
            ),
            ("openid.assoc_handle".to_string(), "1234567890".to_string()),
            ("openid.sig".to_string(), "base64signature==".to_string()),
            (
                "openid.signed".to_string(),
                "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle"
                    .to_string(),
            ),
        ])
    }

    #[test]
    fn validate_openid_callback_params_security_checks() {
        let now = 1_749_988_820; // 20s after sample response marker
        let valid = sample_openid_params();
        let (steam_id, response_marker) =
            validate_openid_callback_params("http://localhost:5173", TEST_STATE, &valid, now)
                .expect("valid openid");
        assert_eq!(steam_id, "76561198012345678");
        assert_eq!(response_marker, "2025-06-15T12:00:00Zabc123unique");

        // Login CSRF: mismatched state cookie
        assert_eq!(
            validate_openid_callback_params(
                "http://localhost:5173",
                "00001111222233334444555566667777",
                &valid,
                now
            )
            .unwrap_err()
            .code,
            OpenIdErrorCode::InvalidState
        );

        // Cancelled
        let mut cancelled = valid.clone();
        cancelled.insert("openid.mode".to_string(), "cancel".to_string());
        assert_eq!(
            validate_openid_callback_params("http://localhost:5173", TEST_STATE, &cancelled, now)
                .unwrap_err()
                .code,
            OpenIdErrorCode::Cancelled
        );

        // Missing or wrong openid.ns
        let mut bad_ns = valid.clone();
        bad_ns.insert("openid.ns".to_string(), "http://evil.example".to_string());
        assert!(
            validate_openid_callback_params("http://localhost:5173", TEST_STATE, &bad_ns, now)
                .is_err()
        );

        // Reject host/path prefix spoofing
        let mut spoofed_return = valid.clone();
        spoofed_return.insert(
            "openid.return_to".to_string(),
            format!("http://localhost:5173/api/auth/steam/callback.evil?state={TEST_STATE}"),
        );
        assert!(validate_openid_callback_params(
            "http://localhost:5173",
            TEST_STATE,
            &spoofed_return,
            now
        )
        .is_err());

        // Reject extra query params in return_to
        let mut extra_query = valid.clone();
        extra_query.insert(
            "openid.return_to".to_string(),
            format!("http://localhost:5173/api/auth/steam/callback?state={TEST_STATE}&next=evil"),
        );
        assert!(validate_openid_callback_params(
            "http://localhost:5173",
            TEST_STATE,
            &extra_query,
            now
        )
        .is_err());

        // Reject wrong port
        let mut wrong_port = valid.clone();
        wrong_port.insert(
            "openid.return_to".to_string(),
            format!("http://localhost:9999/api/auth/steam/callback?state={TEST_STATE}"),
        );
        assert!(validate_openid_callback_params(
            "http://localhost:5173",
            TEST_STATE,
            &wrong_port,
            now
        )
        .is_err());

        // Reject missing openid.identity
        let mut missing_identity = valid.clone();
        missing_identity.remove("openid.identity");
        assert!(validate_openid_callback_params(
            "http://localhost:5173",
            TEST_STATE,
            &missing_identity,
            now
        )
        .is_err());

        // Reject mismatched identity
        let mut mismatched_identity = valid.clone();
        mismatched_identity.insert(
            "openid.identity".to_string(),
            "https://steamcommunity.com/openid/id/76561198999999999".to_string(),
        );
        assert!(validate_openid_callback_params(
            "http://localhost:5173",
            TEST_STATE,
            &mismatched_identity,
            now
        )
        .is_err());

        // Reject missing response_nonce in openid.signed
        let mut missing_signed = valid.clone();
        missing_signed.insert(
            "openid.signed".to_string(),
            "op_endpoint,return_to,claimed_id,identity,assoc_handle".to_string(),
        );
        assert!(validate_openid_callback_params(
            "http://localhost:5173",
            TEST_STATE,
            &missing_signed,
            now
        )
        .is_err());

        // Reject missing openid.response_nonce
        let mut missing_marker = valid.clone();
        missing_marker.remove("openid.response_nonce");
        assert_eq!(
            validate_openid_callback_params(
                "http://localhost:5173",
                TEST_STATE,
                &missing_marker,
                now
            )
            .unwrap_err()
            .code,
            OpenIdErrorCode::InvalidResponse
        );

        // Reject expired response marker timestamp (>300s)
        assert_eq!(
            validate_openid_callback_params(
                "http://localhost:5173",
                TEST_STATE,
                &valid,
                now + OPENID_NONCE_WINDOW_SECS + 50
            )
            .unwrap_err()
            .code,
            OpenIdErrorCode::ReplayDetected
        );
    }

    #[test]
    fn check_authentication_parser_requires_ns_and_is_valid_true() {
        assert!(parse_check_authentication_response(
            "ns:http://specs.openid.net/auth/2.0\nis_valid:true\n"
        ));
        assert!(!parse_check_authentication_response("is_valid:true\n"));
        assert!(!parse_check_authentication_response(
            "ns:http://specs.openid.net/auth/2.0\nis_valid:false\n"
        ));
        assert!(!parse_check_authentication_response(
            "ns:http://specs.openid.net/auth/2.0\nis_valid:true\nis_valid:false\n"
        ));
    }

    #[test]
    fn openid_nonce_expiry_covers_positive_clock_skew() {
        let now = 1_750_000_000;
        // 2025-06-15T17:50:40Z is 240s ahead of 17:46:40Z (within 300s skew window)
        let skewed_marker = "2025-06-15T17:50:40Zskew";
        let marker_ts = parse_openid_nonce_timestamp(skewed_marker).unwrap();
        let expires_at = openid_nonce_expires_at(now, skewed_marker);
        assert!(expires_at > marker_ts + OPENID_NONCE_WINDOW_SECS);
    }

    #[test]
    fn extract_session_steam_id_from_multiple_cookies() {
        let now = 1_700_000_000;
        let secret = crate::config::generate_ephemeral_session_secret();
        let token = create_session_token("76561198012345678", &secret, now).expect("token");

        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            format!("other=abc; {SESSION_COOKIE_NAME}={token}; theme=dark")
                .parse()
                .unwrap(),
        );
        assert_eq!(
            extract_session_steam_id(&headers, &secret, now + 1).as_deref(),
            Some("76561198012345678")
        );
    }

    #[test]
    fn openid_state_cookie_path_handles_root_and_subpath() {
        assert_eq!(
            openid_state_cookie_path("http://localhost:5173"),
            "/api/auth/steam/callback"
        );
        assert_eq!(
            openid_state_cookie_path("https://example.com/treasure-hunter"),
            "/treasure-hunter/api/auth/steam/callback"
        );
        assert_eq!(
            openid_state_cookie_path("https://example.com/treasure-hunter/"),
            "/treasure-hunter/api/auth/steam/callback"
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
            build_steam_openid_login_url("https://vaporlocomotive.dev/treasure-hunter", TEST_STATE)
                .expect("subpath login url");
        let parsed = Url::parse(&subpath_url).unwrap();
        let params: HashMap<String, String> = parsed.query_pairs().into_owned().collect();
        assert_eq!(
            params.get("openid.realm").map(String::as_str),
            Some("https://vaporlocomotive.dev/")
        );
        assert_eq!(
            params.get("openid.return_to").map(String::as_str),
            Some(
                format!(
                    "https://vaporlocomotive.dev/treasure-hunter/api/auth/steam/callback?state={TEST_STATE}"
                )
                .as_str()
            )
        );

        assert!(build_steam_openid_login_url("not-a-url", TEST_STATE).is_err());
        assert!(build_steam_openid_login_url("data:text/plain,hello", TEST_STATE).is_err());
        assert!(build_steam_openid_login_url("file:///etc/passwd", TEST_STATE).is_err());
    }
}
