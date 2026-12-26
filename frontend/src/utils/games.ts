import { formatLastPlayed, formatPlaytime } from '../format.ts';
import type {
  BacklogCriteria,
  BacklogGame,
  BucketFilter,
  Platforms,
  SortOption,
} from '../types.ts';
import { sanitizeSteamStoreUrl } from './url.ts';

export type PriceFilter = 'all' | 'paid' | 'free' | 'discounted';
export type PlatformFilter = 'all' | 'windows' | 'mac' | 'linux';
export type ScoreTierFilter =
  | 'all'
  | '90plus'
  | '80to89'
  | '75to79'
  | '50to74'
  | 'under50'
  | 'no_score';

export interface GameFilterOptions {
  bucketFilter: BucketFilter;
  searchQuery: string;
  onlyWithScore: boolean;
  onlyMustPlay: boolean;
  priceFilter: PriceFilter;
  platformFilter: PlatformFilter;
  scoreTierFilter: ScoreTierFilter;
  selectedGenre: string;
  onlyBookmarked: boolean;
  showHidden: boolean;
  onlyHiddenGems: boolean;
  sortBy: SortOption;
  maxPlaytimeMins?: number;
}

export const RESET_BACKLOG_FILTERS = {
  bucketFilter: 'all' as BucketFilter,
  searchQuery: '',
  selectedGenre: '',
  priceFilter: 'all' as PriceFilter,
  platformFilter: 'all' as PlatformFilter,
  scoreTierFilter: 'all' as ScoreTierFilter,
  onlyWithScore: false,
  onlyMustPlay: false,
  onlyHiddenGems: false,
  onlyBookmarked: false,
  showHidden: false,
};

export function normalizeBacklogCriteria(
  rawPlaytimeMins: string,
  rawDormantDays: string,
): BacklogCriteria {
  const trimmedMins = rawPlaytimeMins.trim();
  const parsedMins = trimmedMins === '' ? NaN : Number(trimmedMins);
  const maxPlaytimeMins = Number.isFinite(parsedMins)
    ? Math.max(0, Math.min(600, Math.round(parsedMins)))
    : 0;

  const trimmedDays = rawDormantDays.trim();
  const parsedDays = trimmedDays === '' ? NaN : Number(trimmedDays);
  const dormantDays = Number.isFinite(parsedDays)
    ? Math.max(30, Math.min(3650, Math.round(parsedDays)))
    : 365;

  return {
    max_playtime_mins: maxPlaytimeMins,
    dormant_days: dormantDays,
  };
}

export interface GenreInsight {
  genre: string;
  count: number;
  avgScore: number | null;
}

export interface ScoreTierCounts {
  tier90Plus: number;
  tier80To89: number;
  tier75To79: number;
  tier50To74: number;
  tierUnder50: number;
  noScore: number;
}

export interface LibraryInsights {
  scoreTiers: ScoreTierCounts;
  topGenres: GenreInsight[];
  mustPlayCount: number;
  mustPlayUnplayedCount: number;
  mustPlayValueKrw: number;
  steamHiddenGemsCount: number;
}

function compareByNullableNumber(
  aVal: number | null,
  bVal: number | null,
  descending: boolean,
): number {
  if (aVal !== null && bVal !== null) {
    return descending ? bVal - aVal : aVal - bVal;
  }
  if (aVal !== null) return -1;
  if (bVal !== null) return 1;
  return 0;
}

export function computeTreasureScore(game: BacklogGame): number | null {
  const mc = game.metacritic_score;
  const sr = game.steam_review_percent;
  if (mc === null && sr === null) return null;

  let base: number;
  if (mc !== null && sr !== null) {
    base = mc * 0.6 + sr * 0.4;
  } else if (mc !== null) {
    base = mc;
  } else {
    base = sr! * ((game.steam_review_count ?? 0) >= 100 ? 0.96 : 0.9);
  }

  const bonus = game.playtime_forever === 0 ? 2 : game.is_dormant_over_year ? 1 : 0;
  return Math.min(100, Math.round((base + bonus) * 10) / 10);
}

