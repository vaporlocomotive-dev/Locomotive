import { formatLastPlayed, formatPlaytime } from '../format.ts';
import type { BacklogGame, BucketFilter, SortOption } from '../types.ts';
import { sanitizeSteamStoreUrl } from './url.ts';

export type PriceFilter = 'all' | 'paid' | 'free' | 'discounted';

export interface GameFilterOptions {
  bucketFilter: BucketFilter;
  searchQuery: string;
  onlyWithScore: boolean;
  onlyMustPlay: boolean;
  priceFilter: PriceFilter;
  selectedGenre: string;
  onlyBookmarked: boolean;
  showHidden: boolean;
  sortBy: SortOption;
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

export function compareGames(a: BacklogGame, b: BacklogGame, sortBy: SortOption): number {
  switch (sortBy) {
    case 'metacritic_desc': {
      const diff = compareByNullableNumber(a.metacritic_score, b.metacritic_score, true);
      return diff !== 0 ? diff : a.name.localeCompare(b.name);
    }
    case 'metacritic_asc': {
      const diff = compareByNullableNumber(a.metacritic_score, b.metacritic_score, false);
      return diff !== 0 ? diff : a.name.localeCompare(b.name);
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

export function filterAndSortGames(
  games: BacklogGame[],
  options: GameFilterOptions,
  bookmarkedIds: ReadonlySet<number>,
  hiddenIds: ReadonlySet<number>,
): BacklogGame[] {
  const normalizedSearch = options.searchQuery.trim().toLowerCase();

  return games
    .filter((game) => {
      if (!options.showHidden && hiddenIds.has(game.app_id)) {
        return false;
      }
      if (options.onlyBookmarked && !bookmarkedIds.has(game.app_id)) {
        return false;
      }
      if (options.bucketFilter === 'unplayed' && game.playtime_forever !== 0) {
        return false;
      }
      if (
        options.bucketFilter === 'under_one_hour' &&
        (game.playtime_forever < 1 || game.playtime_forever > 60)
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
    if (score === null) return 1;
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
  // Neutralize spreadsheet formula injection (CSV/DDE injection)
  const safe = /^[\t\r ]*[=+\-@]/.test(value) ? `'${value}` : value;
  if (/[",\r\n]/.test(safe)) {
    return `"${safe.replace(/"/g, '""')}"`;
  }
  return safe;
}

function escapeMarkdownText(value: string): string {
  return value.replace(/[\r\n]+/g, ' ').replace(/([\\[\]()*`])/g, '\\$1');
}

function bucketLabel(game: BacklogGame): string {
  if (game.playtime_forever === 0) return '미플레이';
  if (game.playtime_forever <= 60) {
    return game.is_dormant_over_year ? '1시간 이하 + 1년 이상 미접속' : '1시간 이하';
  }
  return '1년 이상 미접속';
}

export function buildGamesCsv(games: BacklogGame[], nowSecs?: number): string {
  const header = [
    '제목',
    'AppID',
    '플레이시간(분)',
    '구분',
    '마지막플레이',
    '메타크리틱',
    '가격',
    '할인율(%)',
    '장르',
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
      bucketLabel(game),
      lastPlayed,
      game.metacritic_score !== null ? String(game.metacritic_score) : '',
      game.price_formatted ?? (game.is_free ? '무료' : ''),
      game.discount_percent !== null ? String(game.discount_percent) : '',
      game.genres.join(' / '),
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
    const playtime = formatPlaytime(game.playtime_forever, true);
    const price = game.price_formatted ?? (game.is_free ? '무료' : '가격 정보 없음');
    const genres = game.genres.length > 0 ? ` · ${game.genres.slice(0, 3).map(escapeMarkdownText).join(', ')}` : '';
    lines.push(`- ${titlePart} — ${score} · ${playtime} · ${price}${genres}`);
  }

  return lines.join('\n');
}
