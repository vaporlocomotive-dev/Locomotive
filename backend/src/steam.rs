use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracing::warn;
use url::Url;

use crate::auth::is_valid_steam_id64;
use crate::error::{sanitize_reqwest_error, AppError};
use crate::models::{BacklogCriteria, Platforms, PlayerProfile, PlaytimeBucket};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamReviewSummary {
    pub percent_positive: u8,
    pub review_count: u32,
    pub review_score_label: String,
}

const MAX_VANITY_RESPONSE_BYTES: usize = 256 * 1024;
const MAX_PLAYER_SUMMARY_RESPONSE_BYTES: usize = 256 * 1024;
const MAX_OWNED_GAMES_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
const MAX_APPDETAILS_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const MAX_STORE_BROWSE_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const MAX_RAW_DESCRIPTION_BYTES: usize = 16 * 1024;
const MAX_CLEAN_DESCRIPTION_CHARS: usize = 2_000;
const MAX_GENRES_COUNT: usize = 20;
const MAX_REVIEW_LABEL_CHARS: usize = 64;

const METACRITIC_ALLOWED_HOSTS: &[&str] =
    &["metacritic.com", "www.metacritic.com", ".metacritic.com"];
const STEAM_PROFILE_ALLOWED_HOSTS: &[&str] = &[
    "steamcommunity.com",
    "www.steamcommunity.com",
    "store.steampowered.com",
];
const STEAM_MEDIA_ALLOWED_HOSTS: &[&str] = &[
    "steamstatic.com",
    ".steamstatic.com",
    "steamcdn-a.akamaihd.net",
    "steamuserimages-a.akamaihd.net",
    "steamstore-a.akamaihd.net",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SteamIdentifier {
    SteamId64(String),
    VanityName(String),
}

#[derive(Debug, Clone, Deserialize)]
pub struct SteamOwnedGame {
    pub appid: u32,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub playtime_forever: u32,
    #[serde(default)]
    pub rtime_last_played: u64,
}

#[derive(Debug, Clone)]
pub struct FilteredGame {
    pub app_id: u32,
    pub name: String,
    pub playtime_forever: u32,
    pub last_played_at: Option<i64>,
    pub is_dormant_over_year: bool,
    pub bucket: PlaytimeBucket,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BacklogCounts {
    pub total_owned_games: usize,
    pub unplayed_count: usize,
    pub under_one_hour_count: usize,
    pub dormant_over_year_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreMetacriticFetch {
    Found {
        metacritic_score: Option<u8>,
        metacritic_url: Option<String>,
        genres: Vec<String>,
        release_date: Option<String>,
        short_description: Option<String>,
        is_free: Option<bool>,
        price_formatted: Option<String>,
        price_initial_formatted: Option<String>,
        price_final_cents: Option<i64>,
        discount_percent: Option<u8>,
        platforms: Option<Platforms>,
    },
    NotFound,
    RateLimited {
        retry_after_secs: u64,
    },
}

#[derive(Clone)]
pub struct SteamClient {
    http: reqwest::Client,
    api_key: Option<String>,
}

#[derive(Deserialize)]
struct VanityResponseEnvelope {
    response: VanityResponseBody,
}

#[derive(Deserialize)]
struct VanityResponseBody {
    success: u8,
    steamid: Option<String>,
}

#[derive(Deserialize)]
struct PlayerSummariesEnvelope {
    response: PlayerSummariesBody,
}

#[derive(Deserialize)]
struct PlayerSummariesBody {
    players: Vec<SteamPlayerSummary>,
}

#[derive(Deserialize)]
struct SteamPlayerSummary {
    steamid: String,
    personaname: String,
    avatarfull: String,
    profileurl: String,
}

#[derive(Deserialize)]
struct OwnedGamesEnvelope {
    response: OwnedGamesBody,
}

#[derive(Deserialize)]
struct OwnedGamesBody {
    game_count: Option<usize>,
    games: Option<Vec<SteamOwnedGame>>,
}

fn is_valid_vanity_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn parse_steam_input(raw: &str) -> Result<SteamIdentifier, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest(
            "Steam 프로필 URL, 커스텀 ID 또는 17자리 SteamID64를 입력해 주세요.".to_string(),
        ));
    }

    if is_valid_steam_id64(trimmed) {
        return Ok(SteamIdentifier::SteamId64(trimmed.to_string()));
    }

    let raw_bytes = trimmed.as_bytes();
    let has_http_scheme = raw_bytes
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"http://"))
        || raw_bytes
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"https://"));
    let looks_like_url = has_http_scheme
        || trimmed.to_ascii_lowercase().contains("steamcommunity.com")
        || trimmed.contains('/');

    if looks_like_url {
        let normalized = if has_http_scheme {
            trimmed.to_string()
        } else {
            format!("https://{trimmed}")
        };

        let parsed = Url::parse(&normalized).map_err(|_| {
            AppError::BadRequest("유효한 Steam 프로필 URL 형식이 아닙니다.".to_string())
        })?;

        let host = parsed.host_str().unwrap_or("");
        if host != "steamcommunity.com" && host != "www.steamcommunity.com" {
            return Err(AppError::BadRequest(
                "steamcommunity.com 도메인의 프로필 URL만 지원합니다.".to_string(),
            ));
        }

        let segments: Vec<&str> = parsed
            .path_segments()
            .map(|segs| segs.filter(|s| !s.is_empty()).collect())
            .unwrap_or_default();

        if segments.len() >= 2 && segments[0] == "profiles" {
            let id = segments[1];
            if is_valid_steam_id64(id) {
                return Ok(SteamIdentifier::SteamId64(id.to_string()));
            }
            return Err(AppError::BadRequest(
                "프로필 URL의 SteamID64는 17자리 숫자여야 합니다.".to_string(),
            ));
        }

        if segments.len() >= 2 && segments[0] == "id" {
            let vanity = segments[1];
            if is_valid_vanity_slug(vanity) {
                return Ok(SteamIdentifier::VanityName(vanity.to_string()));
            }
            return Err(AppError::BadRequest(
                "유효하지 않은 Steam 커스텀 URL ID입니다.".to_string(),
            ));
        }

        return Err(AppError::BadRequest(
            "Steam URL은 /id/<커스텀ID> 또는 /profiles/<SteamID64> 형식이어야 합니다.".to_string(),
        ));
    }

    if trimmed.len() >= 2 && is_valid_vanity_slug(trimmed) {
        return Ok(SteamIdentifier::VanityName(trimmed.to_string()));
    }

    Err(AppError::BadRequest(
        "유효한 SteamID64(17자리 숫자), 커스텀 ID 또는 Steam 프로필 URL을 입력해 주세요."
            .to_string(),
    ))
}

