import assert from 'node:assert/strict';
import test from 'node:test';
import {
  formatDormantBadge,
  formatLastPlayed,
  formatPlaytime,
  formatUnderLimitLabel,
} from '../src/format.ts';
import type { BacklogGame } from '../src/types.ts';
import {
  buildGamesCsv,
  buildGamesMarkdown,
  buildInsightsShareText,
  computeLibraryInsights,
  computeTreasureScore,
  filterAndSortGames,
  normalizeBacklogCriteria,
  pickTreasureGame,
  RESET_BACKLOG_FILTERS,
  shouldActivateCardOnKeyDown,
  type GameFilterOptions,
} from '../src/utils/games.ts';

function makeGame(overrides: Partial<BacklogGame>): BacklogGame {
  return {
    app_id: 100,
    name: 'Test Game',
    playtime_forever: 0,
    last_played_at: null,
    is_dormant_over_year: false,
    bucket: 'unplayed',
    header_image_url: 'https://example.com/header.jpg',
    store_url: 'https://store.steampowered.com/app/100',
    launch_url: 'steam://run/100',
    metacritic_score: 85,
    metacritic_url: null,
    genres: ['액션'],
    release_date: '2024년 1월 1일',
    short_description: '테스트 게임 설명',
    is_free: false,
    price_formatted: '₩ 11,000',
    price_initial_formatted: null,
    price_final_cents: 1_100_000,
    discount_percent: 0,
    platforms: { windows: true, mac: false, linux: false },
    steam_review_percent: 90,
    steam_review_count: 1500,
    steam_review_label: '매우 긍정적',
    metacritic_status: 'loaded',
    cached: true,
    ...overrides,
  };
}

const DEFAULT_FILTERS: GameFilterOptions = {
  bucketFilter: 'all',
  searchQuery: '',
  onlyWithScore: false,
  onlyMustPlay: false,
  priceFilter: 'all',
  platformFilter: 'all',
  scoreTierFilter: 'all',
  selectedGenre: '',
  onlyBookmarked: false,
  showHidden: false,
  onlyHiddenGems: false,
  sortBy: 'metacritic_desc',
  maxPlaytimeMins: 60,
};

test('formatPlaytime formats zero, minutes, and hours cleanly', () => {
  assert.equal(formatPlaytime(0, true), '미플레이');
  assert.equal(formatPlaytime(45), '45분');
  assert.equal(formatPlaytime(45, true), '45분 플레이');
  assert.equal(formatPlaytime(140, true), '2시간 20분 플레이');
  assert.equal(formatPlaytime(6000), '100시간');
});

test('formatLastPlayed handles relative days, months, years, and missing timestamps', () => {
  const now = 1_750_000_000;
  assert.equal(formatLastPlayed(null, 0, now), null);
  assert.equal(formatLastPlayed(null, 300, now), '오래전 플레이 (기록 없음)');
  assert.equal(formatLastPlayed(now - 3600, 30, now), '오늘 플레이');
  assert.equal(formatLastPlayed(now - 10 * 86_400, 30, now), '10일 전');
  assert.equal(formatLastPlayed(now - 400 * 86_400, 30, now)?.startsWith('1년 1개월 전'), true);
  assert.equal(formatLastPlayed(now - 362 * 86_400, 30, now), '11개월 전');
  assert.equal(formatLastPlayed(now - 725 * 86_400, 30, now)?.startsWith('1년 11개월 전'), true);
});

