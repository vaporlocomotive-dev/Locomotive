use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio_stream::wrappers::ReceiverStream;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use tracing::info;
use url::Url;

use crate::auth::{
    build_clear_cookie_header, build_set_cookie_header, build_steam_openid_login_url,
    create_session_token, extract_session_steam_id, is_valid_steam_id64,
    verify_steam_openid_callback,
};
use crate::config::AppConfig;
use crate::db::{now_unix_secs, CachePurgeResult, Db};
use crate::error::AppError;
use crate::metacritic::MetacriticJobManager;
use crate::models::{
    AuthMeResponse, BacklogCriteria, BacklogGame, BacklogResponse, BacklogStats, ConfigResponse,
    CreateJobRequest, CreateJobResponse, MetacriticStatus, PlayerProfile, ResolveSteamRequest,
    ResolveSteamResponse,
};
use crate::steam::{
    demo_owned_games, demo_player_profile, filter_backlog_games, header_image_url, launch_url,
    store_url, SteamClient,
};

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub db: Db,
    pub steam: SteamClient,
    pub jobs: MetacriticJobManager,
}

#[derive(Serialize)]
struct HealthResponse {
    ok: bool,
    cache: HealthCacheStats,
}

#[derive(Serialize)]
struct HealthCacheStats {
    total_cached: i64,
    with_score: i64,
}

#[derive(Serialize)]
struct LogoutResponse {
    ok: bool,
}

#[derive(Deserialize)]
pub struct BacklogQuery {
    pub steam_id: Option<String>,
    pub input: Option<String>,
    pub demo: Option<bool>,
    pub refresh_cache: Option<bool>,
    pub max_playtime_mins: Option<u32>,
    pub dormant_days: Option<u32>,
}

pub fn api_router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/config", get(get_config))
        .route("/api/auth/steam/login", get(steam_login))
        .route("/api/auth/steam/callback", get(steam_callback))
        .route("/api/auth/me", get(auth_me))
        .route("/api/auth/logout", post(auth_logout))
        .route("/api/steam/resolve", post(resolve_steam))
        .route("/api/cache/stats", get(get_cache_stats))
        .route("/api/cache/purge-expired", post(purge_expired_cache))
        .route("/api/games/{app_id}", get(get_cached_game))
        .route("/api/backlog", get(get_backlog))
        .route("/api/metacritic/jobs", post(create_metacritic_job))
        .route(
            "/api/metacritic/jobs/{job_id}/events",
            get(stream_metacritic_job),
        )
        .with_state(state)
}

async fn security_headers_middleware(request: Request<axum::body::Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        HeaderName::from_static("x-frame-options"),
        HeaderValue::from_static("DENY"),
    );
    response
}

pub fn build_app(state: AppState) -> Router {
    let config = Arc::clone(&state.config);
    let mut allowed_origins = if config.is_local_dev() {
        vec![
            "http://localhost:5173".to_string(),
            "http://127.0.0.1:5173".to_string(),
            "http://localhost:3001".to_string(),
            "http://127.0.0.1:3001".to_string(),
        ]
    } else {
        Vec::new()
    };
    let public_origin = Url::parse(&config.public_url)
        .ok()
        .map(|url| url.origin().ascii_serialization())
        .filter(|origin| origin != "null")
        .unwrap_or_else(|| config.public_url.clone());
    if !allowed_origins.contains(&public_origin) {
        allowed_origins.push(public_origin);
    }
    let origin_headers: Vec<HeaderValue> = allowed_origins
        .iter()
        .filter_map(|origin| HeaderValue::from_str(origin).ok())
        .collect();

    let cors = CorsLayer::new()
        .allow_origin(origin_headers)
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([CONTENT_TYPE])
        .allow_credentials(true);

    let mut app = api_router(state)
        .layer(middleware::from_fn(security_headers_middleware))
        .layer(cors)
        .layer(TraceLayer::new_for_http());

    let dist_index = config.frontend_dist_dir.join("index.html");
    if dist_index.exists() {
        info!(
            "Serving built frontend SPA from {}",
            config.frontend_dist_dir.display()
        );
        let static_service =
            ServeDir::new(&config.frontend_dist_dir).not_found_service(ServeFile::new(dist_index));
        app = app.fallback_service(static_service);
    }

    app
}

