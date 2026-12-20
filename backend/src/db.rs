use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{QueryBuilder, Row, Sqlite, SqlitePool};

use crate::error::AppError;
use crate::models::{Platforms, PlayerProfile};

pub const OK_TTL_SECS: i64 = 30 * 86_400;
pub const DISCOUNT_TTL_SECS: i64 = 86_400;
pub const NO_SCORE_TTL_SECS: i64 = 7 * 86_400;
pub const PLAYER_TTL_SECS: i64 = 3_600;
pub const CURRENT_OVERVIEW_VERSION: i64 = 2;
const MAX_OPENID_NONCE_ROWS: i64 = 4_096;

#[derive(Debug, Clone, Serialize)]
pub struct CacheDetailedStats {
    pub total_cached: i64,
    pub with_score: i64,
    pub without_score: i64,
    pub discounted_cached: i64,
    pub player_cached: i64,
    pub oldest_fetched_at: Option<i64>,
    pub newest_fetched_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CachePurgeResult {
    pub deleted_metacritic: u64,
    pub deleted_players: u64,
}

#[derive(Debug, Clone)]
pub struct Db {
    pool: SqlitePool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CachedMetacritic {
    pub app_id: u32,
    pub metacritic_score: Option<u8>,
    pub metacritic_url: Option<String>,
    pub genres: Vec<String>,
    pub release_date: Option<String>,
    pub short_description: Option<String>,
    pub is_free: Option<bool>,
    pub price_formatted: Option<String>,
    pub price_initial_formatted: Option<String>,
    pub price_final_cents: Option<i64>,
    pub discount_percent: Option<u8>,
    pub platforms: Option<Platforms>,
    pub steam_review_percent: Option<u8>,
    pub steam_review_count: Option<u32>,
    pub steam_review_label: Option<String>,
    pub overview_version: i64,
    pub fetch_status: String,
    pub fetched_at: i64,
}

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Db {
    /// Connect to SQLite (creating parent directories and schema if needed).
    pub async fn connect(database_path: &str) -> Result<Self, AppError> {
        let is_memory = database_path == ":memory:";
        if !is_memory {
            let db_path = Path::new(database_path);
            if let Some(parent) = db_path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|e| {
                        AppError::Internal(format!(
                            "데이터베이스 디렉터리를 생성할 수 없습니다: {e}"
                        ))
                    })?;
                }
            }
            ensure_secure_db_file(db_path)?;
        }

        let connect_options = if is_memory {
            SqliteConnectOptions::from_str("sqlite::memory:")
                .map_err(|e| AppError::Internal(format!("SQLite 설정 오류: {e}")))?
                .busy_timeout(Duration::from_secs(5))
        } else {
            SqliteConnectOptions::new()
                .filename(database_path)
                .create_if_missing(true)
                .journal_mode(SqliteJournalMode::Wal)
                .busy_timeout(Duration::from_secs(5))
        };

        let max_connections = if is_memory { 1 } else { 5 };
        let pool = SqlitePoolOptions::new()
            .max_connections(max_connections)
            .connect_with(connect_options)
            .await
            .map_err(|e| AppError::Internal(format!("SQLite 연결 실패: {e}")))?;