pub fn filter_backlog_games(
    owned: Vec<SteamOwnedGame>,
    now: i64,
    criteria: BacklogCriteria,
) -> (Vec<FilteredGame>, BacklogCounts) {
    let total_owned_games = owned.len();
    let dormant_secs = i64::from(criteria.dormant_days) * 86_400;
    let mut unplayed_count = 0usize;
    let mut under_one_hour_count = 0usize;
    let mut dormant_over_year_count = 0usize;
    let mut filtered = Vec::new();

    for game in owned {
        let last_played_at = if game.rtime_last_played > 0 {
            i64::try_from(game.rtime_last_played).ok()
        } else {
            None
        };

        // Games with playtime > 0 and rtime_last_played == 0 predate Valve's timestamp tracking (~2019).
        let is_dormant_over_year = game.playtime_forever > 0
            && match last_played_at {
                Some(ts) => now.saturating_sub(ts) >= dormant_secs,
                None => true,
            };

        if game.playtime_forever > criteria.max_playtime_mins && !is_dormant_over_year {
            continue;
        }

        let bucket = if game.playtime_forever == 0 {
            unplayed_count += 1;
            PlaytimeBucket::Unplayed
        } else if game.playtime_forever <= criteria.max_playtime_mins {
            under_one_hour_count += 1;
            PlaytimeBucket::UnderOneHour
        } else {
            PlaytimeBucket::DormantOverYear
        };

        if is_dormant_over_year {
            dormant_over_year_count += 1;
        }

        let name = game
            .name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("App {}", game.appid));

        filtered.push(FilteredGame {
            app_id: game.appid,
            name,
            playtime_forever: game.playtime_forever,
            last_played_at,
            is_dormant_over_year,
            bucket,
        });
    }

    filtered.sort_by(|a, b| {
        a.playtime_forever
            .cmp(&b.playtime_forever)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.app_id.cmp(&b.app_id))
    });

    (
        filtered,
        BacklogCounts {
            total_owned_games,
            unplayed_count,
            under_one_hour_count,
            dormant_over_year_count,
        },
    )
}

fn host_matches_allowlist(host: &str, allowed_hosts: &[&str]) -> bool {
    let lower = host.to_ascii_lowercase();
    if lower.is_empty() || lower.starts_with('.') || lower.ends_with('.') {
        return false;
    }
    allowed_hosts.iter().any(|allowed| {
        let norm = allowed.to_ascii_lowercase();
        if let Some(suffix) = norm.strip_prefix('.') {
            lower.len() > suffix.len() + 1 && lower.ends_with(&format!(".{suffix}"))
        } else {
            lower == norm
        }
    })
}

pub fn sanitize_upstream_url(
    raw: &str,
    allowed_hosts: &[&str],
    allow_http: bool,
) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    let scheme_ok = parsed.scheme() == "https" || (allow_http && parsed.scheme() == "http");
    if !scheme_ok
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    let host = parsed.host_str()?;
    if !host_matches_allowlist(host, allowed_hosts) {
        return None;
    }
    Some(parsed.to_string())
}

pub async fn read_response_bytes_limited(
    mut resp: reqwest::Response,
    max_bytes: usize,
    context: &str,
) -> Result<Vec<u8>, AppError> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            return Err(AppError::SteamUpstream(format!(
                "{context}: response content-length ({len}) exceeds limit ({max_bytes})"
            )));
        }
    }

    let initial_cap = resp
        .content_length()
        .and_then(|n| usize::try_from(n).ok())
        .map(|n| n.min(max_bytes).min(64 * 1024))
        .unwrap_or(0);
    let mut buf = Vec::with_capacity(initial_cap);

    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        AppError::SteamUpstream(format!(
            "{context}: response read failed ({})",
            sanitize_reqwest_error(&e)
        ))
    })? {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(AppError::SteamUpstream(format!(
                "{context}: response body exceeded limit ({max_bytes} bytes)"
            )));
        }
        buf.extend_from_slice(&chunk);
    }

    Ok(buf)
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn decode_numeric_entity(entity: &str) -> Option<char> {
    let body = entity.strip_prefix("&#")?.strip_suffix(';')?;
    let code = if let Some(hex_str) = body.strip_prefix('x').or_else(|| body.strip_prefix('X')) {
        u32::from_str_radix(hex_str, 16).ok()?
    } else {
        body.parse::<u32>().ok()?
    };
    char::from_u32(code)
}

fn replace_break_tags(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if lower[i..].starts_with("<br") {
            let window = truncate_utf8_bytes(&lower[i..], 32);
            if let Some(rel_end) = window.find('>') {
                let inside = lower[i + 3..i + rel_end].trim();
                if inside.is_empty() || inside == "/" {
                    out.push(' ');
                    i += rel_end + 1;
                    continue;
                }
            }
        }
        let ch = raw[i..].chars().next().expect("valid char boundary");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn strip_simple_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw.as_bytes()[i] == b'<' {
            if raw[i..].starts_with("<!--") {
                let window = truncate_utf8_bytes(&raw[i..], 1024);
                if let Some(rel_end) = window.find("-->") {
                    out.push(' ');
                    i += rel_end + 3;
                    continue;
                }
            }
            let next_byte = raw.as_bytes().get(i + 1).copied();
            let looks_like_tag = matches!(
                next_byte,
                Some(b'/') | Some(b'!') | Some(b'a'..=b'z') | Some(b'A'..=b'Z')
            );
            if looks_like_tag {
                let window = truncate_utf8_bytes(&raw[i..], 512);
                if let Some(rel_end) = window.find('>') {
                    out.push(' ');
                    i += rel_end + 1;
                    continue;
                }
            }
        }
        let ch = raw[i..].chars().next().expect("valid char boundary");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn decode_html_entities(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw.as_bytes()[i] == b'&' {
            let window = truncate_utf8_bytes(&raw[i..], 14);
            if let Some(rel_semi) = window.find(';') {
                if rel_semi <= 12 {
                    let entity = &raw[i..=i + rel_semi];
                    if entity.starts_with("&#") {
                        if let Some(ch) = decode_numeric_entity(entity) {
                            out.push(ch);
                            i += rel_semi + 1;
                            continue;
                        }
                    } else if let Some(replacement) = match entity {
                        "&quot;" => Some("\""),
                        "&apos;" => Some("'"),
                        "&lt;" => Some("<"),
                        "&gt;" => Some(">"),
                        "&nbsp;" => Some(" "),
                        "&rsquo;" => Some("’"),
                        "&lsquo;" => Some("‘"),
                        "&rdquo;" => Some("”"),
                        "&ldquo;" => Some("“"),
                        "&mdash;" => Some("—"),
                        "&ndash;" => Some("–"),
                        "&hellip;" => Some("…"),
                        "&trade;" => Some("™"),
                        "&reg;" => Some("®"),
                        "&copy;" => Some("©"),
                        _ => None,
                    } {
                        out.push_str(replacement);
                        i += rel_semi + 1;
                        continue;
                    }
                }
            }
        }
        let ch = raw[i..].chars().next().expect("valid char boundary");
        out.push(ch);
        i += ch.len_utf8();
    }
    out.replace("&amp;", "&")
}