async fn health(State(state): State<AppState>) -> Result<Json<HealthResponse>, AppError> {
    let (total_cached, with_score) = state.db.cache_stats().await?;
    Ok(Json(HealthResponse {
        ok: true,
        cache: HealthCacheStats {
            total_cached,
            with_score,
        },
    }))
}

async fn get_config(State(state): State<AppState>) -> Json<ConfigResponse> {
    Json(ConfigResponse {
        steam_api_configured: state.steam.has_api_key(),
        demo_available: true,
        public_url: state.config.public_url.clone(),
    })
}

async fn get_cache_stats(State(state): State<AppState>) -> Result<Response, AppError> {
    let mut resp = Json(state.db.detailed_cache_stats().await?).into_response();
    resp.headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(resp)
}

async fn get_cached_game(
    State(state): State<AppState>,
    Path(app_id): Path<u32>,
) -> Result<Response, AppError> {
    let mut map = state
        .db
        .get_cached_metacritic_batch(&[app_id], now_unix_secs())
        .await?;
    let Some(entry) = map.remove(&app_id) else {
        return Err(AppError::NotFound(format!(
            "AppID {app_id}에 대한 유효한 캐시 정보가 없습니다."
        )));
    };
    let mut resp = Json(entry).into_response();
    resp.headers_mut().insert(
        CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=60"),
    );
    Ok(resp)
}

async fn purge_expired_cache(
    State(state): State<AppState>,
) -> Result<Json<CachePurgeResult>, AppError> {
    Ok(Json(state.db.purge_expired(now_unix_secs()).await?))
}

async fn steam_login(State(state): State<AppState>) -> Result<Redirect, AppError> {
    let login_url = build_steam_openid_login_url(&state.config.public_url)?;
    Ok(Redirect::temporary(&login_url))
}

async fn steam_callback(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let base_redirect = state.config.public_url.trim_end_matches('/').to_string();

    match verify_steam_openid_callback(state.steam.http(), &state.config.public_url, &params).await
    {
        Ok(steam_id) => {
            let now = now_unix_secs();
            if state.steam.has_api_key() {
                if let Ok(player) = state.steam.get_player_summary(&steam_id).await {
                    let _ = state.db.upsert_player(&player, now).await;
                }
            }

            let Ok(token) = create_session_token(&steam_id, &state.config.session_secret, now)
            else {
                let target =
                    redirect_with_query(&base_redirect, "auth_error", "세션 생성에 실패했습니다.");
                return Redirect::temporary(&target).into_response();
            };

            let cookie = build_set_cookie_header(
                &token,
                state.config.is_https(),
                &state.config.cookie_path(),
            );
            let target = redirect_with_query(&base_redirect, "connected", "1");
            let mut response = Redirect::temporary(&target).into_response();
            if let Ok(val) = HeaderValue::from_str(&cookie) {
                response.headers_mut().append(SET_COOKIE, val);
            }
            response
        }
        Err(err) => {
            let target = redirect_with_query(&base_redirect, "auth_error", &err.message());
            Redirect::temporary(&target).into_response()
        }
    }
}

fn redirect_with_query(base: &str, key: &str, value: &str) -> String {
    if let Ok(mut url) = Url::parse(&format!("{base}/")) {
        url.query_pairs_mut().append_pair(key, value);
        return url.to_string();
    }
    format!("{base}/")
}

async fn load_player_profile(
    state: &AppState,
    steam_id: &str,
    now: i64,
) -> Result<PlayerProfile, AppError> {
    if let Some(cached) = state.db.get_cached_player(steam_id, now).await? {
        return Ok(cached);
    }
    let player = state.steam.get_player_summary(steam_id).await?;
    let _ = state.db.upsert_player(&player, now).await;
    Ok(player)
}

