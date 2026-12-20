use std::collections::{HashMap, HashSet, VecDeque};
use std::convert::Infallible;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::response::sse::Event;
use tokio::sync::{mpsc, Mutex, OwnedSemaphorePermit, RwLock, Semaphore};
use tokio::task::JoinSet;
use tokio_stream::wrappers::ReceiverStream;
use tracing::{debug, warn};
use uuid::Uuid;

use crate::db::{now_unix_secs, CachedMetacritic, Db, CURRENT_OVERVIEW_VERSION};
use crate::error::AppError;
use crate::models::{
    JobDoneEvent, JobStatusEvent, MetacriticItemEvent, MetacriticStatus, Platforms,
};
use crate::steam::{SteamClient, SteamReviewSummary, StoreMetacriticFetch};

pub const MAX_JOB_APP_IDS: usize = 2000;
pub const MAX_ACTIVE_JOBS: usize = 64;
pub const MAX_CONCURRENT_SSE_STREAMS: usize = 8;
const JOB_TTL_SECS: u64 = 600;
const NOT_FOUND_CACHE_TTL_SECS: u64 = 3_600;
const MAX_NOT_FOUND_CACHE_ENTRIES: usize = 2_048;
const REQUEST_MIN_GAP_MS: u64 = 350;
const MAX_CONCURRENT_REQUESTS: usize = 2;
const MAX_RATE_LIMIT_RETRIES: usize = 2;

#[derive(Debug, Clone)]
pub struct PendingJob {
    pub id: String,
    pub app_ids: Vec<u32>,
    pub force_refresh: bool,
    pub owner_steam_id: Option<String>,
    pub created_at: Instant,
}

#[derive(Clone)]
pub struct MetacriticJobManager {
    jobs: Arc<RwLock<HashMap<String, PendingJob>>>,
    semaphore: Arc<Semaphore>,
    sse_semaphore: Arc<Semaphore>,
    not_found_cache: Arc<RwLock<HashMap<u32, Instant>>>,
    last_request: Arc<Mutex<Option<Instant>>>,
    cooldown_until: Arc<Mutex<Option<Instant>>>,
}

struct FetchedItem {
    app_id: u32,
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
    steam_review_percent: Option<u8>,
    steam_review_count: Option<u32>,
    steam_review_label: Option<String>,
    status: MetacriticStatus,
    cached: bool,
}

enum WorkerMessage {
    Status {
        state: String,
        message: String,
        retry_after_secs: Option<u64>,
    },
    Item(FetchedItem),
}

impl FetchedItem {
    fn from_cache(entry: &CachedMetacritic) -> Self {
        let status = if entry.metacritic_score.is_some() {
            MetacriticStatus::Loaded
        } else {
            MetacriticStatus::NoScore
        };
        Self {
            app_id: entry.app_id,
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
            status,
            cached: true,
        }
    }

    fn empty_with_status(app_id: u32, status: MetacriticStatus) -> Self {
        Self {
            app_id,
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
            status,
            cached: false,
        }
    }

    fn into_event(self, completed: usize, total: usize) -> MetacriticItemEvent {
        MetacriticItemEvent {
            app_id: self.app_id,
            metacritic_score: self.metacritic_score,
            metacritic_url: self.metacritic_url,
            genres: self.genres,
            release_date: self.release_date,
            short_description: self.short_description,
            is_free: self.is_free,
            price_formatted: self.price_formatted,
            price_initial_formatted: self.price_initial_formatted,
            price_final_cents: self.price_final_cents,
            discount_percent: self.discount_percent,
            platforms: self.platforms,
            steam_review_percent: self.steam_review_percent,
            steam_review_count: self.steam_review_count,
            steam_review_label: self.steam_review_label,
            status: self.status,
            cached: self.cached,
            completed,
            total,
        }
    }
}

struct WorkerContext {
    force_refresh: bool,
    reviews: Arc<HashMap<u32, SteamReviewSummary>>,
    db: Db,
    steam: SteamClient,
    worker_tx: mpsc::Sender<WorkerMessage>,
    sse_tx: mpsc::Sender<Result<Event, Infallible>>,
}