export function compareGames(a: BacklogGame, b: BacklogGame, sortBy: SortOption): number {
  switch (sortBy) {
    case 'treasure_desc': {
      const scoreDiff = compareByNullableNumber(
        computeTreasureScore(a),
        computeTreasureScore(b),
        true,
      );
      if (scoreDiff !== 0) return scoreDiff;
      const mcDiff = compareByNullableNumber(a.metacritic_score, b.metacritic_score, true);
      if (mcDiff !== 0) return mcDiff;
      const srDiff = compareByNullableNumber(a.steam_review_percent, b.steam_review_percent, true);
      return srDiff !== 0 ? srDiff : a.name.localeCompare(b.name);
    }
    case 'metacritic_desc': {
      const diff = compareByNullableNumber(a.metacritic_score, b.metacritic_score, true);
      return diff !== 0 ? diff : a.name.localeCompare(b.name);
    }
    case 'metacritic_asc': {
      const diff = compareByNullableNumber(a.metacritic_score, b.metacritic_score, false);
      return diff !== 0 ? diff : a.name.localeCompare(b.name);
    }
    case 'steam_review_desc': {
      const pctDiff = compareByNullableNumber(
        a.steam_review_percent,
        b.steam_review_percent,
        true,
      );
      if (pctDiff !== 0) return pctDiff;
      const cntDiff = compareByNullableNumber(
        a.steam_review_count,
        b.steam_review_count,
        true,
      );
      if (cntDiff !== 0) return cntDiff;
      const scoreDiff = compareByNullableNumber(a.metacritic_score, b.metacritic_score, true);
      return scoreDiff !== 0 ? scoreDiff : a.name.localeCompare(b.name);
    }
    case 'price_desc': {
      const priceDiff = compareByNullableNumber(a.price_final_cents, b.price_final_cents, true);
      if (priceDiff !== 0) return priceDiff;
      const scoreDiff = compareByNullableNumber(a.metacritic_score, b.metacritic_score, true);
      return scoreDiff !== 0 ? scoreDiff : a.name.localeCompare(b.name);
    }
    case 'price_asc': {
      const priceDiff = compareByNullableNumber(a.price_final_cents, b.price_final_cents, false);
      if (priceDiff !== 0) return priceDiff;
      const scoreDiff = compareByNullableNumber(a.metacritic_score, b.metacritic_score, true);
      return scoreDiff !== 0 ? scoreDiff : a.name.localeCompare(b.name);
    }
    case 'last_played_asc': {
      const aPlayed = a.playtime_forever > 0;
      const bPlayed = b.playtime_forever > 0;
      if (aPlayed !== bPlayed) return aPlayed ? -1 : 1;
      if (aPlayed && bPlayed) {
        const aTs = a.last_played_at ?? 0;
        const bTs = b.last_played_at ?? 0;
        if (aTs !== bTs) return aTs - bTs;
      }
      const scoreDiff = compareByNullableNumber(a.metacritic_score, b.metacritic_score, true);
      return scoreDiff !== 0 ? scoreDiff : a.name.localeCompare(b.name);
    }
    case 'playtime_asc':
      if (a.playtime_forever !== b.playtime_forever) {
        return a.playtime_forever - b.playtime_forever;
      }
      return a.name.localeCompare(b.name);
    case 'playtime_desc':
      if (b.playtime_forever !== a.playtime_forever) {
        return b.playtime_forever - a.playtime_forever;
      }
      return a.name.localeCompare(b.name);
    case 'name_asc':
      return a.name.localeCompare(b.name);
  }
}

function matchesScoreTier(score: number | null, tier: ScoreTierFilter): boolean {
  switch (tier) {
    case 'all':
      return true;
    case '90plus':
      return score !== null && score >= 90;
    case '80to89':
      return score !== null && score >= 80 && score <= 89;
    case '75to79':
      return score !== null && score >= 75 && score <= 79;
    case '50to74':
      return score !== null && score >= 50 && score <= 74;
    case 'under50':
      return score !== null && score < 50;
    case 'no_score':
      return score === null;
  }
}