pub fn clean_store_description(raw: &str) -> String {
    let bounded = truncate_utf8_bytes(raw, MAX_RAW_DESCRIPTION_BYTES);
    let with_breaks = replace_break_tags(bounded);
    let without_tags = strip_simple_html_tags(&with_breaks);
    let decoded = decode_html_entities(&without_tags);
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > MAX_CLEAN_DESCRIPTION_CHARS {
        collapsed
            .chars()
            .take(MAX_CLEAN_DESCRIPTION_CHARS)
            .collect()
    } else {
        collapsed
    }
}

pub fn parse_appdetails_response(
    app_id: u32,
    body: &str,
) -> Result<StoreMetacriticFetch, AppError> {
    let root: HashMap<String, Value> = serde_json::from_str(body).map_err(|e| {
        AppError::SteamUpstream(format!(
            "Steam Store appdetails 응답 파싱 실패 (app_id={app_id}): {e}"
        ))
    })?;

    let Some(entry) = root.get(&app_id.to_string()) else {
        return Ok(StoreMetacriticFetch::NotFound);
    };

    let success = entry
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !success {
        return Ok(StoreMetacriticFetch::NotFound);
    }

    let Some(data) = entry.get("data") else {
        return Ok(StoreMetacriticFetch::Found {
            metacritic_score: None,
            metacritic_url: None,
            genres: Vec::new(),
            release_date: None,
            short_description: None,
            is_free: None,
            price_formatted: None,
            price_initial_formatted: None,
            price_final_cents: None,
            discount_percent: None,
            platforms: None,
        });
    };

    // Steam returns `"data": []` when none of the filtered fields exist for an app.
    let Some(obj) = data.as_object() else {
        return Ok(StoreMetacriticFetch::Found {
            metacritic_score: None,
            metacritic_url: None,
            genres: Vec::new(),
            release_date: None,
            short_description: None,
            is_free: None,
            price_formatted: None,
            price_initial_formatted: None,
            price_final_cents: None,
            discount_percent: None,
            platforms: None,
        });
    };

    let metacritic_obj = obj.get("metacritic").and_then(Value::as_object);
    let metacritic_score = metacritic_obj
        .and_then(|mc| mc.get("score"))
        .and_then(Value::as_u64)
        .and_then(|s| u8::try_from(s).ok())
        .filter(|&s| s <= 100);
    let metacritic_url = metacritic_obj
        .and_then(|mc| mc.get("url"))
        .and_then(Value::as_str)
        .and_then(|s| sanitize_upstream_url(s, METACRITIC_ALLOWED_HOSTS, true));

    let genres = obj
        .get("genres")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("description").and_then(Value::as_str))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .take(MAX_GENRES_COUNT)
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();

    let release_date = obj
        .get("release_date")
        .and_then(Value::as_object)
        .and_then(|rd| rd.get("date"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let short_description = obj
        .get("short_description")
        .and_then(Value::as_str)
        .map(clean_store_description)
        .filter(|s| !s.is_empty());

    let is_free = obj.get("is_free").and_then(Value::as_bool);

    let (price_formatted, price_initial_formatted, price_final_cents, discount_percent) =
        if let Some(po) = obj.get("price_overview").and_then(Value::as_object) {
            let final_formatted = po
                .get("final_formatted")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let initial_formatted = po
                .get("initial_formatted")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let final_cents = po.get("final").and_then(Value::as_i64);
            let discount = po
                .get("discount_percent")
                .and_then(Value::as_u64)
                .and_then(|d| u8::try_from(d).ok())
                .filter(|&d| d <= 100);
            (final_formatted, initial_formatted, final_cents, discount)
        } else if is_free == Some(true) {
            (Some("무료".to_string()), None, Some(0), Some(0))
        } else {
            (None, None, None, None)
        };

    let platforms = obj
        .get("platforms")
        .and_then(Value::as_object)
        .map(|p| Platforms {
            windows: p.get("windows").and_then(Value::as_bool).unwrap_or(false),
            mac: p.get("mac").and_then(Value::as_bool).unwrap_or(false),
            linux: p.get("linux").and_then(Value::as_bool).unwrap_or(false),
        });

    Ok(StoreMetacriticFetch::Found {
        metacritic_score,
        metacritic_url,
        genres,
        release_date,
        short_description,
        is_free,
        price_formatted,
        price_initial_formatted,
        price_final_cents,
        discount_percent,
        platforms,
    })
}

pub fn parse_store_browse_reviews(body: &str) -> HashMap<u32, SteamReviewSummary> {
    let mut result = HashMap::new();
    let Ok(root) = serde_json::from_str::<Value>(body) else {
        return result;
    };

    let Some(items) = root
        .get("response")
        .and_then(|r| r.get("store_items"))
        .and_then(Value::as_array)
    else {
        return result;
    };

    for item in items {
        let Some(app_id) = item
            .get("appid")
            .and_then(Value::as_u64)
            .and_then(|id| u32::try_from(id).ok())
        else {
            continue;
        };

        let Some(summary) = item
            .get("reviews")
            .and_then(|r| r.get("summary_filtered"))
            .and_then(Value::as_object)
        else {
            continue;
        };

        let review_count = summary
            .get("review_count")
            .and_then(Value::as_u64)
            .and_then(|c| u32::try_from(c).ok())
            .unwrap_or(0);
        let percent_positive = summary
            .get("percent_positive")
            .and_then(Value::as_u64)
            .and_then(|p| u8::try_from(p).ok())
            .filter(|&p| p <= 100);
        let review_score_label = summary
            .get("review_score_label")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(MAX_REVIEW_LABEL_CHARS).collect::<String>());

        if review_count > 0 {
            if let (Some(percent_positive), Some(review_score_label)) =
                (percent_positive, review_score_label)
            {
                result.insert(
                    app_id,
                    SteamReviewSummary {
                        percent_positive,
                        review_count,
                        review_score_label,
                    },
                );
            }
        }
    }

    result
}