async fn auth_me(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let now = now_unix_secs();
    let Some(steam_id) = extract_session_steam_id(&headers, &state.config.session_secret, now)
    else {
        let mut resp = Json(AuthMeResponse {
            authenticated: false,
            player: None,
        })
        .into_response();
        resp.headers_mut()
            .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return resp;
    };

    let player = match load_player_profile(&state, &steam_id, now).await {
        Ok(profile) => profile,
        Err(_) => PlayerProfile {
            steam_id: steam_id.clone(),
            persona_name: format!("Steam User ({steam_id})"),
            avatar_url: String::new(),
            profile_url: format!("https://steamcommunity.com/profiles/{steam_id}"),
            is_demo: false,
        },
    };

    let mut resp = Json(AuthMeResponse {
        authenticated: true,
        player: Some(player),
    })
    .into_response();
    resp.headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

async fn auth_logout(State(state): State<AppState>) -> Response {
    let clear = build_clear_cookie_header(state.config.is_https(), &state.config.cookie_path());
    let mut response = Json(LogoutResponse { ok: true }).into_response();
    if let Ok(val) = HeaderValue::from_str(&clear) {
        response.headers_mut().append(SET_COOKIE, val);
    }
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn resolve_steam(
    State(state): State<AppState>,
    Json(req): Json<ResolveSteamRequest>,
) -> Result<Json<ResolveSteamResponse>, AppError> {
    let steam_id = state.steam.resolve_steam_id(&req.input).await?;
    let player = load_player_profile(&state, &steam_id, now_unix_secs()).await?;
    Ok(Json(ResolveSteamResponse { steam_id, player }))
}

async fn get_backlog(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<BacklogQuery>,
) -> Result<Json<BacklogResponse>, AppError> {
    let now = now_unix_secs();
    let use_demo = query.demo.unwrap_or(false);
    let refresh_cache = query.refresh_cache.unwrap_or(false);

    let (player, owned) = if use_demo {
        (demo_player_profile(), demo_owned_games(now))
    } else {
        let target_steam_id = if let Some(steam_id_raw) = query
            .steam_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if is_valid_steam_id64(steam_id_raw) {
                steam_id_raw.to_string()
            } else {
                state.steam.resolve_steam_id(steam_id_raw).await?
            }
        } else if let Some(input_raw) = query
            .input
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            state.steam.resolve_steam_id(input_raw).await?
        } else {
            extract_session_steam_id(&headers, &state.config.session_secret, now).ok_or_else(
                || {
                    AppError::Unauthorized(
                        "Steam 계정을 먼저 연결하거나 프로필 URL / SteamID를 입력해 주세요."
                            .to_string(),
                    )
                },
            )?
        };

        let (player, owned) = tokio::try_join!(
            load_player_profile(&state, &target_steam_id, now),
            state.steam.get_owned_games(&target_steam_id)
        )?;
        (player, owned)
    };

    let criteria = BacklogCriteria {
        max_playtime_mins: query.max_playtime_mins.unwrap_or(60).min(600),
        dormant_days: query.dormant_days.unwrap_or(365).clamp(30, 3650),
    };

    let (filtered, counts) = filter_backlog_games(owned, now, criteria);
    let target_count = filtered.len();
    let app_ids: Vec<u32> = filtered.iter().map(|g| g.app_id).collect();

    let cached_map = if refresh_cache {
        HashMap::new()
    } else {
        state.db.get_cached_metacritic_batch(&app_ids, now).await?
    };

    let mut games = Vec::with_capacity(target_count);
    let mut pending_app_ids = Vec::new();
    let mut cached_count = 0usize;

    for game in filtered {
        if let Some(entry) = cached_map.get(&game.app_id) {
            cached_count += 1;
            let metacritic_status = if entry.metacritic_score.is_some() {
                MetacriticStatus::Loaded
            } else {
                MetacriticStatus::NoScore
            };

            games.push(BacklogGame {
                app_id: game.app_id,
                name: game.name,
                playtime_forever: game.playtime_forever,
                last_played_at: game.last_played_at,
                is_dormant_over_year: game.is_dormant_over_year,
                bucket: game.bucket,
                header_image_url: header_image_url(game.app_id),
                store_url: store_url(game.app_id),
                launch_url: launch_url(game.app_id),
                metacritic_score: entry.metacritic_score,
                metacritic_url: entry.metacritic_url.clone(),
                genres: entry.genres.clone(),
                release_date: entry.release_date.clone(),
                short_description: entry.short_description.clone(),
                is_free: entry.is_free,
                price_formatted: entry.price_formatted.clone(),
                price_initial_formatted: entry.price_initial_formatted.clone(),
                price_final_cents: entry.price_final_cents,
                discount_percent: entry.discount_percent,
                platforms: entry.platforms,
                steam_review_percent: entry.steam_review_percent,
                steam_review_count: entry.steam_review_count,
                steam_review_label: entry.steam_review_label.clone(),
                metacritic_status,
                cached: true,
            });
        } else {
            pending_app_ids.push(game.app_id);
            games.push(BacklogGame {
                app_id: game.app_id,
                name: game.name,
                playtime_forever: game.playtime_forever,
                last_played_at: game.last_played_at,
                is_dormant_over_year: game.is_dormant_over_year,
                bucket: game.bucket,
                header_image_url: header_image_url(game.app_id),
                store_url: store_url(game.app_id),
                launch_url: launch_url(game.app_id),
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
                steam_review_percent: None,
                steam_review_count: None,
                steam_review_label: None,
                metacritic_status: MetacriticStatus::Pending,
                cached: false,
            });
        }
    }

    let pending_count = pending_app_ids.len();

    Ok(Json(BacklogResponse {
        player,
        criteria,
        stats: BacklogStats {
            total_owned_games: counts.total_owned_games,
            unplayed_count: counts.unplayed_count,
            under_one_hour_count: counts.under_one_hour_count,
            dormant_over_year_count: counts.dormant_over_year_count,
            target_count,
            cached_count,
            pending_count,
        },
        games,
        pending_app_ids,
    }))
}