function matchesPlatform(platforms: Platforms | null, filter: PlatformFilter): boolean {
  if (filter === 'all') return true;
  if (!platforms) return false;
  return platforms[filter];
}

export function filterAndSortGames(
  games: BacklogGame[],
  options: GameFilterOptions,
  bookmarkedIds: ReadonlySet<number>,
  hiddenIds: ReadonlySet<number>,
): BacklogGame[] {
  const normalizedSearch = options.searchQuery.trim().toLowerCase();
  const maxPlaytime = options.maxPlaytimeMins ?? 60;

  return games
    .filter((game) => {
      if (!options.showHidden && hiddenIds.has(game.app_id)) {
        return false;
      }
      if (options.onlyHiddenGems) {
        if (game.metacritic_score !== null || (game.steam_review_percent ?? 0) < 85) {
          return false;
        }
      }
      if (options.onlyBookmarked && !bookmarkedIds.has(game.app_id)) {
        return false;
      }
      if (options.bucketFilter === 'unplayed' && game.playtime_forever !== 0) {
        return false;
      }
      if (
        options.bucketFilter === 'under_one_hour' &&
        (game.playtime_forever < 1 || game.playtime_forever > maxPlaytime)
      ) {
        return false;
      }
      if (options.bucketFilter === 'dormant_over_year' && !game.is_dormant_over_year) {
        return false;
      }
      if (normalizedSearch) {
        const matchesName = game.name.toLowerCase().includes(normalizedSearch);
        const matchesGenre = game.genres.some((genre) =>
          genre.toLowerCase().includes(normalizedSearch),
        );
        const matchesDescription = (game.short_description ?? '')
          .toLowerCase()
          .includes(normalizedSearch);
        if (!matchesName && !matchesGenre && !matchesDescription) {
          return false;
        }
      }
      if (options.onlyWithScore && game.metacritic_score === null) {
        return false;
      }
      if (
        options.onlyMustPlay &&
        (game.metacritic_score === null || game.metacritic_score < 80)
      ) {
        return false;
      }
      if (!matchesScoreTier(game.metacritic_score, options.scoreTierFilter)) {
        return false;
      }
      if (!matchesPlatform(game.platforms, options.platformFilter)) {
        return false;
      }
      if (options.priceFilter === 'paid') {
        const isPaid =
          game.is_free === false || (game.price_final_cents !== null && game.price_final_cents > 0);
        if (!isPaid) return false;
      } else if (options.priceFilter === 'free') {
        if (game.is_free !== true) return false;
      } else if (options.priceFilter === 'discounted') {
        if ((game.discount_percent ?? 0) <= 0) return false;
      }
      if (options.selectedGenre && !game.genres.includes(options.selectedGenre)) {
        return false;
      }
      return true;
    })
    .sort((a, b) => compareGames(a, b, options.sortBy));
}