pub fn header_image_url(app_id: u32) -> String {
    format!(
        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"
    )
}

pub fn store_url(app_id: u32) -> String {
    format!("https://store.steampowered.com/app/{app_id}")
}

pub fn launch_url(app_id: u32) -> String {
    format!("steam://run/{app_id}")
}

impl SteamClient {
    pub fn new(api_key: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("steam-backlog-metacritic/0.1 (+https://store.steampowered.com)")
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()
            .expect("build reqwest client");
        Self { http, api_key }
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub fn has_api_key(&self) -> bool {
        self.api_key.is_some()
    }

    fn require_api_key(&self) -> Result<&str, AppError> {
        self.api_key.as_deref().ok_or(AppError::SteamApiKeyMissing)
    }

    pub async fn resolve_steam_id(&self, raw_input: &str) -> Result<String, AppError> {
        match parse_steam_input(raw_input)? {
            SteamIdentifier::SteamId64(id) => Ok(id),
            SteamIdentifier::VanityName(vanity) => {
                let api_key = self.require_api_key()?;
                let mut url =
                    Url::parse("https://api.steampowered.com/ISteamUser/ResolveVanityURL/v1/")
                        .map_err(|e| AppError::Internal(format!("URL 생성 오류: {e}")))?;
                url.query_pairs_mut()
                    .append_pair("key", api_key)
                    .append_pair("vanityurl", &vanity);

                let resp = self.http.get(url).send().await.map_err(|e| {
                    AppError::SteamUpstream(format!(
                        "Steam ResolveVanityURL request failed: {}",
                        sanitize_reqwest_error(&e)
                    ))
                })?;

                if !resp.status().is_success() {
                    return Err(AppError::SteamUpstream(format!(
                        "Steam ResolveVanityURL HTTP error ({})",
                        resp.status()
                    )));
                }

                let bytes = read_response_bytes_limited(
                    resp,
                    MAX_VANITY_RESPONSE_BYTES,
                    "Steam ResolveVanityURL",
                )
                .await?;
                let envelope: VanityResponseEnvelope =
                    serde_json::from_slice(&bytes).map_err(|e| {
                        AppError::SteamUpstream(format!(
                            "Steam ResolveVanityURL JSON parse failed: {e}"
                        ))
                    })?;

                if envelope.response.success != 1 {
                    return Err(AppError::SteamUserNotFound(format!(
                        "'{vanity}'에 해당하는 Steam 계정을 찾을 수 없습니다."
                    )));
                }

                let steam_id = envelope.response.steamid.ok_or_else(|| {
                    AppError::SteamUserNotFound(format!(
                        "'{vanity}'의 SteamID64를 확인할 수 없습니다."
                    ))
                })?;
                if !is_valid_steam_id64(&steam_id) {
                    return Err(AppError::SteamUpstream(
                        "Steam ResolveVanityURL returned invalid steamid".to_string(),
                    ));
                }
                Ok(steam_id)
            }
        }
    }

    pub async fn get_player_summary(&self, steam_id: &str) -> Result<PlayerProfile, AppError> {
        let api_key = self.require_api_key()?;
        let mut url = Url::parse("https://api.steampowered.com/ISteamUser/GetPlayerSummaries/v2/")
            .map_err(|e| AppError::Internal(format!("URL 생성 오류: {e}")))?;
        url.query_pairs_mut()
            .append_pair("key", api_key)
            .append_pair("steamids", steam_id);

        let resp = self.http.get(url).send().await.map_err(|e| {
            AppError::SteamUpstream(format!(
                "Steam GetPlayerSummaries request failed: {}",
                sanitize_reqwest_error(&e)
            ))
        })?;

        if !resp.status().is_success() {
            return Err(AppError::SteamUpstream(format!(
                "Steam GetPlayerSummaries HTTP error ({})",
                resp.status()
            )));
        }

        let bytes = read_response_bytes_limited(
            resp,
            MAX_PLAYER_SUMMARY_RESPONSE_BYTES,
            "Steam GetPlayerSummaries",
        )
        .await?;
        let envelope: PlayerSummariesEnvelope = serde_json::from_slice(&bytes).map_err(|e| {
            AppError::SteamUpstream(format!("Steam GetPlayerSummaries JSON parse failed: {e}"))
        })?;

        let player = envelope
            .response
            .players
            .into_iter()
            .next()
            .ok_or_else(|| {
                AppError::SteamUserNotFound(format!(
                    "SteamID '{steam_id}' 계정을 찾을 수 없습니다."
                ))
            })?;

        let safe_avatar_url =
            sanitize_upstream_url(&player.avatarfull, STEAM_MEDIA_ALLOWED_HOSTS, false)
                .unwrap_or_default();
        let safe_profile_url =
            sanitize_upstream_url(&player.profileurl, STEAM_PROFILE_ALLOWED_HOSTS, false)
                .unwrap_or_else(|| {
                    format!("https://steamcommunity.com/profiles/{}", player.steamid)
                });

        Ok(PlayerProfile {
            steam_id: player.steamid,
            persona_name: player.personaname,
            avatar_url: safe_avatar_url,
            profile_url: safe_profile_url,
            is_demo: false,
        })
    }

    pub async fn get_owned_games(&self, steam_id: &str) -> Result<Vec<SteamOwnedGame>, AppError> {
        let api_key = self.require_api_key()?;
        let mut url = Url::parse("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/")
            .map_err(|e| AppError::Internal(format!("URL 생성 오류: {e}")))?;
        url.query_pairs_mut()
            .append_pair("key", api_key)
            .append_pair("steamid", steam_id)
            .append_pair("include_appinfo", "true")
            .append_pair("include_played_free_games", "true")
            .append_pair("format", "json");

        let resp = self.http.get(url).send().await.map_err(|e| {
            AppError::SteamUpstream(format!(
                "Steam GetOwnedGames request failed: {}",
                sanitize_reqwest_error(&e)
            ))
        })?;

        if !resp.status().is_success() {
            return Err(AppError::SteamUpstream(format!(
                "Steam GetOwnedGames HTTP error ({})",
                resp.status()
            )));
        }

        let bytes = read_response_bytes_limited(
            resp,
            MAX_OWNED_GAMES_RESPONSE_BYTES,
            "Steam GetOwnedGames",
        )
        .await?;
        let envelope: OwnedGamesEnvelope = serde_json::from_slice(&bytes).map_err(|e| {
            AppError::SteamUpstream(format!("Steam GetOwnedGames JSON parse failed: {e}"))
        })?;

        // When "Game details" is private, Steam returns HTTP 200 with `{ "response": {} }`.
        if envelope.response.game_count.is_none() && envelope.response.games.is_none() {
            return Err(AppError::PrivateProfile);
        }

        Ok(envelope.response.games.unwrap_or_default())
    }

    pub async fn fetch_app_metacritic(
        &self,
        app_id: u32,
    ) -> Result<StoreMetacriticFetch, AppError> {
        let mut url = Url::parse("https://store.steampowered.com/api/appdetails")
            .map_err(|e| AppError::Internal(format!("URL 생성 오류: {e}")))?;
        url.query_pairs_mut()
            .append_pair("appids", &app_id.to_string())
            .append_pair(
                "filters",
                "basic,price_overview,metacritic,genres,release_date,platforms",
            )
            .append_pair("cc", "kr")
            .append_pair("l", "korean");

        let resp = self.http.get(url.clone()).send().await.map_err(|e| {
            AppError::SteamUpstream(format!(
                "Steam Store API 요청 실패: {}",
                sanitize_reqwest_error(&e)
            ))
        })?;

        if resp.status().as_u16() == 429 {
            let retry_after_secs = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(10);
            return Ok(StoreMetacriticFetch::RateLimited { retry_after_secs });
        }

        // Transient 5xx from the Store: wait a second, then retry once.
        let resp = if resp.status().is_server_error() {
            tokio::time::sleep(Duration::from_secs(1)).await;
            self.http.get(url).send().await.map_err(|e| {
                AppError::SteamUpstream(format!(
                    "Steam Store API 재시도 실패: {}",
                    sanitize_reqwest_error(&e)
                ))
            })?
        } else {
            resp
        };

        if !resp.status().is_success() {
            return Err(AppError::SteamUpstream(format!(
                "Steam Store API HTTP error ({})",
                resp.status()
            )));
        }

        let bytes =
            read_response_bytes_limited(resp, MAX_APPDETAILS_RESPONSE_BYTES, "Steam Store API")
                .await?;
        let body = String::from_utf8(bytes).map_err(|e| {
            AppError::SteamUpstream(format!("Steam Store API invalid UTF-8 response: {e}"))
        })?;

        parse_appdetails_response(app_id, &body)
    }

    pub async fn fetch_steam_reviews_batch(
        &self,
        app_ids: &[u32],
    ) -> HashMap<u32, SteamReviewSummary> {
        let mut combined = HashMap::new();
        if app_ids.is_empty() {
            return combined;
        }

        #[derive(Serialize)]
        struct BrowseInput<'a> {
            ids: Vec<BrowseId>,
            context: BrowseContext<'a>,
            data_request: BrowseDataRequest,
        }
        #[derive(Serialize)]
        struct BrowseId {
            appid: u32,
        }
        #[derive(Serialize)]
        struct BrowseContext<'a> {
            country_code: &'a str,
            language: &'a str,
        }
        #[derive(Serialize)]
        struct BrowseDataRequest {
            include_reviews: bool,
        }