async fn create_metacritic_job(
    State(state): State<AppState>,
    Json(req): Json<CreateJobRequest>,
) -> Result<(StatusCode, Json<CreateJobResponse>), AppError> {
    if req.app_ids.is_empty() {
        return Err(AppError::BadRequest(
            "조회할 게임의 app_ids 목록이 비어 있습니다.".to_string(),
        ));
    }

    let (job_id, total) = state.jobs.create_job(req.app_ids, req.force_refresh).await;

    Ok((
        StatusCode::CREATED,
        Json(CreateJobResponse { job_id, total }),
    ))
}

async fn stream_metacritic_job(
    State(state): State<AppState>,
    Path(job_id): Path<String>,
) -> Result<Response, AppError> {
    let job = state.jobs.get_job(&job_id).await.ok_or_else(|| {
        AppError::NotFound("메타크리틱 조회 작업을 찾을 수 없거나 만료되었습니다.".to_string())
    })?;

    let stream: ReceiverStream<Result<Event, Infallible>> =
        state
            .jobs
            .stream_job(job, state.db.clone(), state.steam.clone());

    let sse = Sse::new(stream).keep_alive(KeepAlive::default());
    let mut response = sse.into_response();
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response.headers_mut().insert(
        HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );

    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use axum::body::Body;
    use axum::http::header::{COOKIE, LOCATION, SET_COOKIE};
    use axum::http::Request;
    use http_body_util::BodyExt;
    use serde_json::Value;
    use tower::ServiceExt;

    use crate::db::{CachedMetacritic, CURRENT_OVERVIEW_VERSION, OK_TTL_SECS, PLAYER_TTL_SECS};
    use crate::models::{Platforms, PlayerProfile};

    async fn test_app_state(steam_api_key: Option<&str>) -> AppState {
        let config = Arc::new(AppConfig {
            app_env: None,
            port: 3001,
            public_url: "http://localhost:5173".to_string(),
            steam_api_key: steam_api_key.map(str::to_string),
            session_secret: "integration-test-session-secret".to_string(),
            database_path: ":memory:".to_string(),
            frontend_dist_dir: PathBuf::from("./nonexistent-dist-dir"),
        });
        let db = Db::connect(":memory:").await.expect("in-memory db");
        let steam = SteamClient::new(config.steam_api_key.clone());
        let jobs = MetacriticJobManager::new();
        AppState {
            config,
            db,
            steam,
            jobs,
        }
    }

    async fn response_json(resp: Response) -> Value {
        let bytes = resp
            .into_body()
            .collect()
            .await
            .expect("collect body")
            .to_bytes();
        serde_json::from_slice(&bytes).expect("parse json body")
    }

    async fn response_text(resp: Response) -> String {
        let bytes = resp
            .into_body()
            .collect()
            .await
            .expect("collect body")
            .to_bytes();
        String::from_utf8(bytes.to_vec()).expect("utf8 body")
    }

    #[tokio::test]
    async fn health_config_and_security_headers() {
        let state = test_app_state(None).await;
        let app = build_app(state);

        let health_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(health_resp.status(), StatusCode::OK);
        assert_eq!(
            health_resp
                .headers()
                .get("x-content-type-options")
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
        let health_json = response_json(health_resp).await;
        assert_eq!(health_json["ok"], true);

        let config_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/config")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(config_resp.status(), StatusCode::OK);
        let config_json = response_json(config_resp).await;
        assert_eq!(config_json["steam_api_configured"], false);
        assert_eq!(config_json["demo_available"], true);
    }

    #[tokio::test]
    async fn auth_endpoints_handle_cookies_login_and_logout() {
        let state = test_app_state(None).await;
        let secret = state.config.session_secret.clone();
        let app = build_app(state);

        let login_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/steam/login")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(login_resp.status(), StatusCode::TEMPORARY_REDIRECT);
        let loc = login_resp
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(loc.starts_with("https://steamcommunity.com/openid/login"));

        let me_unauth = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/me")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response_json(me_unauth).await["authenticated"], false);

        let token = create_session_token("76561198012345678", &secret, now_unix_secs()).unwrap();
        let me_auth = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/me")
                    .header(COOKIE, format!("steam_backlog_session={token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let me_json = response_json(me_auth).await;
        assert_eq!(me_json["authenticated"], true);
        assert_eq!(me_json["player"]["steam_id"], "76561198012345678");

        let me_tampered = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/me")
                    .header(
                        COOKIE,
                        "steam_backlog_session=76561198012345678.9999999999.deadbeef",
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response_json(me_tampered).await["authenticated"], false);

        let logout_resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/logout")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(logout_resp.status(), StatusCode::OK);
        let set_cookie = logout_resp
            .headers()
            .get(SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(set_cookie.contains("Max-Age=0"));
    }

    #[tokio::test]
    async fn backlog_auth_api_key_and_demo_cache_merge() {
        let state = test_app_state(None).await;
        state
            .db
            .upsert_metacritic(&CachedMetacritic {
                app_id: 620,
                metacritic_score: Some(95),
                metacritic_url: Some("https://www.metacritic.com/game/pc/portal-2".to_string()),
                genres: vec!["액션".to_string(), "어드벤처".to_string()],
                release_date: Some("2011년 4월 18일".to_string()),
                short_description: Some("협동 퍼즐".to_string()),
                is_free: Some(false),
                price_formatted: Some("₩ 11,000".to_string()),
                price_initial_formatted: None,
                price_final_cents: Some(1_100_000),
                discount_percent: Some(0),
                platforms: Some(Platforms {
                    windows: true,
                    mac: false,
                    linux: true,
                }),
                steam_review_percent: Some(98),
                steam_review_count: Some(394119),
                steam_review_label: Some("압도적으로 긍정적".to_string()),
                overview_version: CURRENT_OVERVIEW_VERSION,
                fetch_status: "ok".to_string(),
                fetched_at: now_unix_secs(),
            })
            .await
            .unwrap();
        let app = build_app(state);

        let unauth = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/backlog")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(response_json(unauth).await["error"]["code"], "UNAUTHORIZED");

        let no_key = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/backlog?input=76561198012345678")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(no_key.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            response_json(no_key).await["error"]["code"],
            "STEAM_API_KEY_MISSING"
        );

        let demo_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/backlog?demo=true")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(demo_resp.status(), StatusCode::OK);
        let demo_json = response_json(demo_resp).await;
        assert_eq!(demo_json["stats"]["total_owned_games"], 25);
        assert_eq!(demo_json["stats"]["target_count"], 23);
        assert_eq!(demo_json["stats"]["cached_count"], 1);
        assert_eq!(demo_json["stats"]["pending_count"], 22);

        let portal2 = demo_json["games"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["app_id"] == 620)
            .expect("portal 2 in demo backlog");
        assert_eq!(portal2["cached"], true);
        assert_eq!(portal2["metacritic_score"], 95);
        assert_eq!(portal2["price_formatted"], "₩ 11,000");
        assert_eq!(portal2["short_description"], "협동 퍼즐");
        assert_eq!(portal2["platforms"]["windows"], true);
        assert_eq!(portal2["steam_review_percent"], 98);
        assert_eq!(portal2["steam_review_label"], "압도적으로 긍정적");
    }

    #[tokio::test]
    async fn backlog_supports_custom_criteria_query_params() {
        let state = test_app_state(None).await;
        let app = build_app(state);

        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/backlog?demo=true&max_playtime_mins=150&dormant_days=1000")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = response_json(resp).await;
        assert_eq!(body["criteria"]["max_playtime_mins"], 150);
        assert_eq!(body["criteria"]["dormant_days"], 1000);
        // 12 unplayed + 8 under_150m + Portal(140m) + Isaac(legacy 0) = 22 (Witcher 3 at 810d & 620m excluded)
        assert_eq!(body["stats"]["target_count"], 22);
        assert_eq!(body["stats"]["under_one_hour_count"], 9);
        assert_eq!(body["stats"]["dormant_over_year_count"], 2);
    }

    #[tokio::test]
    async fn metacritic_jobs_validation_sse_and_404() {
        let state = test_app_state(None).await;
        state
            .db
            .upsert_metacritic(&CachedMetacritic {
                app_id: 620,
                metacritic_score: Some(95),
                metacritic_url: Some("https://www.metacritic.com/game/pc/portal-2".to_string()),
                genres: vec!["액션".to_string()],
                release_date: Some("2011년 4월 18일".to_string()),
                short_description: Some("포탈 2 개요".to_string()),
                is_free: Some(false),
                price_formatted: Some("₩ 11,000".to_string()),
                price_initial_formatted: None,
                price_final_cents: Some(1_100_000),
                discount_percent: Some(0),
                platforms: Some(Platforms {
                    windows: true,
                    mac: false,
                    linux: true,
                }),
                steam_review_percent: Some(98),
                steam_review_count: Some(394119),
                steam_review_label: Some("압도적으로 긍정적".to_string()),
                overview_version: CURRENT_OVERVIEW_VERSION,
                fetch_status: "ok".to_string(),
                fetched_at: now_unix_secs(),
            })
            .await
            .unwrap();
        let app = build_app(state);

        let empty_job = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/metacritic/jobs")
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"app_ids":[]}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(empty_job.status(), StatusCode::BAD_REQUEST);

        let missing_stream = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/metacritic/jobs/non-existent/events")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing_stream.status(), StatusCode::NOT_FOUND);

        let create_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/metacritic/jobs")
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"app_ids":[620,620]}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_resp.status(), StatusCode::CREATED);
        let created = response_json(create_resp).await;
        assert_eq!(created["total"], 1);
        let job_id = created["job_id"].as_str().unwrap();

        let sse_resp = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/metacritic/jobs/{job_id}/events"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sse_resp.status(), StatusCode::OK);
        assert_eq!(
            sse_resp
                .headers()
                .get(CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-cache")
        );
        let sse_body = response_text(sse_resp).await;
        assert!(sse_body.contains("event: item"));
        assert!(sse_body.contains("\"cached\":true"));
        assert!(sse_body.contains("\"metacritic_score\":95"));
        assert!(sse_body.contains("\"short_description\":\"포탈 2 개요\""));
        assert!(sse_body.contains("\"steam_review_percent\":98"));
        assert!(sse_body.contains("\"windows\":true"));
        assert!(sse_body.contains("event: done"));
        assert!(sse_body.contains("\"loaded\":1"));
    }

    #[tokio::test]
    async fn cache_stats_and_purge_expired_routes() {
        let state = test_app_state(None).await;
        let now = now_unix_secs();
        let stale = CachedMetacritic {
            app_id: 620,
            metacritic_score: Some(95),
            metacritic_url: Some("https://www.metacritic.com/game/pc/portal-2".to_string()),
            genres: vec!["액션".to_string()],
            release_date: Some("2011년 4월 18일".to_string()),
            short_description: Some("포탈 2 개요".to_string()),
            is_free: Some(false),
            price_formatted: Some("₩ 11,000".to_string()),
            price_initial_formatted: None,
            price_final_cents: Some(1_100_000),
            discount_percent: Some(0),
            platforms: Some(Platforms {
                windows: true,
                mac: false,
                linux: true,
            }),
            steam_review_percent: Some(98),
            steam_review_count: Some(394119),
            steam_review_label: Some("압도적으로 긍정적".to_string()),
            overview_version: CURRENT_OVERVIEW_VERSION,
            fetch_status: "ok".to_string(),
            fetched_at: now - OK_TTL_SECS - 1,
        };
        let fresh = CachedMetacritic {
            app_id: 621,
            metacritic_score: Some(90),
            metacritic_url: Some("https://www.metacritic.com/game/pc/portal".to_string()),
            genres: vec!["액션".to_string()],
            release_date: Some("2007년 10월 10일".to_string()),
            short_description: Some("포탈 개요".to_string()),
            is_free: Some(false),
            price_formatted: Some("₩ 9,900".to_string()),
            price_initial_formatted: None,
            price_final_cents: Some(990_000),
            discount_percent: Some(0),
            platforms: Some(Platforms {
                windows: true,
                mac: false,
                linux: true,
            }),
            steam_review_percent: Some(97),
            steam_review_count: Some(123456),
            steam_review_label: Some("압도적으로 긍정적".to_string()),
            overview_version: CURRENT_OVERVIEW_VERSION,
            fetch_status: "ok".to_string(),
            fetched_at: now,
        };
        let expired_player = PlayerProfile {
            steam_id: "76561198012345678".to_string(),
            persona_name: "만료된 공녀".to_string(),
            avatar_url: "https://example.com/avatar.png".to_string(),
            profile_url: "https://steamcommunity.com/id/expired".to_string(),
            is_demo: false,
        };
        let fresh_player = PlayerProfile {
            steam_id: "76561198098765432".to_string(),
            persona_name: "신선한 공녀".to_string(),
            avatar_url: "https://example.com/avatar2.png".to_string(),
            profile_url: "https://steamcommunity.com/id/fresh".to_string(),
            is_demo: false,
        };
        state.db.upsert_metacritic(&stale).await.unwrap();
        state.db.upsert_metacritic(&fresh).await.unwrap();
        state
            .db
            .upsert_player(&expired_player, now - PLAYER_TTL_SECS - 1)
            .await
            .unwrap();
        state.db.upsert_player(&fresh_player, now).await.unwrap();

        let app = build_app(state);

        let stats_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/cache/stats")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(stats_resp.status(), StatusCode::OK);
        let stats = response_json(stats_resp).await;
        assert_eq!(stats["total_cached"], 2);
        assert_eq!(stats["with_score"], 2);
        assert_eq!(stats["player_cached"], 2);

        let purge_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/cache/purge-expired")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(purge_resp.status(), StatusCode::OK);
        let purged = response_json(purge_resp).await;
        assert_eq!(purged["deleted_metacritic"], 1);
        assert_eq!(purged["deleted_players"], 1);

        let after_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/cache/stats")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(after_resp.status(), StatusCode::OK);
        let after = response_json(after_resp).await;
        assert_eq!(after["total_cached"], 1);
        assert_eq!(after["with_score"], 1);
        assert_eq!(after["player_cached"], 1);
    }

    #[tokio::test]
    async fn resolve_steam_input_errors() {
        let state = test_app_state(None).await;
        let app = build_app(state);

        let empty_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/steam/resolve")
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"input": ""}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(empty_resp.status(), StatusCode::BAD_REQUEST);
        let empty_body = response_json(empty_resp).await;
        assert_eq!(empty_body["error"]["code"], "BAD_REQUEST");

        let vanity_resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/steam/resolve")
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"input": "gabelogannewell"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(vanity_resp.status(), StatusCode::SERVICE_UNAVAILABLE);
        let vanity_body = response_json(vanity_resp).await;
        assert_eq!(vanity_body["error"]["code"], "STEAM_API_KEY_MISSING");
    }

    #[tokio::test]
    async fn cache_control_headers_and_cached_game_route() {
        let state = test_app_state(None).await;
        let now = now_unix_secs();
        let fresh = CachedMetacritic {
            app_id: 280,
            metacritic_score: Some(88),
            metacritic_url: Some("https://www.metacritic.com/game/pc/skyrim".to_string()),
            genres: vec!["RPG".to_string()],
            release_date: Some("2011년 11월 11일".to_string()),
            short_description: Some("스카이림 개요".to_string()),
            is_free: Some(false),
            price_formatted: Some("₩ 29,900".to_string()),
            price_initial_formatted: None,
            price_final_cents: Some(2_990_000),
            discount_percent: Some(0),
            platforms: Some(Platforms {
                windows: true,
                mac: true,
                linux: false,
            }),
            steam_review_percent: Some(90),
            steam_review_count: Some(500_000),
            steam_review_label: Some("매우 긍정적".to_string()),
            overview_version: CURRENT_OVERVIEW_VERSION,
            fetch_status: "ok".to_string(),
            fetched_at: now,
        };
        let expired = CachedMetacritic {
            app_id: 440,
            metacritic_score: Some(75),
            metacritic_url: Some("https://www.metacritic.com/game/pc/left-4-dead-2".to_string()),
            genres: vec!["액션".to_string()],
            release_date: Some("2010년 11월 16일".to_string()),
            short_description: Some("L4D2 개요".to_string()),
            is_free: Some(false),
            price_formatted: Some("₩ 9,900".to_string()),
            price_initial_formatted: None,
            price_final_cents: Some(990_000),
            discount_percent: Some(0),
            platforms: Some(Platforms {
                windows: true,
                mac: false,
                linux: false,
            }),
            steam_review_percent: Some(95),
            steam_review_count: Some(200_000),
            steam_review_label: Some("압도적으로 긍정적".to_string()),
            overview_version: CURRENT_OVERVIEW_VERSION,
            fetch_status: "ok".to_string(),
            fetched_at: now - OK_TTL_SECS - 1,
        };
        state.db.upsert_metacritic(&fresh).await.unwrap();
        state.db.upsert_metacritic(&expired).await.unwrap();
        let app = build_app(state);

        let me_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/auth/me")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(me_resp.status(), StatusCode::OK);
        assert_eq!(
            me_resp
                .headers()
                .get(CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-store")
        );

        let logout_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/logout")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(logout_resp.status(), StatusCode::OK);
        assert_eq!(
            logout_resp
                .headers()
                .get(CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-store")
        );

        let stats_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/cache/stats")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(stats_resp.status(), StatusCode::OK);
        assert_eq!(
            stats_resp
                .headers()
                .get(CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-store")
        );

        let game_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/games/280")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(game_resp.status(), StatusCode::OK);
        assert_eq!(
            game_resp
                .headers()
                .get(CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("private, max-age=60")
        );
        let game = response_json(game_resp).await;
        assert_eq!(game["app_id"], 280);
        assert_eq!(game["metacritic_score"], 88);

        let missing_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/games/999999")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing_resp.status(), StatusCode::NOT_FOUND);
        let missing_body = response_json(missing_resp).await;
        assert_eq!(missing_body["error"]["code"], "NOT_FOUND");

        let expired_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/games/440")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(expired_resp.status(), StatusCode::NOT_FOUND);
        let expired_body = response_json(expired_resp).await;
        assert_eq!(expired_body["error"]["code"], "NOT_FOUND");
    }

    #[tokio::test]
    async fn subpath_public_url_uses_origin_for_cors_and_keeps_subpath_for_openid() {
        let config = Arc::new(AppConfig {
            app_env: Some("production".to_string()),
            port: 3001,
            public_url: "https://vaporlocomotive.dev/treasure-hunter".to_string(),
            steam_api_key: None,
            session_secret: "integration-test-session-secret".to_string(),
            database_path: ":memory:".to_string(),
            frontend_dist_dir: PathBuf::from("./nonexistent-dist-dir"),
        });
        let db = Db::connect(":memory:").await.expect("in-memory db");
        let app = build_app(AppState {
            config: Arc::clone(&config),
            db,
            steam: SteamClient::new(None),
            jobs: MetacriticJobManager::new(),
        });

        let cors_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .header("origin", "https://vaporlocomotive.dev")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cors_resp.status(), StatusCode::OK);
        assert_eq!(
            cors_resp
                .headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some("https://vaporlocomotive.dev")
        );

        let localhost_cors_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .header("origin", "http://localhost:5173")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(localhost_cors_resp.status(), StatusCode::OK);
        assert_eq!(
            localhost_cors_resp
                .headers()
                .get("access-control-allow-origin"),
            None
        );

        let logout_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/logout")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(logout_resp.status(), StatusCode::OK);
        let set_cookie = logout_resp
            .headers()
            .get(SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(set_cookie.contains("Path=/treasure-hunter;"));
        assert!(set_cookie.contains("; Secure"));

        let login_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/auth/steam/login")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(login_resp.status(), StatusCode::TEMPORARY_REDIRECT);
        let location = login_resp
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .unwrap();
        assert!(location.contains(
            "openid.return_to=https%3A%2F%2Fvaporlocomotive.dev%2Ftreasure-hunter%2Fapi%2Fauth%2Fsteam%2Fcallback"
        ));
        assert!(location.contains("openid.realm=https%3A%2F%2Fvaporlocomotive.dev%2F&"));
    }

    #[tokio::test]
    async fn local_dev_cors_allows_localhost_origins() {
        let state = test_app_state(None).await;
        let app = build_app(state);

        for origin in [
            "http://localhost:5173",
            "http://127.0.0.1:5173",
            "http://localhost:3001",
            "http://127.0.0.1:3001",
        ] {
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri("/api/health")
                        .header("origin", origin)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::OK);
            assert_eq!(
                resp.headers()
                    .get("access-control-allow-origin")
                    .and_then(|v| v.to_str().ok()),
                Some(origin)
            );
        }
    }
}