        let db = Self { pool };
        db.init_schema().await?;
        if !is_memory {
            restrict_sqlite_file_permissions(Path::new(database_path));
        }
        Ok(db)
    }

    async fn init_schema(&self) -> Result<(), AppError> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS metacritic_cache (
                app_id INTEGER PRIMARY KEY,
                metacritic_score INTEGER,
                metacritic_url TEXT,
                genres_json TEXT NOT NULL DEFAULT '[]',
                release_date TEXT,
                short_description TEXT,
                is_free INTEGER,
                price_formatted TEXT,
                price_initial_formatted TEXT,
                price_final_cents INTEGER,
                discount_percent INTEGER,
                platforms_windows INTEGER,
                platforms_mac INTEGER,
                platforms_linux INTEGER,
                steam_review_percent INTEGER,
                steam_review_count INTEGER,
                steam_review_label TEXT,
                overview_version INTEGER NOT NULL DEFAULT 0,
                fetch_status TEXT NOT NULL,
                fetched_at INTEGER NOT NULL
            )
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("metacritic_cache 테이블 생성 실패: {e}")))?;

        let column_rows = sqlx::query("PRAGMA table_info(metacritic_cache)")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("metacritic_cache 스키마 조회 실패: {e}")))?;

        let existing_columns: std::collections::HashSet<String> = column_rows
            .iter()
            .map(|r| r.get::<String, _>("name"))
            .collect();

        let migrations: &[(&'static str, &'static str)] = &[
            (
                "short_description",
                "ALTER TABLE metacritic_cache ADD COLUMN short_description TEXT",
            ),
            (
                "is_free",
                "ALTER TABLE metacritic_cache ADD COLUMN is_free INTEGER",
            ),
            (
                "price_formatted",
                "ALTER TABLE metacritic_cache ADD COLUMN price_formatted TEXT",
            ),
            (
                "price_initial_formatted",
                "ALTER TABLE metacritic_cache ADD COLUMN price_initial_formatted TEXT",
            ),
            (
                "price_final_cents",
                "ALTER TABLE metacritic_cache ADD COLUMN price_final_cents INTEGER",
            ),
            (
                "discount_percent",
                "ALTER TABLE metacritic_cache ADD COLUMN discount_percent INTEGER",
            ),
            (
                "platforms_windows",
                "ALTER TABLE metacritic_cache ADD COLUMN platforms_windows INTEGER",
            ),
            (
                "platforms_mac",
                "ALTER TABLE metacritic_cache ADD COLUMN platforms_mac INTEGER",
            ),
            (
                "platforms_linux",
                "ALTER TABLE metacritic_cache ADD COLUMN platforms_linux INTEGER",
            ),
            (
                "steam_review_percent",
                "ALTER TABLE metacritic_cache ADD COLUMN steam_review_percent INTEGER",
            ),
            (
                "steam_review_count",
                "ALTER TABLE metacritic_cache ADD COLUMN steam_review_count INTEGER",
            ),
            (
                "steam_review_label",
                "ALTER TABLE metacritic_cache ADD COLUMN steam_review_label TEXT",
            ),
            (
                "overview_version",
                "ALTER TABLE metacritic_cache ADD COLUMN overview_version INTEGER NOT NULL DEFAULT 0",
            ),
        ];

        for &(col_name, alter_sql) in migrations {
            if !existing_columns.contains(col_name) {
                sqlx::query(alter_sql)
                    .execute(&self.pool)
                    .await
                    .map_err(|e| {
                        AppError::Internal(format!(
                            "metacritic_cache 컬럼({col_name}) 마이그레이션 실패: {e}"
                        ))
                    })?;
            }
        }

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS player_cache (
                steam_id TEXT PRIMARY KEY,
                persona_name TEXT NOT NULL,
                avatar_url TEXT NOT NULL,
                profile_url TEXT NOT NULL,
                fetched_at INTEGER NOT NULL
            )
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("player_cache 테이블 생성 실패: {e}")))?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS openid_nonces (
                nonce TEXT PRIMARY KEY,
                expires_at INTEGER NOT NULL
            )
            "#,
        )
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("openid_nonces 테이블 생성 실패: {e}")))?;

        Ok(())
    }

    /// Fetch non-expired cached Metacritic entries in chunks of 500 to stay well below SQLite's bind limit.
    pub async fn get_cached_metacritic_batch(
        &self,
        app_ids: &[u32],
        now: i64,
    ) -> Result<HashMap<u32, CachedMetacritic>, AppError> {
        let mut results = HashMap::new();
        if app_ids.is_empty() {
            return Ok(results);
        }

        for chunk in app_ids.chunks(500) {
            let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                "SELECT app_id, metacritic_score, metacritic_url, genres_json, release_date, short_description, is_free, price_formatted, price_initial_formatted, price_final_cents, discount_percent, platforms_windows, platforms_mac, platforms_linux, steam_review_percent, steam_review_count, steam_review_label, overview_version, fetch_status, fetched_at FROM metacritic_cache WHERE app_id IN (",
            );
            let mut separated = qb.separated(", ");
            for &app_id in chunk {
                separated.push_bind(i64::from(app_id));
            }
            separated.push_unseparated(")");

            let rows = qb
                .build()
                .fetch_all(&self.pool)
                .await
                .map_err(|e| AppError::Internal(format!("메타크리틱 캐시 조회 실패: {e}")))?;

            for row in rows {
                let app_id_raw: i64 = row.get("app_id");
                let Ok(app_id) = u32::try_from(app_id_raw) else {
                    continue;
                };
                let overview_version: i64 = row.get("overview_version");
                if overview_version < CURRENT_OVERVIEW_VERSION {
                    continue;
                }

                let fetch_status: String = row.get("fetch_status");
                let fetched_at: i64 = row.get("fetched_at");
                let discount_raw: Option<i64> = row.get("discount_percent");
                let discount_percent = discount_raw.and_then(|d| u8::try_from(d).ok());
                let ttl = if discount_percent.unwrap_or(0) > 0 {
                    DISCOUNT_TTL_SECS
                } else if fetch_status == "ok" {
                    OK_TTL_SECS
                } else {
                    NO_SCORE_TTL_SECS
                };

                if now - fetched_at > ttl {
                    continue;
                }

                let score_raw: Option<i64> = row.get("metacritic_score");
                let metacritic_score = score_raw.and_then(|s| u8::try_from(s).ok());
                let metacritic_url: Option<String> = row.get("metacritic_url");
                let genres_json: String = row.get("genres_json");
                let genres: Vec<String> = serde_json::from_str(&genres_json).unwrap_or_default();
                let release_date: Option<String> = row.get("release_date");
                let short_description: Option<String> = row.get("short_description");
                let is_free_raw: Option<i64> = row.get("is_free");
                let is_free = is_free_raw.map(|v| v != 0);
                let price_formatted: Option<String> = row.get("price_formatted");
                let price_initial_formatted: Option<String> = row.get("price_initial_formatted");
                let price_final_cents: Option<i64> = row.get("price_final_cents");
                let win_raw: Option<i64> = row.get("platforms_windows");
                let mac_raw: Option<i64> = row.get("platforms_mac");
                let linux_raw: Option<i64> = row.get("platforms_linux");
                let platforms = if win_raw.is_some() || mac_raw.is_some() || linux_raw.is_some() {
                    Some(Platforms {
                        windows: win_raw.unwrap_or(0) != 0,
                        mac: mac_raw.unwrap_or(0) != 0,
                        linux: linux_raw.unwrap_or(0) != 0,
                    })
                } else {
                    None
                };
                let steam_review_percent = row
                    .get::<Option<i64>, _>("steam_review_percent")
                    .and_then(|v| u8::try_from(v).ok());
                let steam_review_count = row
                    .get::<Option<i64>, _>("steam_review_count")
                    .and_then(|v| u32::try_from(v).ok());
                let steam_review_label: Option<String> = row.get("steam_review_label");

                results.insert(
                    app_id,
                    CachedMetacritic {
                        app_id,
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
                        steam_review_percent,
                        steam_review_count,
                        steam_review_label,
                        overview_version,
                        fetch_status,
                        fetched_at,
                    },
                );
            }
        }

        Ok(results)
    }

    pub async fn upsert_metacritic(&self, entry: &CachedMetacritic) -> Result<(), AppError> {
        let genres_json = serde_json::to_string(&entry.genres).unwrap_or_else(|_| "[]".to_string());
        sqlx::query(
            r#"
            INSERT INTO metacritic_cache (
                app_id,
                metacritic_score,
                metacritic_url,
                genres_json,
                release_date,
                short_description,
                is_free,
                price_formatted,
                price_initial_formatted,
                price_final_cents,
                discount_percent,
                platforms_windows,
                platforms_mac,
                platforms_linux,
                steam_review_percent,
                steam_review_count,
                steam_review_label,
                overview_version,
                fetch_status,
                fetched_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
            ON CONFLICT(app_id) DO UPDATE SET
                metacritic_score = excluded.metacritic_score,
                metacritic_url = excluded.metacritic_url,
                genres_json = excluded.genres_json,
                release_date = excluded.release_date,
                short_description = excluded.short_description,
                is_free = excluded.is_free,
                price_formatted = excluded.price_formatted,
                price_initial_formatted = excluded.price_initial_formatted,
                price_final_cents = excluded.price_final_cents,
                discount_percent = excluded.discount_percent,
                platforms_windows = excluded.platforms_windows,
                platforms_mac = excluded.platforms_mac,
                platforms_linux = excluded.platforms_linux,
                steam_review_percent = excluded.steam_review_percent,
                steam_review_count = excluded.steam_review_count,
                steam_review_label = excluded.steam_review_label,
                overview_version = excluded.overview_version,
                fetch_status = excluded.fetch_status,
                fetched_at = excluded.fetched_at
            "#,
        )
        .bind(i64::from(entry.app_id))
        .bind(entry.metacritic_score.map(i64::from))
        .bind(&entry.metacritic_url)
        .bind(genres_json)
        .bind(&entry.release_date)
        .bind(&entry.short_description)
        .bind(entry.is_free.map(i64::from))
        .bind(&entry.price_formatted)
        .bind(&entry.price_initial_formatted)
        .bind(entry.price_final_cents)
        .bind(entry.discount_percent.map(i64::from))
        .bind(entry.platforms.map(|p| i64::from(p.windows)))
        .bind(entry.platforms.map(|p| i64::from(p.mac)))
        .bind(entry.platforms.map(|p| i64::from(p.linux)))
        .bind(entry.steam_review_percent.map(i64::from))
        .bind(entry.steam_review_count.map(i64::from))
        .bind(&entry.steam_review_label)
        .bind(entry.overview_version)
        .bind(&entry.fetch_status)
        .bind(entry.fetched_at)
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("메타크리틱 캐시 저장 실패: {e}")))?;

        Ok(())
    }

    pub async fn get_cached_player(
        &self,
        steam_id: &str,
        now: i64,
    ) -> Result<Option<PlayerProfile>, AppError> {
        let row = sqlx::query(
            r#"
            SELECT steam_id, persona_name, avatar_url, profile_url, fetched_at
            FROM player_cache
            WHERE steam_id = ?1
            "#,
        )
        .bind(steam_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("플레이어 캐시 조회 실패: {e}")))?;

        let Some(row) = row else {
            return Ok(None);
        };

        let fetched_at: i64 = row.get("fetched_at");
        if now - fetched_at > PLAYER_TTL_SECS {
            return Ok(None);
        }

        Ok(Some(PlayerProfile {
            steam_id: row.get("steam_id"),
            persona_name: row.get("persona_name"),
            avatar_url: row.get("avatar_url"),
            profile_url: row.get("profile_url"),
            is_demo: false,
        }))
    }

    pub async fn upsert_player(&self, player: &PlayerProfile, now: i64) -> Result<(), AppError> {
        if player.is_demo {
            return Ok(());
        }

        sqlx::query(
            r#"
            INSERT INTO player_cache (steam_id, persona_name, avatar_url, profile_url, fetched_at)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(steam_id) DO UPDATE SET
                persona_name = excluded.persona_name,
                avatar_url = excluded.avatar_url,
                profile_url = excluded.profile_url,
                fetched_at = excluded.fetched_at
            "#,
        )
        .bind(&player.steam_id)
        .bind(&player.persona_name)
        .bind(&player.avatar_url)
        .bind(&player.profile_url)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("플레이어 캐시 저장 실패: {e}")))?;

        Ok(())
    }

    pub async fn has_openid_nonce(
        &self,
        response_marker: &str,
        now: i64,
    ) -> Result<bool, AppError> {
        let row = sqlx::query(
            r#"
            SELECT 1 FROM openid_nonces
            WHERE nonce = ?1 AND expires_at > ?2
            LIMIT 1
            "#,
        )
        .bind(response_marker)
        .bind(now)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("OpenID nonce 조회 실패: {e}")))?;

        Ok(row.is_some())
    }

    /// Atomically record an OpenID nonce; returns `true` if newly recorded, `false` on replay.
    pub async fn consume_openid_nonce(
        &self,
        response_marker: &str,
        now: i64,
        expires_at: i64,
    ) -> Result<bool, AppError> {
        sqlx::query("DELETE FROM openid_nonces WHERE expires_at <= ?1")
            .bind(now)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("만료된 OpenID nonce 정리 실패: {e}")))?;

        let res =
            sqlx::query("INSERT OR IGNORE INTO openid_nonces (nonce, expires_at) VALUES (?1, ?2)")
                .bind(response_marker)
                .bind(expires_at)
                .execute(&self.pool)
                .await
                .map_err(|e| AppError::Internal(format!("OpenID nonce 저장 실패: {e}")))?;

        if res.rows_affected() == 0 {
            return Ok(false);
        }

        let count_row = sqlx::query("SELECT COUNT(*) AS cnt FROM openid_nonces")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("OpenID nonce 개수 조회 실패: {e}")))?;
        let count: i64 = count_row.get("cnt");
        if count > MAX_OPENID_NONCE_ROWS {
            let to_delete = count - MAX_OPENID_NONCE_ROWS;
            sqlx::query(
                r#"
                DELETE FROM openid_nonces
                WHERE nonce IN (
                    SELECT nonce FROM openid_nonces
                    WHERE nonce != ?2
                    ORDER BY expires_at ASC
                    LIMIT ?1
                )
                "#,
            )
            .bind(to_delete)
            .bind(response_marker)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("오래된 OpenID nonce 정리 실패: {e}")))?;
        }

        Ok(true)
    }

    pub async fn cache_stats(&self) -> Result<(i64, i64), AppError> {
        let row = sqlx::query(
            r#"
            SELECT
                COUNT(*) AS total_cached,
                COALESCE(SUM(CASE WHEN metacritic_score IS NOT NULL THEN 1 ELSE 0 END), 0) AS with_score
            FROM metacritic_cache
            "#,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("캐시 통계 조회 실패: {e}")))?;

        Ok((row.get("total_cached"), row.get("with_score")))
    }

    pub async fn detailed_cache_stats(&self) -> Result<CacheDetailedStats, AppError> {
        let row = sqlx::query(
            r#"
            SELECT
                COUNT(*) AS total_cached,
                COALESCE(SUM(CASE WHEN metacritic_score IS NOT NULL THEN 1 ELSE 0 END), 0) AS with_score,
                COALESCE(SUM(CASE WHEN metacritic_score IS NULL THEN 1 ELSE 0 END), 0) AS without_score,
                COALESCE(SUM(CASE WHEN COALESCE(discount_percent, 0) > 0 THEN 1 ELSE 0 END), 0) AS discounted_cached,
                MIN(fetched_at) AS oldest_fetched_at,
                MAX(fetched_at) AS newest_fetched_at
            FROM metacritic_cache
            "#,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("캐시 상세 통계 조회 실패: {e}")))?;

        let player_row = sqlx::query("SELECT COUNT(*) AS player_cached FROM player_cache")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("플레이어 캐시 통계 조회 실패: {e}")))?;

        Ok(CacheDetailedStats {
            total_cached: row.get("total_cached"),
            with_score: row.get("with_score"),
            without_score: row.get("without_score"),
            discounted_cached: row.get("discounted_cached"),
            player_cached: player_row.get("player_cached"),
            oldest_fetched_at: row.get("oldest_fetched_at"),
            newest_fetched_at: row.get("newest_fetched_at"),
        })
    }

    pub async fn purge_expired(&self, now: i64) -> Result<CachePurgeResult, AppError> {
        let deleted_metacritic = sqlx::query(
            r#"
            DELETE FROM metacritic_cache
            WHERE overview_version < ?5
               OR (COALESCE(discount_percent, 0) > 0 AND (?1 - fetched_at) > ?2)
               OR (fetch_status = 'ok' AND (?1 - fetched_at) > ?3)
               OR (fetch_status != 'ok' AND (?1 - fetched_at) > ?4)
            "#,
        )
        .bind(now)
        .bind(DISCOUNT_TTL_SECS)
        .bind(OK_TTL_SECS)
        .bind(NO_SCORE_TTL_SECS)
        .bind(CURRENT_OVERVIEW_VERSION)
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("메타크리틱 캐시 만료 정리 실패: {e}")))?;

        let deleted_players = sqlx::query("DELETE FROM player_cache WHERE (?1 - fetched_at) > ?2")
            .bind(now)
            .bind(PLAYER_TTL_SECS)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("플레이어 캐시 만료 정리 실패: {e}")))?;

        Ok(CachePurgeResult {
            deleted_metacritic: deleted_metacritic.rows_affected(),
            deleted_players: deleted_players.rows_affected(),
        })
    }
}