test('filterAndSortGames respects bucket, price, platform, scoreTier, bookmarks, hidden, and custom maxPlaytime', () => {
  const games = [
    makeGame({
      app_id: 1,
      name: 'Portal 2',
      playtime_forever: 0,
      metacritic_score: 95,
      discount_percent: 80,
      price_final_cents: 220_000,
      price_formatted: '₩ 2,200',
      short_description: 'Co-op puzzle masterpiece',
      platforms: { windows: true, mac: false, linux: true },
      steam_review_percent: 98,
    }),
    makeGame({
      app_id: 2,
      name: 'Banana',
      playtime_forever: 15,
      bucket: 'under_one_hour',
      is_dormant_over_year: true,
      metacritic_score: null,
      is_free: true,
      price_formatted: '무료',
      price_final_cents: 0,
      genres: ['캐주얼', '인디'],
      platforms: { windows: true, mac: false, linux: false },
      steam_review_percent: 86,
    }),
    makeGame({
      app_id: 3,
      name: 'The Witcher 3',
      playtime_forever: 110,
      bucket: 'dormant_over_year',
      is_dormant_over_year: true,
      last_played_at: 1_650_000_000,
      metacritic_score: 88,
      price_final_cents: 3480_000,
      price_formatted: '₩ 34,800',
      genres: ['RPG'],
      platforms: { windows: true, mac: true, linux: false },
      steam_review_percent: 96,
    }),
  ];

  // Hidden excludes app_id 1 unless showHidden is true
  const withoutHidden = filterAndSortGames(games, DEFAULT_FILTERS, new Set(), new Set([1]));
  assert.deepEqual(
    withoutHidden.map((g) => g.app_id),
    [3, 2],
  );

  const withHidden = filterAndSortGames(
    games,
    { ...DEFAULT_FILTERS, showHidden: true },
    new Set(),
    new Set([1]),
  );
  assert.deepEqual(
    withHidden.map((g) => g.app_id),
    [1, 3, 2],
  );

  // Platform filter (macOS) & scoreTier filter (80to89)
  const macGames = filterAndSortGames(
    games,
    { ...DEFAULT_FILTERS, platformFilter: 'mac', scoreTierFilter: '80to89' },
    new Set(),
    new Set(),
  );
  assert.deepEqual(
    macGames.map((g) => g.app_id),
    [3],
  );

  // Custom maxPlaytimeMins = 120 includes 110m game in under_one_hour bucket
  const customUnder = filterAndSortGames(
    games,
    { ...DEFAULT_FILTERS, bucketFilter: 'under_one_hour', maxPlaytimeMins: 120 },
    new Set(),
    new Set(),
  );
  assert.deepEqual(
    customUnder.map((g) => g.app_id),
    [3, 2],
  );

  // Sort by steam_review_desc
  const byReview = filterAndSortGames(
    games,
    { ...DEFAULT_FILTERS, sortBy: 'steam_review_desc' },
    new Set(),
    new Set(),
  );
  assert.deepEqual(
    byReview.map((g) => g.app_id),
    [1, 3, 2],
  );

  // Discount filter + description search
  const discounted = filterAndSortGames(
    games,
    { ...DEFAULT_FILTERS, priceFilter: 'discounted', searchQuery: 'puzzle' },
    new Set(),
    new Set(),
  );
  assert.deepEqual(
    discounted.map((g) => g.app_id),
    [1],
  );
});

test('filterAndSortGames with onlyHiddenGems keeps only scoreless games with steam review >= 85', () => {
  const games = [
    makeGame({ app_id: 1, name: 'Gem', metacritic_score: null, steam_review_percent: 92 }),
    makeGame({ app_id: 2, name: 'Near Miss', metacritic_score: null, steam_review_percent: 84 }),
    makeGame({ app_id: 3, name: 'Scored', metacritic_score: 90, steam_review_percent: 99 }),
    makeGame({ app_id: 4, name: 'No Reviews', metacritic_score: null, steam_review_percent: null }),
    makeGame({ app_id: 5, name: 'Edge', metacritic_score: null, steam_review_percent: 85 }),
  ];

  const gems = filterAndSortGames(
    games,
    { ...DEFAULT_FILTERS, onlyHiddenGems: true },
    new Set(),
    new Set(),
  );
  assert.deepEqual(
    gems.map((g) => g.app_id).sort((a, b) => a - b),
    [1, 5],
  );

  const all = filterAndSortGames(games, { ...DEFAULT_FILTERS, onlyHiddenGems: false }, new Set(), new Set());
  assert.equal(all.length, 5);
});