impl MetacriticJobManager {
    pub fn new() -> Self {
        Self {
            jobs: Arc::new(RwLock::new(HashMap::new())),
            semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_REQUESTS)),
            sse_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_SSE_STREAMS)),
            not_found_cache: Arc::new(RwLock::new(HashMap::new())),
            last_request: Arc::new(Mutex::new(None)),
            cooldown_until: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn create_job(
        &self,
        app_ids: Vec<u32>,
        force_refresh: bool,
        owner_steam_id: Option<String>,
    ) -> Result<(String, usize), AppError> {
        if app_ids.is_empty() {
            return Err(AppError::BadRequest(
                "조회할 게임의 app_ids 목록이 비어 있습니다.".to_string(),
            ));
        }
        if app_ids.len() > MAX_JOB_APP_IDS {
            return Err(AppError::BadRequest(format!(
                "한 번에 조회할 수 있는 최대 게임 수({MAX_JOB_APP_IDS}개)를 초과했습니다."
            )));
        }

        let cap = app_ids.len().min(MAX_JOB_APP_IDS);
        let mut seen = HashSet::with_capacity(cap);
        let mut deduped = Vec::with_capacity(cap);
        for app_id in app_ids {
            if seen.insert(app_id) {
                deduped.push(app_id);
            }
        }

        let job_id = Uuid::new_v4().to_string();
        let total = deduped.len();
        let now = Instant::now();
        let job = PendingJob {
            id: job_id.clone(),
            app_ids: deduped,
            force_refresh,
            owner_steam_id,
            created_at: now,
        };

        let mut jobs = self.jobs.write().await;
        jobs.retain(|_, existing| now.duration_since(existing.created_at).as_secs() < JOB_TTL_SECS);
        if jobs.len() >= MAX_ACTIVE_JOBS {
            return Err(AppError::TooManyRequests(
                "현재 대기 중인 메타크리틱 조회 작업이 너무 많습니다. 잠시 후 다시 시도해 주세요."
                    .to_string(),
            ));
        }
        jobs.insert(job_id.clone(), job);

        Ok((job_id, total))
    }

    #[cfg(test)]
    pub async fn get_job(&self, job_id: &str) -> Option<PendingJob> {
        let jobs = self.jobs.read().await;
        jobs.get(job_id).cloned()
    }

    /// Claim a non-expired job once for SSE streaming, enforcing optional owner match and SSE concurrency limits.
    pub async fn claim_job_for_stream(
        &self,
        job_id: &str,
        requester_steam_id: Option<&str>,
    ) -> Result<(PendingJob, OwnedSemaphorePermit), AppError> {
        let mut jobs = self.jobs.write().await;
        let now = Instant::now();
        jobs.retain(|_, existing| now.duration_since(existing.created_at).as_secs() < JOB_TTL_SECS);

        let Some(existing) = jobs.get(job_id) else {
            return Err(AppError::NotFound(
                "메타크리틱 조회 작업을 찾을 수 없거나 만료되었습니다.".to_string(),
            ));
        };

        if let Some(ref owner) = existing.owner_steam_id {
            if requester_steam_id != Some(owner.as_str()) {
                return Err(AppError::Forbidden(
                    "이 메타크리틱 조회 작업에 접근할 권한이 없습니다.".to_string(),
                ));
            }
        }

        let permit = Arc::clone(&self.sse_semaphore)
            .try_acquire_owned()
            .map_err(|_| {
                AppError::TooManyRequests(
                    "동시 스트리밍 연결 한도에 도달했습니다. 잠시 후 다시 시도해 주세요."
                        .to_string(),
                )
            })?;

        let job = jobs.remove(job_id).ok_or_else(|| {
            AppError::NotFound("메타크리틱 조회 작업을 찾을 수 없거나 만료되었습니다.".to_string())
        })?;
        Ok((job, permit))
    }

    async fn is_cached_not_found(&self, app_id: u32) -> bool {
        let cache = self.not_found_cache.read().await;
        cache
            .get(&app_id)
            .is_some_and(|recorded_at| recorded_at.elapsed().as_secs() < NOT_FOUND_CACHE_TTL_SECS)
    }

    async fn record_not_found(&self, app_id: u32) {
        let now = Instant::now();
        let mut cache = self.not_found_cache.write().await;
        cache.retain(|_, recorded_at| {
            now.duration_since(*recorded_at).as_secs() < NOT_FOUND_CACHE_TTL_SECS
        });
        if cache.len() >= MAX_NOT_FOUND_CACHE_ENTRIES && !cache.contains_key(&app_id) {
            if let Some(oldest_key) = cache
                .iter()
                .min_by_key(|(_, recorded_at)| *recorded_at)
                .map(|(&k, _)| k)
            {
                cache.remove(&oldest_key);
            }
        }
        cache.insert(app_id, now);
    }

    async fn record_cooldown(&self, wait_secs: u64) {
        let target = Instant::now() + Duration::from_secs(wait_secs);
        let mut guard = self.cooldown_until.lock().await;
        let should_update = match *guard {
            Some(existing) => target > existing,
            None => true,
        };
        if should_update {
            *guard = Some(target);
        }
    }

    async fn wait_rate_slot(&self, sse_tx: &mpsc::Sender<Result<Event, Infallible>>) -> bool {
        loop {
            let cooldown_target = { *self.cooldown_until.lock().await };
            let Some(target) = cooldown_target else {
                break;
            };
            let now = Instant::now();
            if target <= now {
                break;
            }
            tokio::select! {
                _ = tokio::time::sleep(target - now) => {}
                _ = sse_tx.closed() => return false,
            }
        }

        let mut guard = self.last_request.lock().await;
        let min_gap = Duration::from_millis(REQUEST_MIN_GAP_MS);
        if let Some(prev) = *guard {
            let elapsed = prev.elapsed();
            if elapsed < min_gap {
                let wait = min_gap - elapsed;
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {}
                    _ = sse_tx.closed() => return false,
                }
            }
        }
        *guard = Some(Instant::now());
        true
    }

    async fn fetch_single_app(&self, app_id: u32, ctx: &WorkerContext) -> Option<FetchedItem> {
        let review_opt = ctx.reviews.get(&app_id);
        let force_refresh = ctx.force_refresh;
        let db = &ctx.db;
        let steam = &ctx.steam;
        let worker_tx = &ctx.worker_tx;
        let sse_tx = &ctx.sse_tx;
        if !force_refresh {
            if self.is_cached_not_found(app_id).await {
                return Some(FetchedItem::empty_with_status(
                    app_id,
                    MetacriticStatus::NoScore,
                ));
            }
            if let Ok(fresh_cache) = db
                .get_cached_metacritic_batch(&[app_id], now_unix_secs())
                .await
            {
                if let Some(entry) = fresh_cache.get(&app_id) {
                    return Some(FetchedItem::from_cache(entry));
                }
            }
        }

        let mut attempt = 0usize;
        loop {
            if sse_tx.is_closed() {
                return None;
            }

            let permit = tokio::select! {
                res = self.semaphore.acquire() => match res {
                    Ok(permit) => permit,
                    Err(_) => return None,
                },
                _ = sse_tx.closed() => return None,
            };

            if !self.wait_rate_slot(sse_tx).await {
                return None;
            }

            let fetch_result = steam.fetch_app_metacritic(app_id).await;
            drop(permit);

            match fetch_result {
                Ok(StoreMetacriticFetch::RateLimited { retry_after_secs }) => {
                    if attempt < MAX_RATE_LIMIT_RETRIES {
                        attempt += 1;
                        let wait_secs = retry_after_secs.clamp(5, 30);
                        self.record_cooldown(wait_secs).await;

                        let _ = worker_tx
                            .send(WorkerMessage::Status {
                                state: "rate_limited".to_string(),
                                message: format!(
                                    "Steam Store API 요청 제한에 도달하여 {wait_secs}초 후 다시 시도합니다 ({attempt}/{MAX_RATE_LIMIT_RETRIES})..."
                                ),
                                retry_after_secs: Some(wait_secs),
                            })
                            .await;

                        tokio::select! {
                            _ = tokio::time::sleep(Duration::from_secs(wait_secs)) => {}
                            _ = sse_tx.closed() => return None,
                        }
                        continue;
                    }

                    return Some(FetchedItem::empty_with_status(
                        app_id,
                        MetacriticStatus::RateLimited,
                    ));
                }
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
                }) => {
                    let fetch_status = if metacritic_score.is_some() {
                        "ok"
                    } else {
                        "no_score"
                    };
                    let status = if metacritic_score.is_some() {
                        MetacriticStatus::Loaded
                    } else {
                        MetacriticStatus::NoScore
                    };

                    let steam_review_percent = review_opt.map(|r| r.percent_positive);
                    let steam_review_count = review_opt.map(|r| r.review_count);
                    let steam_review_label = review_opt.map(|r| r.review_score_label.clone());

                    let cache_entry = CachedMetacritic {
                        app_id,
                        metacritic_score,
                        metacritic_url: metacritic_url.clone(),
                        genres: genres.clone(),
                        release_date: release_date.clone(),
                        short_description: short_description.clone(),
                        is_free,
                        price_formatted: price_formatted.clone(),
                        price_initial_formatted: price_initial_formatted.clone(),
                        price_final_cents,
                        discount_percent,
                        platforms,
                        steam_review_percent,
                        steam_review_count,
                        steam_review_label: steam_review_label.clone(),
                        overview_version: CURRENT_OVERVIEW_VERSION,
                        fetch_status: fetch_status.to_string(),
                        fetched_at: now_unix_secs(),
                    };
                    if let Err(err) = db.upsert_metacritic(&cache_entry).await {
                        warn!("Failed to cache metacritic for app_id={app_id}: {:?}", err);
                    }

                    return Some(FetchedItem {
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
                        status,
                        cached: false,
                    });
                }
                Ok(StoreMetacriticFetch::NotFound) => {
                    // Keep negative lookups in a bounded in-memory cache rather than growing SQLite disk unboundedly.
                    self.record_not_found(app_id).await;
                    let steam_review_percent = review_opt.map(|r| r.percent_positive);
                    let steam_review_count = review_opt.map(|r| r.review_count);
                    let steam_review_label = review_opt.map(|r| r.review_score_label.clone());
                    return Some(FetchedItem {
                        steam_review_percent,
                        steam_review_count,
                        steam_review_label,
                        ..FetchedItem::empty_with_status(app_id, MetacriticStatus::NoScore)
                    });
                }
                Err(err) => {
                    warn!("Metacritic lookup failed for app_id={app_id}: {:?}", err);
                    return Some(FetchedItem::empty_with_status(
                        app_id,
                        MetacriticStatus::Error,
                    ));
                }
            }
        }
    }

    pub fn stream_job(
        &self,
        job: PendingJob,
        sse_permit: OwnedSemaphorePermit,
        db: Db,
        steam: SteamClient,
    ) -> ReceiverStream<Result<Event, Infallible>> {
        let (tx, rx) = mpsc::channel::<Result<Event, Infallible>>(64);
        let manager = self.clone();

        tokio::spawn(async move {
            let _sse_permit = sse_permit;
            let total = job.app_ids.len();
            debug!(
                job_id = %job.id,
                total,
                force_refresh = job.force_refresh,
                "Starting metacritic job stream"
            );
            let mut completed = 0usize;
            let mut loaded = 0usize;
            let mut no_score = 0usize;
            let mut rate_limited = 0usize;
            let mut failed = 0usize;

            let now = now_unix_secs();
            let cached_map = if job.force_refresh {
                HashMap::new()
            } else {
                db.get_cached_metacritic_batch(&job.app_ids, now)
                    .await
                    .unwrap_or_default()
            };

            let mut uncached_ids = VecDeque::new();
            for &app_id in &job.app_ids {
                if tx.is_closed() {
                    return;
                }
                if let Some(entry) = cached_map.get(&app_id) {
                    completed += 1;
                    let item = FetchedItem::from_cache(entry);
                    match item.status {
                        MetacriticStatus::Loaded => loaded += 1,
                        MetacriticStatus::NoScore => no_score += 1,
                        MetacriticStatus::RateLimited => rate_limited += 1,
                        MetacriticStatus::Error => failed += 1,
                        MetacriticStatus::Pending => {}
                    }
                    let payload = item.into_event(completed, total);
                    if send_json_event(&tx, "item", &payload).await.is_err() {
                        return;
                    }
                } else {
                    uncached_ids.push_back(app_id);
                }
            }

            if !uncached_ids.is_empty() {
                let uncached_slice: Vec<u32> = uncached_ids.iter().copied().collect();
                let reviews_map = tokio::select! {
                    biased;
                    _ = tx.closed() => return,
                    map = steam.fetch_steam_reviews_batch(&uncached_slice) => Arc::new(map),
                };

                let worker_count = MAX_CONCURRENT_REQUESTS.min(uncached_ids.len());
                let queue = Arc::new(Mutex::new(uncached_ids));
                let (worker_tx, mut worker_rx) = mpsc::channel::<WorkerMessage>(32);
                let mut workers = JoinSet::new();

                for _ in 0..worker_count {
                    let q = Arc::clone(&queue);
                    let mgr = manager.clone();
                    let ctx = WorkerContext {
                        force_refresh: job.force_refresh,
                        reviews: Arc::clone(&reviews_map),
                        db: db.clone(),
                        steam: steam.clone(),
                        worker_tx: worker_tx.clone(),
                        sse_tx: tx.clone(),
                    };

                    workers.spawn(async move {
                        loop {
                            if ctx.sse_tx.is_closed() {
                                break;
                            }
                            let next_id = { q.lock().await.pop_front() };
                            let Some(app_id) = next_id else {
                                break;
                            };

                            let Some(item) = mgr.fetch_single_app(app_id, &ctx).await else {
                                break;
                            };

                            if ctx.worker_tx.send(WorkerMessage::Item(item)).await.is_err() {
                                break;
                            }
                        }
                    });
                }
                drop(worker_tx);

                loop {
                    let msg = tokio::select! {
                        biased;
                        _ = tx.closed() => {
                            workers.abort_all();
                            return;
                        }
                        maybe_msg = worker_rx.recv() => maybe_msg,
                    };

                    let Some(msg) = msg else {
                        break;
                    };

                    match msg {
                        WorkerMessage::Status {
                            state,
                            message,
                            retry_after_secs,
                        } => {
                            let status_payload = JobStatusEvent {
                                state,
                                message,
                                retry_after_secs,
                                completed,
                                total,
                            };
                            if send_json_event(&tx, "status", &status_payload)
                                .await
                                .is_err()
                            {
                                workers.abort_all();
                                return;
                            }
                        }
                        WorkerMessage::Item(item) => {
                            completed += 1;
                            match item.status {
                                MetacriticStatus::Loaded => loaded += 1,
                                MetacriticStatus::NoScore => no_score += 1,
                                MetacriticStatus::RateLimited => rate_limited += 1,
                                MetacriticStatus::Error => failed += 1,
                                MetacriticStatus::Pending => {}
                            }
                            let payload = item.into_event(completed, total);
                            if send_json_event(&tx, "item", &payload).await.is_err() {
                                workers.abort_all();
                                return;
                            }
                        }
                    }
                }

                while workers.join_next().await.is_some() {}
            }

            if !tx.is_closed() {
                let done_payload = JobDoneEvent {
                    total,
                    loaded,
                    no_score,
                    rate_limited,
                    failed,
                };
                let _ = send_json_event(&tx, "done", &done_payload).await;
            }
        });

        ReceiverStream::new(rx)
    }
}