#[cfg(unix)]
fn ensure_secure_db_file(path: &Path) -> Result<(), AppError> {
    use std::fs::OpenOptions;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    if !path.exists() {
        match OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(path)
        {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => {
                return Err(AppError::Internal(format!(
                    "데이터베이스 파일을 생성할 수 없습니다: {e}"
                )));
            }
        }
    }
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    Ok(())
}

#[cfg(not(unix))]
fn ensure_secure_db_file(_path: &Path) -> Result<(), AppError> {
    Ok(())
}

#[cfg(unix)]
fn restrict_sqlite_file_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;

    let base = path.as_os_str().to_string_lossy();
    for candidate in [
        path.to_path_buf(),
        Path::new(&format!("{base}-wal")).to_path_buf(),
        Path::new(&format!("{base}-shm")).to_path_buf(),
    ] {
        if candidate.exists() {
            let _ = std::fs::set_permissions(&candidate, std::fs::Permissions::from_mode(0o600));
        }
    }
}

#[cfg(not(unix))]
fn restrict_sqlite_file_permissions(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cache_insert_batch_read_and_ttl_expiry() {
        let db = Db::connect(":memory:").await.expect("connect in-memory db");
        let now = 1_700_000_000;

        let ok_entry = CachedMetacritic {
            app_id: 620,
            metacritic_score: Some(95),
            metacritic_url: Some("https://www.metacritic.com/game/pc/portal-2".to_string()),
            genres: vec!["액션".to_string(), "어드벤처".to_string()],
            release_date: Some("2011년 4월 18일".to_string()),
            short_description: Some("협동 퍼즐 어드벤처 게임".to_string()),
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
            fetched_at: now - 100,
        };
        let expired_no_score = CachedMetacritic {
            app_id: 2923300,
            metacritic_score: None,
            metacritic_url: None,
            genres: vec!["인디".to_string()],
            release_date: Some("2024년 4월 23일".to_string()),
            short_description: Some("바나나 클릭 게임".to_string()),
            is_free: Some(true),
            price_formatted: Some("무료".to_string()),
            price_initial_formatted: None,
            price_final_cents: Some(0),
            discount_percent: Some(0),
            platforms: None,
            steam_review_percent: None,
            steam_review_count: None,
            steam_review_label: None,
            overview_version: CURRENT_OVERVIEW_VERSION,
            fetch_status: "no_score".to_string(),
            fetched_at: now - NO_SCORE_TTL_SECS - 1,
        };
        let legacy_version_entry = CachedMetacritic {
            app_id: 1245620,
            metacritic_score: Some(94),
            metacritic_url: None,
            genres: vec!["RPG".to_string()],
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
            overview_version: 1,
            fetch_status: "ok".to_string(),
            fetched_at: now - 10,
        };
        let fresh_no_score = CachedMetacritic {
            app_id: 1794680,
            metacritic_score: None,
            metacritic_url: None,
            genres: vec!["액션".to_string()],
            release_date: Some("2022년 10월 20일".to_string()),
            short_description: Some("생존 로그라이트".to_string()),
            is_free: Some(false),
            price_formatted: Some("₩ 5,500".to_string()),
            price_initial_formatted: None,
            price_final_cents: Some(550_000),
            discount_percent: Some(0),
            platforms: Some(Platforms {
                windows: true,
                mac: true,
                linux: false,
            }),
            steam_review_percent: Some(99),
            steam_review_count: Some(250000),
            steam_review_label: Some("압도적으로 긍정적".to_string()),
            overview_version: CURRENT_OVERVIEW_VERSION,
            fetch_status: "no_score".to_string(),
            fetched_at: now - 60,
        };

        db.upsert_metacritic(&ok_entry).await.expect("upsert ok");
        db.upsert_metacritic(&expired_no_score)
            .await
            .expect("upsert expired");
        db.upsert_metacritic(&legacy_version_entry)
            .await
            .expect("upsert legacy");
        db.upsert_metacritic(&fresh_no_score)
            .await
            .expect("upsert fresh");

        let batch = db
            .get_cached_metacritic_batch(&[620, 2923300, 1245620, 1794680, 999999], now)
            .await
            .expect("batch fetch");

        assert_eq!(batch.len(), 2);
        assert_eq!(batch.get(&620), Some(&ok_entry));
        assert_eq!(batch.get(&1794680), Some(&fresh_no_score));
        assert!(!batch.contains_key(&2923300));
        assert!(!batch.contains_key(&1245620));

        let (total_cached, with_score) = db.cache_stats().await.expect("stats");
        assert_eq!(total_cached, 4);
        assert_eq!(with_score, 2);
    }

    #[tokio::test]
    async fn discounted_entries_use_shorter_ttl() {
        let db = Db::connect(":memory:").await.expect("connect in-memory db");
        let now = 1_700_000_000;

        let discounted_expired = CachedMetacritic {
            app_id: 620,
            metacritic_score: Some(95),
            metacritic_url: None,
            genres: vec!["액션".to_string()],
            release_date: None,
            short_description: None,
            is_free: Some(false),
            price_formatted: Some("₩ 2,200".to_string()),
            price_initial_formatted: Some("₩ 11,000".to_string()),
            price_final_cents: Some(220_000),
            discount_percent: Some(80),
            platforms: None,
            steam_review_percent: None,
            steam_review_count: None,
            steam_review_label: None,
            overview_version: CURRENT_OVERVIEW_VERSION,
            fetch_status: "ok".to_string(),
            fetched_at: now - DISCOUNT_TTL_SECS - 1,
        };
        let discounted_fresh = CachedMetacritic {
            app_id: 1245620,
            fetched_at: now - 3_600,
            ..discounted_expired.clone()
        };

        db.upsert_metacritic(&discounted_expired)
            .await
            .expect("upsert expired discount");
        db.upsert_metacritic(&discounted_fresh)
            .await
            .expect("upsert fresh discount");

        let batch = db
            .get_cached_metacritic_batch(&[620, 1245620], now)
            .await
            .expect("batch");
        assert!(!batch.contains_key(&620));
        assert!(batch.contains_key(&1245620));
    }

    #[tokio::test]
    async fn migrates_legacy_v0_schema_and_caches_players() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::from_str("sqlite::memory:").unwrap())
            .await
            .expect("raw sqlite");

        sqlx::query(
            r#"
            CREATE TABLE metacritic_cache (
                app_id INTEGER PRIMARY KEY,
                metacritic_score INTEGER,
                metacritic_url TEXT,
                genres_json TEXT NOT NULL DEFAULT '[]',
                release_date TEXT,
                fetch_status TEXT NOT NULL,
                fetched_at INTEGER NOT NULL
            )
            "#,
        )
        .execute(&pool)
        .await
        .expect("create legacy table");

        sqlx::query(
            "INSERT INTO metacritic_cache (app_id, metacritic_score, fetch_status, fetched_at) VALUES (620, 95, 'ok', 1700000000)",
        )
        .execute(&pool)
        .await
        .expect("insert legacy row");

        let db = Db { pool };
        db.init_schema().await.expect("migrate schema");

        // Legacy v0 row has overview_version = 0 so it is skipped until refreshed.
        let batch = db
            .get_cached_metacritic_batch(&[620], 1_700_000_010)
            .await
            .expect("query migrated table");
        assert!(batch.is_empty());

        // Player cache TTL check
        let player = PlayerProfile {
            steam_id: "76561198012345678".to_string(),
            persona_name: "Tester".to_string(),
            avatar_url: "https://example.com/a.jpg".to_string(),
            profile_url: "https://steamcommunity.com/profiles/76561198012345678".to_string(),
            is_demo: false,
        };
        let now = 1_700_000_000;
        db.upsert_player(&player, now).await.expect("upsert player");
        assert_eq!(
            db.get_cached_player(&player.steam_id, now + 100)
                .await
                .expect("fresh player"),
            Some(player.clone())
        );
        assert_eq!(
            db.get_cached_player(&player.steam_id, now + PLAYER_TTL_SECS + 1)
                .await
                .expect("expired player"),
            None
        );
    }

    #[tokio::test]
    async fn openid_nonce_rejects_replay_and_expires() {
        let db = Db::connect(":memory:").await.expect("in-memory db");
        let now = 1_750_000_000;
        let response_marker = "2025-06-15T12:00:00Zabc123";

        assert!(!db.has_openid_nonce(response_marker, now).await.unwrap());
        assert!(db
            .consume_openid_nonce(response_marker, now, now + 300)
            .await
            .unwrap());
        assert!(db
            .has_openid_nonce(response_marker, now + 10)
            .await
            .unwrap());
        // Replay within window fails
        assert!(!db
            .consume_openid_nonce(response_marker, now + 10, now + 310)
            .await
            .unwrap());
        // After expiry, marker is pruned and can no longer be matched as active
        assert!(!db
            .has_openid_nonce(response_marker, now + 301)
            .await
            .unwrap());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn file_sqlite_db_and_wal_use_0600_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("locomotive-sec-db-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_file = dir.join("cache.db");

        let db = Db::connect(db_file.to_str().unwrap())
            .await
            .expect("connect file db");
        let _ = db.cache_stats().await.unwrap();

        let mode = std::fs::metadata(&db_file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        for suffix in ["-wal", "-shm"] {
            let aux = Path::new(&format!("{}{}", db_file.to_string_lossy(), suffix)).to_path_buf();
            if aux.exists() {
                let aux_mode = std::fs::metadata(&aux).unwrap().permissions().mode() & 0o777;
                assert_eq!(aux_mode, 0o600);
            }
        }

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn detailed_stats_on_empty_cache() {
        let db = Db::connect(":memory:").await.expect("connect in-memory db");

        let stats = db.detailed_cache_stats().await.expect("detailed stats");
        assert_eq!(stats.total_cached, 0);
        assert_eq!(stats.with_score, 0);
        assert_eq!(stats.without_score, 0);
        assert_eq!(stats.discounted_cached, 0);
        assert_eq!(stats.player_cached, 0);
        assert_eq!(stats.oldest_fetched_at, None);
        assert_eq!(stats.newest_fetched_at, None);

        let purged = db.purge_expired(1_700_000_000).await.expect("purge");
        assert_eq!(purged.deleted_metacritic, 0);
        assert_eq!(purged.deleted_players, 0);
    }

    #[tokio::test]
    async fn detailed_stats_and_purge_expired_rows() {
        let db = Db::connect(":memory:").await.expect("connect in-memory db");
        let now = 1_700_000_000;

        let base = CachedMetacritic {
            app_id: 0,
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
            overview_version: CURRENT_OVERVIEW_VERSION,
            fetch_status: "ok".to_string(),
            fetched_at: now,
        };

        // Expired discount row: purged by the short discount TTL.
        let expired_discount = CachedMetacritic {
            app_id: 620,
            metacritic_score: Some(95),
            discount_percent: Some(80),
            fetched_at: now - DISCOUNT_TTL_SECS - 1,
            ..base.clone()
        };
        // Fresh discount row: survives the purge.
        let fresh_discount = CachedMetacritic {
            app_id: 1245620,
            metacritic_score: Some(94),
            discount_percent: Some(80),
            fetched_at: now - 60,
            ..base.clone()
        };
        // Legacy overview version row: purged unconditionally.
        let legacy_row = CachedMetacritic {
            app_id: 2923300,
            metacritic_score: Some(88),
            overview_version: 1,
            fetched_at: now - 10,
            ..base.clone()
        };
        // Fresh ok row: survives the purge.
        let fresh_ok = CachedMetacritic {
            app_id: 1794680,
            metacritic_score: Some(95),
            discount_percent: Some(0),
            fetched_at: now - 30,
            ..base.clone()
        };
        // Expired no-score row: purged by the no-score TTL.
        let expired_no_score = CachedMetacritic {
            app_id: 440,
            fetch_status: "no_score".to_string(),
            fetched_at: now - NO_SCORE_TTL_SECS - 1,
            ..base.clone()
        };

        for entry in [
            &expired_discount,
            &fresh_discount,
            &legacy_row,
            &fresh_ok,
            &expired_no_score,
        ] {
            db.upsert_metacritic(entry).await.expect("upsert entry");
        }

        let player_old = PlayerProfile {
            steam_id: "76561198000000001".to_string(),
            persona_name: "Old Cache".to_string(),
            avatar_url: "https://example.com/old.jpg".to_string(),
            profile_url: "https://steamcommunity.com/profiles/76561198000000001".to_string(),
            is_demo: false,
        };
        let player_fresh = PlayerProfile {
            steam_id: "76561198000000002".to_string(),
            persona_name: "Fresh Cache".to_string(),
            avatar_url: "https://example.com/fresh.jpg".to_string(),
            profile_url: "https://steamcommunity.com/profiles/76561198000000002".to_string(),
            is_demo: false,
        };
        db.upsert_player(&player_old, now - PLAYER_TTL_SECS - 100)
            .await
            .expect("upsert old player");
        db.upsert_player(&player_fresh, now)
            .await
            .expect("upsert fresh player");

        let stats = db.detailed_cache_stats().await.expect("detailed stats");
        assert_eq!(stats.total_cached, 5);
        assert_eq!(stats.with_score, 4);
        assert_eq!(stats.without_score, 1);
        assert_eq!(stats.discounted_cached, 2);
        assert_eq!(stats.player_cached, 2);
        assert_eq!(stats.oldest_fetched_at, Some(now - NO_SCORE_TTL_SECS - 1));
        assert_eq!(stats.newest_fetched_at, Some(now - 10));

        let purged = db.purge_expired(now).await.expect("purge expired");
        assert_eq!(
            purged,
            CachePurgeResult {
                deleted_metacritic: 3,
                deleted_players: 1,
            }
        );

        // Fresh rows remain, expired rows are gone.
        let remaining = db
            .get_cached_metacritic_batch(&[620, 1245620, 2923300, 1794680, 440], now + 1)
            .await
            .expect("batch after purge");
        assert_eq!(remaining.len(), 2);
        assert!(remaining.contains_key(&1245620));
        assert!(remaining.contains_key(&1794680));
        assert!(!remaining.contains_key(&620));
        assert!(!remaining.contains_key(&2923300));
        assert!(!remaining.contains_key(&440));

        assert!(db
            .get_cached_player(&player_old.steam_id, now + 1)
            .await
            .expect("old player")
            .is_none());
        assert!(db
            .get_cached_player(&player_fresh.steam_id, now + 1)
            .await
            .expect("fresh player")
            .is_some());

        let after = db.detailed_cache_stats().await.expect("stats after purge");
        assert_eq!(after.total_cached, 2);
        assert_eq!(after.with_score, 2);
        assert_eq!(after.without_score, 0);
        assert_eq!(after.discounted_cached, 1);
        assert_eq!(after.player_cached, 1);
        assert_eq!(after.oldest_fetched_at, Some(now - 60));
        assert_eq!(after.newest_fetched_at, Some(now - 30));
    }

    #[tokio::test]
    async fn openid_nonce_rejects_replay_even_when_oldest_at_capacity() {
        let db = Db::connect(":memory:").await.expect("connect in-memory db");
        let now = 1_750_000_000i64;
        let oldest_nonce = "2025-06-15T12:00:00Zoldest";

        // Seed the oldest unexpired nonce and fill the table to MAX_OPENID_NONCE_ROWS.
        assert!(db
            .consume_openid_nonce(oldest_nonce, now, now + 100)
            .await
            .expect("consume oldest nonce"));

        let mut tx = db.pool.begin().await.expect("begin tx");
        for i in 1..MAX_OPENID_NONCE_ROWS {
            sqlx::query("INSERT INTO openid_nonces (nonce, expires_at) VALUES (?1, ?2)")
                .bind(format!("2025-06-15T12:01:00Zfill-{i}"))
                .bind(now + 300)
                .execute(&mut *tx)
                .await
                .expect("seed nonce");
        }
        tx.commit().await.expect("commit seeded nonces");

        // Replaying the oldest unexpired nonce at full capacity must still be rejected.
        let replayed = db
            .consume_openid_nonce(oldest_nonce, now + 1, now + 301)
            .await
            .expect("replay check at capacity");
        assert!(
            !replayed,
            "duplicate unexpired nonce at capacity must not be evicted and re-accepted"
        );

        // Inserting a genuinely new nonce at capacity succeeds and keeps table bounded.
        let fresh = db
            .consume_openid_nonce("2025-06-15T12:02:00Zbrandnew", now + 1, now + 302)
            .await
            .expect("consume fresh nonce at capacity");
        assert!(fresh);

        let count: i64 = sqlx::query("SELECT COUNT(*) AS cnt FROM openid_nonces")
            .fetch_one(&db.pool)
            .await
            .expect("count nonces")
            .get("cnt");
        assert_eq!(count, MAX_OPENID_NONCE_ROWS);
    }
}