test('computeLibraryInsights aggregates score tiers, genres, must-play value, and hidden gems', () => {
  const games = [
    makeGame({
      app_id: 1,
      name: 'Portal 2',
      playtime_forever: 0,
      metacritic_score: 95,
      price_final_cents: 1_100_000,
      genres: ['액션', '어드벤처'],
    }),
    makeGame({
      app_id: 2,
      name: 'Hades',
      playtime_forever: 20,
      metacritic_score: 88,
      price_final_cents: 2_600_000,
      genres: ['액션', '인디'],
    }),
    makeGame({
      app_id: 3,
      name: 'Vampire Survivors',
      playtime_forever: 0,
      metacritic_score: null,
      steam_review_percent: 98,
      price_final_cents: 550_000,
      genres: ['액션', '캐주얼'],
    }),
  ];

  const insights = computeLibraryInsights(games);
  assert.equal(insights.scoreTiers.tier90Plus, 1);
  assert.equal(insights.scoreTiers.tier80To89, 1);
  assert.equal(insights.scoreTiers.noScore, 1);
  assert.equal(insights.mustPlayCount, 2);
  assert.equal(insights.mustPlayUnplayedCount, 1);
  assert.equal(insights.mustPlayValueKrw, 37_000);
  assert.equal(insights.steamHiddenGemsCount, 1);
  assert.equal(insights.topGenres[0]?.genre, '액션');
  assert.equal(insights.topGenres[0]?.count, 3);
  assert.equal(insights.topGenres[0]?.avgScore, 92);

  const shareText = buildInsightsShareText('Tester', 50, 3, insights, games[0]);
  assert.equal(shareText.includes('Portal 2 (95점)'), true);
  assert.equal(shareText.includes('₩ 37,000'), true);
});

test('pickTreasureGame avoids repeating excluded item and weights high scores', () => {
  const low = makeGame({ app_id: 1, metacritic_score: null, steam_review_percent: 60 });
  const high = makeGame({ app_id: 2, metacritic_score: 92 });
  assert.equal(pickTreasureGame([], true), null);
  assert.equal(pickTreasureGame([low, high], true, 1, () => 0.99)?.app_id, 2);
  assert.equal(pickTreasureGame([low, high], true, null, () => 0.5)?.app_id, 2);
});

test('buildGamesCsv and buildGamesMarkdown escape fields and include details', () => {
  const game = makeGame({
    app_id: 620,
    name: 'Portal "2", Edition',
    metacritic_score: 95,
    genres: ['액션', '어드벤처'],
    platforms: { windows: true, mac: false, linux: true },
    steam_review_percent: 98,
    steam_review_label: '압도적으로 긍정적',
  });
  const csv = buildGamesCsv([game], 1_750_000_000);
  assert.equal(csv.startsWith('\uFEFF'), true);
  assert.equal(csv.includes('"Portal ""2"", Edition"'), true);
  assert.equal(csv.includes('액션 / 어드벤처'), true);
  assert.equal(csv.includes('Windows / Linux'), true);
  assert.equal(csv.includes('압도적으로 긍정적'), true);

  const md = buildGamesMarkdown([game], 'Tester');
  assert.equal(md.includes('Tester — 내 라이브러리에서 보물찾기 (1개)'), true);
  assert.equal(md.includes('메타크리틱 95'), true);
  assert.equal(md.includes('Steam 98%'), true);
});

