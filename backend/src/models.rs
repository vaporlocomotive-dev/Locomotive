use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerProfile {
    pub steam_id: String,
    pub persona_name: String,
    pub avatar_url: String,
    pub profile_url: String,
    pub is_demo: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PlaytimeBucket {
    Unplayed,
    UnderOneHour,
    DormantOverYear,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MetacriticStatus {
    Loaded,
    NoScore,
    Pending,
    RateLimited,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Platforms {
    pub windows: bool,
    pub mac: bool,
    pub linux: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct BacklogCriteria {
    pub max_playtime_mins: u32,
    pub dormant_days: u32,
}

impl Default for BacklogCriteria {
    fn default() -> Self {
        Self {
            max_playtime_mins: 60,
            dormant_days: 365,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacklogGame {
    pub app_id: u32,
    pub name: String,
    pub playtime_forever: u32,
    pub last_played_at: Option<i64>,
    pub is_dormant_over_year: bool,
    pub bucket: PlaytimeBucket,
    pub header_image_url: String,
    pub store_url: String,
    pub launch_url: String,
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
    pub metacritic_status: MetacriticStatus,
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacklogStats {
    pub total_owned_games: usize,
    pub unplayed_count: usize,
    pub under_one_hour_count: usize,
    pub dormant_over_year_count: usize,
    pub target_count: usize,
    pub cached_count: usize,
    pub pending_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacklogResponse {
    pub player: PlayerProfile,
    pub criteria: BacklogCriteria,
    pub stats: BacklogStats,
    pub games: Vec<BacklogGame>,
    pub pending_app_ids: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigResponse {
    pub steam_api_configured: bool,
    pub demo_available: bool,
    pub public_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthMeResponse {
    pub authenticated: bool,
    pub player: Option<PlayerProfile>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResolveSteamRequest {
    pub input: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolveSteamResponse {
    pub steam_id: String,
    pub player: PlayerProfile,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateJobRequest {
    pub app_ids: Vec<u32>,
    #[serde(default)]
    pub force_refresh: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreateJobResponse {
    pub job_id: String,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct MetacriticItemEvent {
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
    pub status: MetacriticStatus,
    pub cached: bool,
    pub completed: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobStatusEvent {
    pub state: String,
    pub message: String,
    pub retry_after_secs: Option<u64>,
    pub completed: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobDoneEvent {
    pub total: usize,
    pub loaded: usize,
    pub no_score: usize,
    pub rate_limited: usize,
    pub failed: usize,
}