async fn send_json_event<T: serde::Serialize>(
    tx: &mpsc::Sender<Result<Event, Infallible>>,
    event_name: &str,
    payload: &T,
) -> Result<(), ()> {
    let json = serde_json::to_string(payload).map_err(|_| ())?;
    let event = Event::default().event(event_name).data(json);
    tx.send(Ok(event)).await.map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn enforces_app_id_limit_active_job_cap_single_use_and_ownership() {
        let mgr = MetacriticJobManager::new();

        // Reject oversized app_ids list before storing
        let oversized: Vec<u32> = (1..=(MAX_JOB_APP_IDS as u32 + 1)).collect();
        let err = mgr.create_job(oversized, false, None).await.unwrap_err();
        assert_eq!(err.code(), "BAD_REQUEST");

        // Owner isolation + single-use claim
        let (owned_id, _) = mgr
            .create_job(vec![620], true, Some("76561198012345678".to_string()))
            .await
            .unwrap();
        let forbidden = mgr
            .claim_job_for_stream(&owned_id, Some("76561198999999999"))
            .await
            .unwrap_err();
        assert_eq!(forbidden.code(), "FORBIDDEN");

        let (_job, permit) = mgr
            .claim_job_for_stream(&owned_id, Some("76561198012345678"))
            .await
            .unwrap();
        // Second claim on same job_id fails (single-use prevents SSE replay fan-out)
        let replay = mgr
            .claim_job_for_stream(&owned_id, Some("76561198012345678"))
            .await
            .unwrap_err();
        assert_eq!(replay.code(), "NOT_FOUND");
        drop(permit);

        // Active job table cap
        for i in 0..MAX_ACTIVE_JOBS {
            mgr.create_job(vec![(i + 1) as u32], false, None)
                .await
                .unwrap();
        }
        let capped = mgr.create_job(vec![9999], false, None).await.unwrap_err();
        assert_eq!(capped.code(), "TOO_MANY_REQUESTS");
    }

    #[tokio::test]
    async fn enforces_job_ttl_and_concurrent_sse_stream_limit() {
        let mgr = MetacriticJobManager::new();

        // Expired job cannot be claimed even if create_job hasn't run again
        let expired_id = "expired-job".to_string();
        {
            let mut jobs = mgr.jobs.write().await;
            jobs.insert(
                expired_id.clone(),
                PendingJob {
                    id: expired_id.clone(),
                    app_ids: vec![620],
                    force_refresh: false,
                    owner_steam_id: None,
                    created_at: Instant::now() - Duration::from_secs(JOB_TTL_SECS + 5),
                },
            );
        }
        let expired_err = mgr
            .claim_job_for_stream(&expired_id, None)
            .await
            .unwrap_err();
        assert_eq!(expired_err.code(), "NOT_FOUND");

        // Concurrent SSE stream cap
        let mut permits = Vec::new();
        for i in 0..MAX_CONCURRENT_SSE_STREAMS {
            let (id, _) = mgr
                .create_job(vec![(i + 1) as u32], false, None)
                .await
                .unwrap();
            let (_, permit) = mgr.claim_job_for_stream(&id, None).await.unwrap();
            permits.push(permit);
        }
        let (extra_id, _) = mgr.create_job(vec![777], false, None).await.unwrap();
        let sse_err = mgr.claim_job_for_stream(&extra_id, None).await.unwrap_err();
        assert_eq!(sse_err.code(), "TOO_MANY_REQUESTS");
        drop(permits);
    }

    #[tokio::test]
    async fn negative_not_found_cache_is_bounded() {
        let mgr = MetacriticJobManager::new();
        for id in 1..=(MAX_NOT_FOUND_CACHE_ENTRIES as u32 + 25) {
            mgr.record_not_found(id).await;
        }
        let len = mgr.not_found_cache.read().await.len();
        assert!(len <= MAX_NOT_FOUND_CACHE_ENTRIES);
        assert!(
            mgr.is_cached_not_found(MAX_NOT_FOUND_CACHE_ENTRIES as u32 + 25)
                .await
        );
    }

    #[tokio::test]
    async fn create_job_dedups_app_ids_preserving_order() {
        let manager = MetacriticJobManager::new();

        let (job_id, total) = manager
            .create_job(vec![7, 3, 7, 9, 3, 11], false, None)
            .await
            .unwrap();
        assert_eq!(total, 4);
        let job = manager.get_job(&job_id).await.expect("job stored");
        assert_eq!(job.app_ids, vec![7, 3, 9, 11]);
        assert!(!job.force_refresh);

        // Empty app_ids are rejected outright.
        let empty = manager.create_job(Vec::new(), true, None).await;
        assert_eq!(empty.unwrap_err().code(), "BAD_REQUEST");
    }
}
