use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use tracing::{error, warn};

#[derive(Debug)]
pub enum AppError {
    BadRequest(String),
    Unauthorized(String),
    Forbidden(String),
    TooManyRequests(String),
    SteamApiKeyMissing,
    PrivateProfile,
    SteamUserNotFound(String),
    NotFound(String),
    SteamUpstream(String),
    Internal(String),
}

#[derive(Serialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Serialize)]
struct ErrorBody {
    code: &'static str,
    message: String,
}

/// Redact sensitive query parameters such as `key=...` or `api_key=...` before logging.
pub fn redact_sensitive_detail(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let matched_prefix = [
            "api_key=",
            "key=",
            "steam_backlog_session=",
            "steam_openid_state=",
            "session_secret=",
            "openid.sig=",
        ]
        .iter()
        .find(|prefix| {
            let len = prefix.len();
            if i + len > bytes.len() {
                return false;
            }
            let boundary_ok = i == 0
                || matches!(
                    bytes[i - 1],
                    b'?' | b'&' | b' ' | b';' | b',' | b'(' | b'"' | b'\''
                );
            boundary_ok && bytes[i..i + len].eq_ignore_ascii_case(prefix.as_bytes())
        });

        if let Some(prefix) = matched_prefix {
            out.push_str(&input[i..i + prefix.len()]);
            out.push_str("[REDACTED]");
            i += prefix.len();
            while i < bytes.len()
                && !matches!(
                    bytes[i],
                    b'&' | b' ' | b'\t' | b'\r' | b'\n' | b'"' | b'\'' | b')' | b'>' | b';' | b','
                )
            {
                i += 1;
            }
            continue;
        }

        let ch = input[i..].chars().next().expect("valid char boundary");
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Produce a URL-free, key-redacted summary of a `reqwest::Error` safe for server logs.
pub fn sanitize_reqwest_error(err: &reqwest::Error) -> String {
    let kind = if err.is_timeout() {
        "timeout"
    } else if err.is_connect() {
        "connect"
    } else if err.is_redirect() {
        "redirect_blocked"
    } else if err.is_decode() {
        "decode"
    } else if err.is_body() {
        "body"
    } else if err.is_status() {
        "http_status"
    } else {
        "request"
    };

    let status_part = err
        .status()
        .map(|s| format!(" status={}", s.as_u16()))
        .unwrap_or_default();

    let stripped = err.to_string();
    let without_url = stripped
        .split(" for url (")
        .next()
        .unwrap_or(stripped.as_str());
    format!(
        "{kind}{status_part}: {}",
        redact_sensitive_detail(without_url)
    )
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            AppError::BadRequest(_) => "BAD_REQUEST",
            AppError::Unauthorized(_) => "UNAUTHORIZED",
            AppError::Forbidden(_) => "FORBIDDEN",
            AppError::TooManyRequests(_) => "TOO_MANY_REQUESTS",
            AppError::SteamApiKeyMissing => "STEAM_API_KEY_MISSING",
            AppError::PrivateProfile => "PRIVATE_PROFILE",
            AppError::SteamUserNotFound(_) => "STEAM_USER_NOT_FOUND",
            AppError::NotFound(_) => "NOT_FOUND",
            AppError::SteamUpstream(_) => "STEAM_UPSTREAM_ERROR",
            AppError::Internal(_) => "INTERNAL_ERROR",
        }
    }

    pub fn status_code(&self) -> StatusCode {
        match self {
            AppError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AppError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            AppError::Forbidden(_) => StatusCode::FORBIDDEN,
            AppError::TooManyRequests(_) => StatusCode::TOO_MANY_REQUESTS,
            AppError::SteamApiKeyMissing => StatusCode::SERVICE_UNAVAILABLE,
            AppError::PrivateProfile => StatusCode::FORBIDDEN,
            AppError::SteamUserNotFound(_) | AppError::NotFound(_) => StatusCode::NOT_FOUND,
            AppError::SteamUpstream(_) => StatusCode::BAD_GATEWAY,
            AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn message(&self) -> String {
        match self {
            AppError::BadRequest(msg)
            | AppError::Unauthorized(msg)
            | AppError::Forbidden(msg)
            | AppError::TooManyRequests(msg)
            | AppError::SteamUserNotFound(msg)
            | AppError::NotFound(msg) => msg.clone(),
            AppError::SteamUpstream(_) => {
                "Steam 서비스와 통신하는 중 오류가 발생했습니다. 잠시 후 다시 시도해 주세요."
                    .to_string()
            }
            AppError::Internal(_) => {
                "서버 내부 오류가 발생했습니다. 잠시 후 다시 시도해 주세요.".to_string()
            }
            AppError::SteamApiKeyMissing => {
                "서버에 STEAM_API_KEY가 설정되어 있지 않습니다. 데모 라이브러리 모드를 사용하거나 backend/.env에 Steam Web API 키를 설정해 주세요.".to_string()
            }
            AppError::PrivateProfile => {
                "이 Steam 계정의 게임 라이브러리가 비공개 상태입니다. Steam에서 [프로필 수정 > 공개 설정 > 게임 세부 정보: 공개]로 변경한 뒤 다시 시도해 주세요.".to_string()
            }
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match &self {
            AppError::Internal(detail) => {
                error!(error = %redact_sensitive_detail(detail), "Internal server error");
            }
            AppError::SteamUpstream(detail) => {
                warn!(error = %redact_sensitive_detail(detail), "Steam upstream error");
            }
            _ => {}
        }
        let status = self.status_code();
        let code = self.code();
        let message = self.message();
        (
            status,
            Json(ErrorEnvelope {
                error: ErrorBody { code, message },
            }),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[test]
    fn redact_sensitive_detail_strips_steam_api_keys_and_cookies() {
        let leaked = "error sending request for url (https://api.steampowered.com/ISteamUser/ResolveVanityURL/v1/?key=SECRET_KEY_1234567890ABCDEF&vanityurl=gabe)";
        let redacted = redact_sensitive_detail(leaked);
        assert!(!redacted.contains("SECRET_KEY_1234567890ABCDEF"));
        assert!(redacted.contains("key=[REDACTED]&vanityurl=gabe"));

        let cookie_leaked = "Cookie: steam_backlog_session=abc.123.sig; steam_openid_state=state999; openid.sig=sigVal123==";
        let cookie_redacted = redact_sensitive_detail(cookie_leaked);
        assert!(!cookie_redacted.contains("abc.123.sig"));
        assert!(!cookie_redacted.contains("state999"));
        assert!(!cookie_redacted.contains("sigVal123=="));
        assert!(cookie_redacted.contains("steam_backlog_session=[REDACTED]"));
        assert!(cookie_redacted.contains("steam_openid_state=[REDACTED]"));
        assert!(cookie_redacted.contains("openid.sig=[REDACTED]"));
    }

    #[test]
    fn redact_sensitive_detail_handles_multibyte_utf8_without_panicking() {
        // Previously panicked on `&input[i..i + len]` when `i + len` landed inside a multi-byte Hangul char.
        let korean_only = "메타크리틱 캐시 조회 실패: Steam Store API 요청 실패 (상세 오류)";
        assert_eq!(redact_sensitive_detail(korean_only), korean_only);

        let korean_with_secret =
            "요청 실패: https://api.steampowered.com/?key=SECRET_KOREAN_123&lang=한국어";
        let redacted = redact_sensitive_detail(korean_with_secret);
        assert!(!redacted.contains("SECRET_KOREAN_123"));
        assert!(redacted.contains("key=[REDACTED]&lang=한국어"));
    }

    #[tokio::test]
    async fn internal_and_upstream_korean_errors_do_not_panic_in_into_response() {
        let subscriber = tracing_subscriber::fmt().with_test_writer().finish();
        let _guard = tracing::subscriber::set_default(subscriber);

        let internal = AppError::Internal("메타크리틱 캐시 조회 실패: sqlite busy".to_string());
        let resp = internal.into_response();
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let upstream =
            AppError::SteamUpstream("Steam Store API 요청 실패: key=TOPSECRET999".to_string());
        let resp = upstream.into_response();
        assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
    }

    #[tokio::test]
    async fn steam_upstream_and_internal_korean_errors_never_panic_or_leak_secrets() {
        let err = AppError::SteamUpstream(
            "Steam Store API 요청 실패: https://api.steampowered.com/?key=TOPSECRETKEY12345"
                .to_string(),
        );
        let resp = err.into_response();
        assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8(body.to_vec()).unwrap();
        assert!(!text.contains("TOPSECRETKEY12345"));
        assert!(!text.contains("api.steampowered.com"));
        assert!(text.contains("STEAM_UPSTREAM_ERROR"));

        let internal = AppError::Internal(
            "메타크리틱 캐시 조회 실패: session_secret=SUPERSECRET999".to_string(),
        );
        let internal_resp = internal.into_response();
        assert_eq!(internal_resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let internal_body = internal_resp
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes();
        let internal_text = String::from_utf8(internal_body.to_vec()).unwrap();
        assert!(!internal_text.contains("SUPERSECRET999"));
        assert!(internal_text.contains("INTERNAL_ERROR"));
    }
}