        for chunk in app_ids.chunks(50) {
            let payload = BrowseInput {
                ids: chunk.iter().map(|&appid| BrowseId { appid }).collect(),
                context: BrowseContext {
                    country_code: "KR",
                    language: "koreana",
                },
                data_request: BrowseDataRequest {
                    include_reviews: true,
                },
            };
            let Ok(input_json) = serde_json::to_string(&payload) else {
                continue;
            };
            let Ok(mut url) =
                Url::parse("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/")
            else {
                continue;
            };
            url.query_pairs_mut().append_pair("input_json", &input_json);

            match self.http.get(url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    match read_response_bytes_limited(
                        resp,
                        MAX_STORE_BROWSE_RESPONSE_BYTES,
                        "Steam StoreBrowseService",
                    )
                    .await
                    {
                        Ok(bytes) => match String::from_utf8(bytes) {
                            Ok(body) => combined.extend(parse_store_browse_reviews(&body)),
                            Err(err) => {
                                warn!("IStoreBrowseService returned non-UTF-8 response: {err}");
                            }
                        },
                        Err(err) => {
                            warn!("IStoreBrowseService response rejected: {:?}", err.code());
                        }
                    }
                }
                Ok(resp) => {
                    warn!(
                        status = %resp.status(),
                        "IStoreBrowseService batch review lookup returned non-200 status"
                    );
                }
                Err(err) => {
                    warn!(
                        error = %sanitize_reqwest_error(&err),
                        "IStoreBrowseService batch review lookup failed"
                    );
                }
            }
        }

        combined
    }
}

pub fn demo_player_profile() -> PlayerProfile {
    PlayerProfile {
        steam_id: "76561198000000000".to_string(),
        persona_name: "Demo Backlog Explorer".to_string(),
        avatar_url: "https://avatars.fastly.steamstatic.com/fef49e7fa7e1997310d705b2a6158ff8dc1cdfeb_full.jpg".to_string(),
        profile_url: "https://store.steampowered.com/".to_string(),
        is_demo: true,
    }
}