export function computeLibraryInsights(games: BacklogGame[]): LibraryInsights {
  const scoreTiers: ScoreTierCounts = {
    tier90Plus: 0,
    tier80To89: 0,
    tier75To79: 0,
    tier50To74: 0,
    tierUnder50: 0,
    noScore: 0,
  };

  let mustPlayCount = 0;
  let mustPlayUnplayedCount = 0;
  let mustPlayValueCents = 0;
  let steamHiddenGemsCount = 0;

  const genreMap = new Map<string, { count: number; scoreSum: number; scoreCount: number }>();

  for (const game of games) {
    const s = game.metacritic_score;
    if (s === null) {
      scoreTiers.noScore += 1;
      if ((game.steam_review_percent ?? 0) >= 85) {
        steamHiddenGemsCount += 1;
      }
    } else if (s >= 90) {
      scoreTiers.tier90Plus += 1;
    } else if (s >= 80) {
      scoreTiers.tier80To89 += 1;
    } else if (s >= 75) {
      scoreTiers.tier75To79 += 1;
    } else if (s >= 50) {
      scoreTiers.tier50To74 += 1;
    } else {
      scoreTiers.tierUnder50 += 1;
    }

    if (s !== null && s >= 80) {
      mustPlayCount += 1;
      if (game.playtime_forever === 0) {
        mustPlayUnplayedCount += 1;
      }
      if (game.price_final_cents !== null) {
        mustPlayValueCents += game.price_final_cents;
      }
    }

    for (const genre of game.genres) {
      const existing = genreMap.get(genre) ?? { count: 0, scoreSum: 0, scoreCount: 0 };
      existing.count += 1;
      if (s !== null) {
        existing.scoreSum += s;
        existing.scoreCount += 1;
      }
      genreMap.set(genre, existing);
    }
  }

  const topGenres: GenreInsight[] = Array.from(genreMap.entries())
    .map(([genre, agg]) => ({
      genre,
      count: agg.count,
      avgScore: agg.scoreCount > 0 ? Math.round(agg.scoreSum / agg.scoreCount) : null,
    }))
    .sort((a, b) => {
      if (b.count !== a.count) return b.count - a.count;
      const scoreDiff = compareByNullableNumber(a.avgScore, b.avgScore, true);
      return scoreDiff !== 0 ? scoreDiff : a.genre.localeCompare(b.genre);
    })
    .slice(0, 6);

  return {
    scoreTiers,
    topGenres,
    mustPlayCount,
    mustPlayUnplayedCount,
    mustPlayValueKrw: Math.round(mustPlayValueCents / 100),
    steamHiddenGemsCount,
  };
}

export function buildInsightsShareText(
  personaName: string,
  totalOwned: number,
  targetCount: number,
  insights: LibraryInsights,
  topGame: BacklogGame | null,
): string {
  const lines = [
    `[내 라이브러리에서 보물찾기] ${personaName} 리포트`,
    `- 전체 보유 ${totalOwned.toLocaleString('ko-KR')}개 중 탐색 대상 ${targetCount.toLocaleString('ko-KR')}개`,
    `- 80점+ 명작 ${insights.mustPlayCount}개 (미플레이 ${insights.mustPlayUnplayedCount}개, 현재 상점가 합계 ₩ ${insights.mustPlayValueKrw.toLocaleString('ko-KR')})`,
    `- 메타크리틱 미등록 Steam 85%+ 숨은 보물 ${insights.steamHiddenGemsCount}개`,
  ];

  if (topGame && topGame.metacritic_score !== null) {
    lines.push(`- 최고 메타크리틱 보물: ${topGame.name} (${topGame.metacritic_score}점)`);
  }
  if (insights.topGenres.length > 0) {
    const genreText = insights.topGenres
      .slice(0, 3)
      .map((g) => `${g.genre}(${g.count})`)
      .join(', ');
    lines.push(`- 주요 잠든 장르: ${genreText}`);
  }
  return lines.join('\n');
}

export function pickTreasureGame(
  candidates: BacklogGame[],
  preferHighScore: boolean,
  excludeAppId?: number | null,
  rng: () => number = Math.random,
): BacklogGame | null {
  if (candidates.length === 0) return null;

  const pool =
    excludeAppId !== undefined && excludeAppId !== null && candidates.length > 1
      ? candidates.filter((g) => g.app_id !== excludeAppId)
      : candidates;

  if (!preferHighScore) {
    const idx = Math.min(pool.length - 1, Math.floor(rng() * pool.length));
    return pool[idx];
  }

  const weights = pool.map((g) => {
    const score = g.metacritic_score;
    if (score === null) return (g.steam_review_percent ?? 0) >= 85 ? 2 : 1;
    if (score >= 85) return 5;
    if (score >= 75) return 3;
    return 2;
  });

  const totalWeight = weights.reduce((acc, w) => acc + w, 0);
  let target = rng() * totalWeight;
  for (let i = 0; i < pool.length; i += 1) {
    target -= weights[i];
    if (target <= 0) {
      return pool[i];
    }
  }
  return pool[pool.length - 1];
}