test('computeTreasureScore blends scores, applies bonuses, caps at 100, and sorts treasure_desc', () => {
  const capped = makeGame({
    app_id: 1,
    name: 'Masterpiece',
    metacritic_score: 99,
    steam_review_percent: 99,
    playtime_forever: 0,
  });
  assert.equal(computeTreasureScore(capped), 100);

  const dormant = makeGame({
    app_id: 2,
    name: 'Dormant',
    metacritic_score: 80,
    steam_review_percent: 90,
    playtime_forever: 120,
    is_dormant_over_year: true,
  });
  assert.equal(computeTreasureScore(dormant), 85);

  const mcOnly = makeGame({
    app_id: 3,
    name: 'MC Only',
    metacritic_score: 82,
    steam_review_percent: null,
    playtime_forever: 30,
    is_dormant_over_year: false,
  });
  assert.equal(computeTreasureScore(mcOnly), 82);

  const steamHighCount = makeGame({
    app_id: 4,
    name: 'Steam Popular',
    metacritic_score: null,
    steam_review_percent: 90,
    steam_review_count: 100,
    playtime_forever: 30,
  });
  assert.equal(computeTreasureScore(steamHighCount), 86.4);

  const steamLowCount = makeGame({
    app_id: 5,
    name: 'Steam Niche',
    metacritic_score: null,
    steam_review_percent: 90,
    steam_review_count: 99,
    playtime_forever: 30,
  });
  assert.equal(computeTreasureScore(steamLowCount), 81);

  const noScore = makeGame({
    app_id: 6,
    name: 'Unscored',
    metacritic_score: null,
    steam_review_percent: null,
  });
  assert.equal(computeTreasureScore(noScore), null);

  const sorted = filterAndSortGames(
    [noScore, steamLowCount, dormant, capped, steamHighCount, mcOnly],
    { ...DEFAULT_FILTERS, sortBy: 'treasure_desc' },
    new Set(),
    new Set(),
  );
  assert.deepEqual(
    sorted.map((g) => g.app_id),
    [1, 4, 2, 3, 5, 6],
  );
});

test('formatDormantBadge formats year multiples and custom day counts', () => {
  assert.equal(formatDormantBadge(365, false), '1년+ 미접속');
  assert.equal(formatDormantBadge(365, true), '1년+');
  assert.equal(formatDormantBadge(180, false), '180일+ 미접속');
  assert.equal(formatDormantBadge(730, true), '2년+');
});

test('shouldActivateCardOnKeyDown ignores bubbled key events from nested controls', () => {
  const card = { id: 'card' };
  const nestedButton = { id: 'bookmark-btn' };

  assert.equal(shouldActivateCardOnKeyDown({ key: 'Enter', target: card, currentTarget: card }), true);
  assert.equal(shouldActivateCardOnKeyDown({ key: ' ', target: card, currentTarget: card }), true);
  assert.equal(shouldActivateCardOnKeyDown({ key: 'Escape', target: card, currentTarget: card }), false);
  assert.equal(
    shouldActivateCardOnKeyDown({ key: 'Enter', target: nestedButton, currentTarget: card }),
    false,
  );
  assert.equal(
    shouldActivateCardOnKeyDown({ key: ' ', target: nestedButton, currentTarget: card }),
    false,
  );
});

test('normalizeBacklogCriteria rounds decimals and clamps invalid bounds', () => {
  assert.deepEqual(normalizeBacklogCriteria('45.7', '180.5'), {
    max_playtime_mins: 46,
    dormant_days: 181,
  });
  assert.deepEqual(normalizeBacklogCriteria('999', '0'), {
    max_playtime_mins: 600,
    dormant_days: 30,
  });
  assert.deepEqual(normalizeBacklogCriteria('-5', '-10'), {
    max_playtime_mins: 0,
    dormant_days: 30,
  });
  assert.deepEqual(normalizeBacklogCriteria('', ''), {
    max_playtime_mins: 0,
    dormant_days: 365,
  });
  assert.deepEqual(normalizeBacklogCriteria('abc', 'xyz'), {
    max_playtime_mins: 0,
    dormant_days: 365,
  });
});

test('formatUnderLimitLabel handles zero, default 60, and custom minutes', () => {
  assert.equal(formatUnderLimitLabel(0), '0분 (초반 플레이 제외)');
  assert.equal(formatUnderLimitLabel(60), '1시간 이하 (1~60분)');
  assert.equal(formatUnderLimitLabel(120), '120분 이하 (1~120분)');
});

test('RESET_BACKLOG_FILTERS clears onlyHiddenGems alongside all other filters', () => {
  assert.equal(RESET_BACKLOG_FILTERS.onlyHiddenGems, false);
  assert.equal(RESET_BACKLOG_FILTERS.bucketFilter, 'all');
  assert.equal(RESET_BACKLOG_FILTERS.onlyMustPlay, false);
  assert.equal(RESET_BACKLOG_FILTERS.onlyWithScore, false);
  assert.equal(RESET_BACKLOG_FILTERS.onlyBookmarked, false);
  assert.equal(RESET_BACKLOG_FILTERS.showHidden, false);
});