pub fn demo_owned_games(now: i64) -> Vec<SteamOwnedGame> {
    let days_ago =
        |days: i64| -> u64 { u64::try_from(now.saturating_sub(days * 86_400)).unwrap_or(0) };

    let entries: &[(u32, &str, u32, u64)] = &[
        // 12 unplayed games (0 min)
        (620, "Portal 2", 0, 0),
        (1245620, "ELDEN RING", 0, 0),
        (1145360, "Hades", 0, 0),
        (367520, "Hollow Knight", 0, 0),
        (632470, "Disco Elysium - The Final Cut", 0, 0),
        (1086940, "Baldur's Gate 3", 0, 0),
        (646570, "Slay the Spire", 0, 0),
        (504230, "Celeste", 0, 0),
        (413150, "Stardew Valley", 0, 0),
        (1091500, "Cyberpunk 2077", 0, 0),
        (753640, "Outer Wilds", 0, 0),
        (2923300, "Banana", 0, 0),
        // 8 games under 1 hour (5 played recently, 3 played >= 1 year ago)
        (427520, "Factorio", 12, days_ago(14)),
        (870780, "Control Ultimate Edition", 18, days_ago(45)),
        (814380, "Sekiro™: Shadows Die Twice", 25, days_ago(95)),
        (264710, "Subnautica", 34, days_ago(150)),
        (1868140, "DAVE THE DIVER", 41, days_ago(21)),
        (1092790, "Inscryption", 47, days_ago(475)),
        (881100, "Noita", 52, days_ago(640)),
        (1794680, "Vampire Survivors", 58, days_ago(900)),
        // 3 games over 1 hour that have been dormant >= 1 year (included!)
        (292030, "The Witcher 3: Wild Hunt", 620, days_ago(810)),
        (400, "Portal", 140, days_ago(1280)),
        (250900, "The Binding of Isaac: Rebirth", 310, 0),
        // 2 recently played games over 1 hour (excluded)
        (730, "Counter-Strike 2", 4200, days_ago(3)),
        (570, "Dota 2", 1850, days_ago(15)),
    ];

    entries
        .iter()
        .map(
            |&(appid, name, playtime_forever, rtime_last_played)| SteamOwnedGame {
                appid,
                name: Some(name.to_string()),
                playtime_forever,
                rtime_last_played,
            },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_steam_input_variants() {
        assert_eq!(
            parse_steam_input("76561198012345678").expect("steamid64"),
            SteamIdentifier::SteamId64("76561198012345678".to_string())
        );
        assert_eq!(
            parse_steam_input("https://steamcommunity.com/profiles/76561198012345678/")
                .expect("profiles url"),
            SteamIdentifier::SteamId64("76561198012345678".to_string())
        );
        assert_eq!(
            parse_steam_input("HTTPS://steamcommunity.com/profiles/76561198012345678/")
                .expect("uppercase scheme profiles url"),
            SteamIdentifier::SteamId64("76561198012345678".to_string())
        );
        assert_eq!(
            parse_steam_input("HTTP://STEAMCOMMUNITY.COM/id/gabelogannewell")
                .expect("uppercase scheme and host vanity url"),
            SteamIdentifier::VanityName("gabelogannewell".to_string())
        );
        assert_eq!(
            parse_steam_input("steamcommunity.com/id/gabelogannewell").expect("id url no scheme"),
            SteamIdentifier::VanityName("gabelogannewell".to_string())
        );
        assert_eq!(
            parse_steam_input("my_custom-id").expect("bare vanity"),
            SteamIdentifier::VanityName("my_custom-id".to_string())
        );
        assert!(parse_steam_input("").is_err());
        assert!(parse_steam_input("https://example.com/id/someone").is_err());
        assert!(parse_steam_input("https://steamcommunity.com/profiles/12345").is_err());
    }

    #[test]
    fn filter_backlog_games_boundaries() {
        let now = 1_750_000_000i64;
        let recent = u64::try_from(now - 364 * 86_400).unwrap();
        let exact_one_year = u64::try_from(now - 365 * 86_400).unwrap();
        let very_old = u64::try_from(now - 500 * 86_400).unwrap();

        let games = vec![
            SteamOwnedGame {
                appid: 1,
                name: Some("Zero Min".to_string()),
                playtime_forever: 0,
                rtime_last_played: 0,
            },
            SteamOwnedGame {
                appid: 2,
                name: Some("One Min Recent".to_string()),
                playtime_forever: 1,
                rtime_last_played: recent,
            },
            SteamOwnedGame {
                appid: 3,
                name: Some("Sixty Min Recent".to_string()),
                playtime_forever: 60,
                rtime_last_played: recent,
            },
            SteamOwnedGame {
                appid: 4,
                name: Some("Thirty Min Dormant".to_string()),
                playtime_forever: 30,
                rtime_last_played: very_old,
            },
            SteamOwnedGame {
                appid: 5,
                name: Some("Sixty One Min Recent Excluded".to_string()),
                playtime_forever: 61,
                rtime_last_played: recent,
            },
            SteamOwnedGame {
                appid: 6,
                name: Some("Sixty One Min Exact Year".to_string()),
                playtime_forever: 61,
                rtime_last_played: exact_one_year,
            },
            SteamOwnedGame {
                appid: 7,
                name: Some("Legacy No Timestamp".to_string()),
                playtime_forever: 300,
                rtime_last_played: 0,
            },
        ];

        let (filtered, counts) =
            filter_backlog_games(games.clone(), now, BacklogCriteria::default());
        assert_eq!(counts.total_owned_games, 7);
        assert_eq!(counts.unplayed_count, 1);
        assert_eq!(counts.under_one_hour_count, 3);
        assert_eq!(counts.dormant_over_year_count, 3);
        assert_eq!(filtered.len(), 6);

        let by_id: HashMap<u32, FilteredGame> =
            filtered.into_iter().map(|g| (g.app_id, g)).collect();

        assert_eq!(by_id[&1].bucket, PlaytimeBucket::Unplayed);
        assert!(!by_id[&1].is_dormant_over_year);

        assert_eq!(by_id[&2].bucket, PlaytimeBucket::UnderOneHour);
        assert!(!by_id[&2].is_dormant_over_year);

        assert_eq!(by_id[&3].bucket, PlaytimeBucket::UnderOneHour);
        assert!(!by_id[&3].is_dormant_over_year);

        assert_eq!(by_id[&4].bucket, PlaytimeBucket::UnderOneHour);
        assert!(by_id[&4].is_dormant_over_year);

        assert!(!by_id.contains_key(&5));

        assert_eq!(by_id[&6].bucket, PlaytimeBucket::DormantOverYear);
        assert!(by_id[&6].is_dormant_over_year);

        assert_eq!(by_id[&7].bucket, PlaytimeBucket::DormantOverYear);
        assert!(by_id[&7].is_dormant_over_year);
        assert_eq!(by_id[&7].last_played_at, None);

        // Custom criteria: 120m max playtime, 180d dormant
        let custom = BacklogCriteria {
            max_playtime_mins: 120,
            dormant_days: 180,
        };
        let (custom_filtered, custom_counts) = filter_backlog_games(games, now, custom);
        assert_eq!(custom_counts.unplayed_count, 1);
        assert_eq!(custom_counts.under_one_hour_count, 5);
        assert_eq!(custom_counts.dormant_over_year_count, 6);
        assert_eq!(custom_filtered.len(), 7);
    }

    #[test]
    fn parse_appdetails_response_shapes() {
        let with_score_and_discount = r#"{
            "620": {
                "success": true,
                "data": {
                    "is_free": false,
                    "short_description": "&#39;지속적 실험 계획&#39;은 &quot;협동&quot; &amp; 퍼즐을 지원합니다!",
                    "price_overview": {
                        "currency": "KRW",
                        "initial": 1100000,
                        "final": 220000,
                        "discount_percent": 80,
                        "initial_formatted": "₩ 11,000",
                        "final_formatted": "₩ 2,200"
                    },
                    "platforms": {"windows": true, "mac": false, "linux": true},
                    "metacritic": {"score": 95, "url": "https://www.metacritic.com/game/pc/portal-2"},
                    "genres": [{"id": "1", "description": "액션"}, {"id": "25", "description": "어드벤처"}],
                    "release_date": {"coming_soon": false, "date": "2011년 4월 18일"}
                }
            }
        }"#;
        assert_eq!(
            parse_appdetails_response(620, with_score_and_discount).expect("parse score"),
            StoreMetacriticFetch::Found {
                metacritic_score: Some(95),
                metacritic_url: Some("https://www.metacritic.com/game/pc/portal-2".to_string()),
                genres: vec!["액션".to_string(), "어드벤처".to_string()],
                release_date: Some("2011년 4월 18일".to_string()),
                short_description: Some(
                    "'지속적 실험 계획'은 \"협동\" & 퍼즐을 지원합니다!".to_string()
                ),
                is_free: Some(false),
                price_formatted: Some("₩ 2,200".to_string()),
                price_initial_formatted: Some("₩ 11,000".to_string()),
                price_final_cents: Some(220_000),
                discount_percent: Some(80),
                platforms: Some(Platforms {
                    windows: true,
                    mac: false,
                    linux: true,
                }),
            }
        );

        let empty_data_array = r#"{"2923300":{"success":true,"data":[]}}"#;
        assert_eq!(
            parse_appdetails_response(2923300, empty_data_array).expect("parse empty array"),
            StoreMetacriticFetch::Found {
                metacritic_score: None,
                metacritic_url: None,
                genres: vec![],
                release_date: None,
                short_description: None,
                is_free: None,
                price_formatted: None,
                price_initial_formatted: None,
                price_final_cents: None,
                discount_percent: None,
                platforms: None,
            }
        );

        let free_without_score = r#"{
            "2923300": {
                "success": true,
                "data": {
                    "is_free": true,
                    "short_description": "Banana is a clicker Game.",
                    "genres": [{"id": "23", "description": "인디"}],
                    "release_date": {"coming_soon": false, "date": "2024년 4월 23일"}
                }
            }
        }"#;
        assert_eq!(
            parse_appdetails_response(2923300, free_without_score).expect("parse free"),
            StoreMetacriticFetch::Found {
                metacritic_score: None,
                metacritic_url: None,
                genres: vec!["인디".to_string()],
                release_date: Some("2024년 4월 23일".to_string()),
                short_description: Some("Banana is a clicker Game.".to_string()),
                is_free: Some(true),
                price_formatted: Some("무료".to_string()),
                price_initial_formatted: None,
                price_final_cents: Some(0),
                discount_percent: Some(0),
                platforms: None,
            }
        );

        let not_found = r#"{"9999999":{"success":false}}"#;
        assert_eq!(
            parse_appdetails_response(9999999, not_found).expect("parse not found"),
            StoreMetacriticFetch::NotFound
        );

        let out_of_range = r#"{
            "620": {
                "success": true,
                "data": {
                    "metacritic": {"score": 150, "url": "https://www.metacritic.com/game/pc/portal-2"},
                    "price_overview": {
                        "discount_percent": 150,
                        "final": 1000,
                        "final_formatted": "₩ 10"
                    }
                }
            }
        }"#;
        match parse_appdetails_response(620, out_of_range).expect("parse out of range") {
            StoreMetacriticFetch::Found {
                metacritic_score,
                discount_percent,
                ..
            } => {
                assert_eq!(metacritic_score, None);
                assert_eq!(discount_percent, None);
            }
            other => panic!("unexpected result: {other:?}"),
        }

        let boundary_100 = r#"{
            "620": {
                "success": true,
                "data": {
                    "metacritic": {"score": 100, "url": "https://www.metacritic.com/game/pc/portal-2"},
                    "price_overview": {
                        "discount_percent": 100,
                        "final": 0,
                        "final_formatted": "₩ 0"
                    }
                }
            }
        }"#;
        match parse_appdetails_response(620, boundary_100).expect("parse boundary 100") {
            StoreMetacriticFetch::Found {
                metacritic_score,
                discount_percent,
                ..
            } => {
                assert_eq!(metacritic_score, Some(100));
                assert_eq!(discount_percent, Some(100));
            }
            other => panic!("unexpected result: {other:?}"),
        }

        let boundary_101 = r#"{
            "620": {
                "success": true,
                "data": {
                    "metacritic": {"score": 101, "url": "https://www.metacritic.com/game/pc/portal-2"},
                    "price_overview": {
                        "discount_percent": 101,
                        "final": 1000,
                        "final_formatted": "₩ 10"
                    }
                }
            }
        }"#;
        match parse_appdetails_response(620, boundary_101).expect("parse boundary 101") {
            StoreMetacriticFetch::Found {
                metacritic_score,
                discount_percent,
                ..
            } => {
                assert_eq!(metacritic_score, None);
                assert_eq!(discount_percent, None);
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn parse_store_browse_reviews_extracts_korean_labels() {
        let body = r#"{
            "response": {
                "store_items": [
                    {
                        "appid": 620,
                        "reviews": {
                            "summary_filtered": {
                                "review_count": 394119,
                                "percent_positive": 98,
                                "review_score_label": "압도적으로 긍정적"
                            }
                        }
                    },
                    {
                        "appid": 999,
                        "reviews": {
                            "summary_filtered": {
                                "review_count": 0,
                                "percent_positive": 0,
                                "review_score_label": ""
                            }
                        }
                    }
                ]
            }
        }"#;
        let parsed = parse_store_browse_reviews(body);
        assert_eq!(parsed.len(), 1);
        assert_eq!(
            parsed.get(&620),
            Some(&SteamReviewSummary {
                percent_positive: 98,
                review_count: 394119,
                review_score_label: "압도적으로 긍정적".to_string(),
            })
        );
        assert!(!parsed.contains_key(&999));

        // Reject out-of-range review percentages (> 100)
        let invalid_pct = r#"{
            "response": {
                "store_items": [
                    {
                        "appid": 777,
                        "reviews": {
                            "summary_filtered": {
                                "review_count": 100,
                                "percent_positive": 150,
                                "review_score_label": "Invalid"
                            }
                        }
                    }
                ]
            }
        }"#;
        assert!(parse_store_browse_reviews(invalid_pct).is_empty());
    }

    #[test]
    fn clean_store_description_handles_tags_and_entities() {
        let raw = "<p>First line<br/>Second <b>bold</b> <!-- hidden --> &amp; &#x27;hex&#x27; &#8217;quote&rsquo;&hellip; x < y</p>";
        assert_eq!(
            clean_store_description(raw),
            "First line Second bold & 'hex' ’quote’… x < y"
        );

        // Pathological unclosed tags/entities stay bounded and finish quickly
        let pathological = format!("{}ok", "<a".repeat(20_000));
        let cleaned = clean_store_description(&pathological);
        assert!(cleaned.chars().count() <= MAX_CLEAN_DESCRIPTION_CHARS);
    }

    #[test]
    fn sanitize_upstream_url_blocks_xss_and_spoofed_hosts() {
        assert_eq!(
            sanitize_upstream_url(
                "https://www.metacritic.com/game/pc/portal-2",
                METACRITIC_ALLOWED_HOSTS,
                true
            )
            .as_deref(),
            Some("https://www.metacritic.com/game/pc/portal-2")
        );
        assert_eq!(
            sanitize_upstream_url("javascript:alert(1)", METACRITIC_ALLOWED_HOSTS, true),
            None
        );
        assert_eq!(
            sanitize_upstream_url(
                "https://metacritic.com.evil.com/game",
                METACRITIC_ALLOWED_HOSTS,
                true
            ),
            None
        );
        assert_eq!(
            sanitize_upstream_url(
                "https://user:pass@www.metacritic.com/game",
                METACRITIC_ALLOWED_HOSTS,
                true
            ),
            None
        );
        // Reject leading-dot host and non-default ports
        assert_eq!(
            sanitize_upstream_url(
                "https://.metacritic.com/game",
                METACRITIC_ALLOWED_HOSTS,
                true
            ),
            None
        );
        assert_eq!(
            sanitize_upstream_url(
                "https://www.metacritic.com:8443/game",
                METACRITIC_ALLOWED_HOSTS,
                true
            ),
            None
        );
        // Allow Valve's Steam Akamai hosts, reject arbitrary multi-tenant akamaihd.net subdomains
        assert_eq!(
            sanitize_upstream_url(
                "https://steamcdn-a.akamaihd.net/steamcommunity/public/images/avatars/ab/test.jpg",
                STEAM_MEDIA_ALLOWED_HOSTS,
                false
            )
            .as_deref(),
            Some(
                "https://steamcdn-a.akamaihd.net/steamcommunity/public/images/avatars/ab/test.jpg"
            )
        );
        assert_eq!(
            sanitize_upstream_url(
                "https://attacker.akamaihd.net/pixel.png",
                STEAM_MEDIA_ALLOWED_HOSTS,
                false
            ),
            None
        );
        assert_eq!(
            sanitize_upstream_url(
                "https://akamaihd.net/pixel.png",
                STEAM_MEDIA_ALLOWED_HOSTS,
                false
            ),
            None
        );

        let malicious_appdetails = r#"{
            "620": {
                "success": true,
                "data": {
                    "metacritic": {"score": 95, "url": "javascript:alert(1)"}
                }
            }
        }"#;
        match parse_appdetails_response(620, malicious_appdetails).unwrap() {
            StoreMetacriticFetch::Found { metacritic_url, .. } => {
                assert_eq!(metacritic_url, None);
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[tokio::test]
    async fn response_size_limit_rejects_oversized_bodies_and_accepts_bounded_bodies() {
        let ok_http = axum::http::Response::builder()
            .status(200)
            .header("content-length", "5")
            .body("hello")
            .unwrap();
        let ok_bytes = read_response_bytes_limited(reqwest::Response::from(ok_http), 16, "test")
            .await
            .unwrap();
        assert_eq!(ok_bytes, b"hello");

        let large_with_header = axum::http::Response::builder()
            .status(200)
            .header("content-length", "1024")
            .body("x".repeat(1024))
            .unwrap();
        let err = read_response_bytes_limited(
            reqwest::Response::from(large_with_header),
            512,
            "test-header",
        )
        .await
        .unwrap_err();
        assert_eq!(err.code(), "STEAM_UPSTREAM_ERROR");

        // Without content-length header, streaming chunk check still enforces cap
        let large_chunked = axum::http::Response::builder()
            .status(200)
            .body("y".repeat(1024))
            .unwrap();
        let err =
            read_response_bytes_limited(reqwest::Response::from(large_chunked), 512, "test-stream")
                .await
                .unwrap_err();
        assert_eq!(err.code(), "STEAM_UPSTREAM_ERROR");
    }

    #[tokio::test]
    async fn steam_client_disables_automatic_redirects() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let Ok(listener) = TcpListener::bind("127.0.0.1:0").await else {
            return;
        };
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut req_buf = [0u8; 1024];
                let _ = stream.read(&mut req_buf).await;
                let resp = "HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/latest/meta-data/\r\nContent-Length: 0\r\n\r\n";
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let client = SteamClient::new(Some("TESTKEY1234567890".to_string()));
        match client
            .http()
            .get(format!("http://{addr}/redirect?key=TESTKEY1234567890"))
            .send()
            .await
        {
            Ok(redirect_resp) => {
                // Redirect must NOT be followed automatically
                assert_eq!(redirect_resp.status().as_u16(), 302);
                let _ = server.await;
            }
            Err(err) => {
                // In sandboxes where loopback connect is blocked, still verify URL/key redaction on reqwest::Error
                let sanitized = sanitize_reqwest_error(&err);
                assert!(!sanitized.contains("TESTKEY1234567890"));
                server.abort();
            }
        }
    }

    #[test]
    fn steam_client_builds_tls_http_client_and_form_request() {
        let client = SteamClient::new(None);
        assert!(!client.has_api_key());

        let form = [("openid.mode", "check_authentication")];
        let req = client
            .http()
            .post("https://steamcommunity.com/openid/login")
            .form(&form)
            .build()
            .expect("build form-encoded HTTPS request");
        assert_eq!(req.method(), reqwest::Method::POST);
        assert_eq!(
            req.headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("application/x-www-form-urlencoded")
        );
    }
}