function escapeCsvCell(value: string): string {
  // Neutralize spreadsheet formula injection (CSV/DDE injection), including leading whitespace/tab/CR/LF
  const safe = /^(?:[\s]*[=+\-@]|[\t\r])/.test(value) ? `'${value}` : value;
  if (/[",\r\n]/.test(safe)) {
    return `"${safe.replace(/"/g, '""')}"`;
  }
  return safe;
}

function escapeMarkdownText(value: string): string {
  return value.replace(/[\r\n]+/g, ' ').replace(/([\\[\]()*`<>])/g, '\\$1');
}

function bucketLabel(game: BacklogGame, maxPlaytimeMins = 60): string {
  if (game.playtime_forever === 0) return '미플레이';
  if (game.playtime_forever <= maxPlaytimeMins) {
    return game.is_dormant_over_year
      ? `${maxPlaytimeMins}분 이하 + 장기 미접속`
      : `${maxPlaytimeMins}분 이하`;
  }
  return '장기 미접속';
}

export function formatPlatformsList(platforms: Platforms | null): string {
  if (!platforms) return '';
  const list: string[] = [];
  if (platforms.windows) list.push('Windows');
  if (platforms.mac) list.push('macOS');
  if (platforms.linux) list.push('Linux');
  return list.join(' / ');
}

export function buildGamesCsv(
  games: BacklogGame[],
  nowSecs?: number,
  maxPlaytimeMins = 60,
): string {
  const header = [
    '제목',
    'AppID',
    '플레이시간(분)',
    '구분',
    '마지막플레이',
    '메타크리틱',
    'Steam평가(%)',
    'Steam평가등급',
    '가격',
    '할인율(%)',
    '장르',
    '지원OS',
    '출시일',
    'Steam상점',
  ]
    .map(escapeCsvCell)
    .join(',');

  const rows = games.map((game) => {
    const lastPlayed = formatLastPlayed(game.last_played_at, game.playtime_forever, nowSecs) ?? '';
    return [
      game.name,
      String(game.app_id),
      String(game.playtime_forever),
      bucketLabel(game, maxPlaytimeMins),
      lastPlayed,
      game.metacritic_score !== null ? String(game.metacritic_score) : '',
      game.steam_review_percent !== null ? String(game.steam_review_percent) : '',
      game.steam_review_label ?? '',
      game.price_formatted ?? (game.is_free ? '무료' : ''),
      game.discount_percent !== null ? String(game.discount_percent) : '',
      game.genres.join(' / '),
      formatPlatformsList(game.platforms),
      game.release_date ?? '',
      sanitizeSteamStoreUrl(game.store_url) ?? '',
    ]
      .map(escapeCsvCell)
      .join(',');
  });

  return `\uFEFF${[header, ...rows].join('\r\n')}`;
}

export function buildGamesMarkdown(games: BacklogGame[], personaName: string): string {
  const safePersona = escapeMarkdownText(personaName);
  const lines = [
    `## ${safePersona} — 내 라이브러리에서 보물찾기 (${games.length}개)`,
    '',
  ];

  for (const game of games) {
    const safeName = escapeMarkdownText(game.name);
    const safeUrl = sanitizeSteamStoreUrl(game.store_url);
    const titlePart = safeUrl ? `**[${safeName}](${safeUrl})**` : `**${safeName}**`;
    const score = game.metacritic_score !== null ? `메타크리틱 ${game.metacritic_score}` : '점수 없음';
    const steamReview =
      game.steam_review_percent !== null
        ? ` · Steam ${game.steam_review_percent}%`
        : '';
    const playtime = formatPlaytime(game.playtime_forever, true);
    const price = escapeMarkdownText(
      game.price_formatted ?? (game.is_free ? '무료' : '가격 정보 없음'),
    );
    const genres = game.genres.length > 0 ? ` · ${game.genres.slice(0, 3).map(escapeMarkdownText).join(', ')}` : '';
    lines.push(`- ${titlePart} — ${score}${steamReview} · ${playtime} · ${price}${genres}`);
  }

  return lines.join('\n');
}

export function shouldActivateCardOnKeyDown(event: {
  key: string;
  target: unknown;
  currentTarget: unknown;
}): boolean {
  if (event.target !== event.currentTarget) return false;
  return event.key === 'Enter' || event.key === ' ';
}
