export interface PlayerProfile {
  steam_id: string;
  persona_name: string;
  avatar_url: string;
  profile_url: string;
  is_demo: boolean;
}

export type PlaytimeBucket = 'unplayed' | 'under_one_hour' | 'dormant_over_year';

export type MetacriticStatus =
  | 'loaded'
  | 'no_score'
  | 'pending'
  | 'rate_limited'
  | 'error';

export interface Platforms {
  windows: boolean;
  mac: boolean;
  linux: boolean;
}

export interface BacklogCriteria {
  max_playtime_mins: number;
  dormant_days: number;
}

export interface BacklogGame {
  app_id: number;
  name: string;
  playtime_forever: number;
  last_played_at: number | null;
  is_dormant_over_year: boolean;
  bucket: PlaytimeBucket;
  header_image_url: string;
  store_url: string;
  launch_url: string;
  metacritic_score: number | null;
  metacritic_url: string | null;
  genres: string[];
  release_date: string | null;
  short_description: string | null;
  is_free: boolean | null;
  price_formatted: string | null;
  price_initial_formatted: string | null;
  price_final_cents: number | null;
  discount_percent: number | null;
  platforms: Platforms | null;
  steam_review_percent: number | null;
  steam_review_count: number | null;
  steam_review_label: string | null;
  metacritic_status: MetacriticStatus;
  cached: boolean;
}

export interface BacklogStats {
  total_owned_games: number;
  unplayed_count: number;
  under_one_hour_count: number;
  dormant_over_year_count: number;
  target_count: number;
  cached_count: number;
  pending_count: number;
}

export interface BacklogResponse {
  player: PlayerProfile;
  criteria: BacklogCriteria;
  stats: BacklogStats;
  games: BacklogGame[];
  pending_app_ids: number[];
}

export interface ConfigResponse {
  steam_api_configured: boolean;
  demo_available: boolean;
  public_url: string;
}

export interface AuthMeResponse {
  authenticated: boolean;
  player: PlayerProfile | null;
}

export interface CreateJobResponse {
  job_id: string;
  total: number;
}

export interface MetacriticItemEvent {
  app_id: number;
  metacritic_score: number | null;
  metacritic_url: string | null;
  genres: string[];
  release_date: string | null;
  short_description: string | null;
  is_free: boolean | null;
  price_formatted: string | null;
  price_initial_formatted: string | null;
  price_final_cents: number | null;
  discount_percent: number | null;
  platforms: Platforms | null;
  steam_review_percent: number | null;
  steam_review_count: number | null;
  steam_review_label: string | null;
  status: MetacriticStatus;
  cached: boolean;
  completed: number;
  total: number;
}

export interface JobStatusEvent {
  state: string;
  message: string;
  retry_after_secs: number | null;
  completed: number;
  total: number;
}

export interface JobDoneEvent {
  total: number;
  loaded: number;
  no_score: number;
  rate_limited: number;
  failed: number;
}

export type SortOption =
  | 'treasure_desc'
  | 'metacritic_desc'
  | 'metacritic_asc'
  | 'steam_review_desc'
  | 'price_desc'
  | 'price_asc'
  | 'last_played_asc'
  | 'playtime_asc'
  | 'playtime_desc'
  | 'name_asc';

export type BucketFilter = 'all' | PlaytimeBucket;

export type ViewMode = 'grid' | 'table';

export interface CacheDetailedStats {
  total_cached: number;
  with_score: number;
  without_score: number;
  discounted_cached: number;
  player_cached: number;
  oldest_fetched_at: number | null;
  newest_fetched_at: number | null;
}

export interface CachePurgeResult {
  deleted_metacritic: number;
  deleted_players: number;
}
