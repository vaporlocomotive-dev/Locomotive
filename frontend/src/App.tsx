import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Loader2 } from 'lucide-react';
import {
  ApiError,
  createMetacriticJob,
  fetchAuthMe,
  fetchBacklog,
  fetchConfig,
  logout,
  subscribeMetacriticJob,
  type FetchBacklogParams,
} from './api';
import { BacklogSkeleton } from './components/BacklogSkeleton';
import { ConnectPanel } from './components/ConnectPanel';
import { EmptyOrErrorState } from './components/EmptyOrErrorState';
import { FilterBar } from './components/FilterBar';
import { Footer } from './components/Footer';
import { GameCard } from './components/GameCard';
import { GameDetailModal } from './components/GameDetailModal';
import { GameTable } from './components/GameTable';
import { Header } from './components/Header';
import { InsightsPanel } from './components/InsightsPanel';
import { ProgressBanner } from './components/ProgressBanner';
import { ScrollToTopButton } from './components/ScrollToTopButton';
import { StatsBar } from './components/StatsBar';
import { ToastBanner } from './components/ToastBanner';
import { TreasurePickerModal } from './components/TreasurePickerModal';
import type {
  BacklogCriteria,
  BacklogResponse,
  BucketFilter,
  ConfigResponse,
  MetacriticItemEvent,
  SortOption,
  ViewMode,
} from './types';
import {
  buildGamesCsv,
  buildGamesMarkdown,
  filterAndSortGames,
  pickTreasureGame,
  RESET_BACKLOG_FILTERS,
  type PlatformFilter,
  type PriceFilter,
  type ScoreTierFilter,
} from './utils/games';
import {
  buildHiddenUndoPrefs,
  exportAccountPrefsJson,
  loadAccountPrefs,
  loadRecentProfiles,
  loadViewMode,
  MAX_IMPORT_JSON_BYTES,
  parseImportedAccountPrefs,
  removeRecentProfile,
  saveAccountPrefs,
  saveRecentProfile,
  saveViewMode,
  type RecentProfile,
} from './utils/storage';
import { resolveAuthErrorMessage } from './utils/url';

const PAGE_SIZE = 48;
export const MAX_METACRITIC_JOB_APP_IDS = 2000;

const DEFAULT_CRITERIA: BacklogCriteria = {
  max_playtime_mins: 60,
  dormant_days: 365,
};

function parsePositiveIntParam(raw: string | null): number | undefined {
  if (!raw) return undefined;
  const parsed = Number(raw);
  if (!Number.isInteger(parsed) || parsed < 0) return undefined;
  return parsed;
}

export function App() {
  const [config, setConfig] = useState<ConfigResponse | null>(null);
  const [authenticated, setAuthenticated] = useState(false);
  const [initializing, setInitializing] = useState(true);
  const [recentProfiles, setRecentProfiles] = useState<RecentProfile[]>(() =>
    loadRecentProfiles(),
  );

  const [backlog, setBacklog] = useState<BacklogResponse | null>(null);
  const [lastQuery, setLastQuery] = useState<FetchBacklogParams | null>(null);
  const [loadingBacklog, setLoadingBacklog] = useState(false);
  const [errorState, setErrorState] = useState<{ code: string; message: string } | null>(
    null,
  );

  // Per-account bookmarks & hidden games
  const [bookmarkedIds, setBookmarkedIds] = useState<Set<number>>(() => new Set());
  const [hiddenIds, setHiddenIds] = useState<Set<number>>(() => new Set());
  const bookmarkedIdsRef = useRef(bookmarkedIds);
  const hiddenIdsRef = useRef(hiddenIds);

  // SSE streaming & concurrency guards
  const streamCleanupRef = useRef<(() => void) | null>(null);
  const streamGenRef = useRef(0);
  const backlogGenRef = useRef(0);
  const [isStreaming, setIsStreaming] = useState(false);
  const [streamCompleted, setStreamCompleted] = useState(0);
  const [streamTotal, setStreamTotal] = useState(0);
  const [streamStatusMessage, setStreamStatusMessage] = useState<string | null>(null);
  const [isRateLimited, setIsRateLimited] = useState(false);

  // Filter, sort, pagination & view state
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const [bucketFilter, setBucketFilter] = useState<BucketFilter>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [sortBy, setSortBy] = useState<SortOption>('metacritic_desc');
  const [onlyWithScore, setOnlyWithScore] = useState(false);
  const [onlyMustPlay, setOnlyMustPlay] = useState(false);
  const [onlyHiddenGems, setOnlyHiddenGems] = useState(false);
  const [priceFilter, setPriceFilter] = useState<PriceFilter>('all');
  const [platformFilter, setPlatformFilter] = useState<PlatformFilter>('all');
  const [scoreTierFilter, setScoreTierFilter] = useState<ScoreTierFilter>('all');
  const [selectedGenre, setSelectedGenre] = useState('');
  const [onlyBookmarked, setOnlyBookmarked] = useState(false);
  const [showHidden, setShowHidden] = useState(false);
  const [insightsOpen, setInsightsOpen] = useState(false);
  const [viewMode, setViewMode] = useState<ViewMode>(() => loadViewMode());
  const [visibleLimit, setVisibleLimit] = useState(PAGE_SIZE);

  // Toast with optional Undo
  const [toast, setToast] = useState<{
    message: string;
    undoLabel?: string;
    onUndo?: () => void;
  } | null>(null);

  // Modals
  const [detailAppId, setDetailAppId] = useState<number | null>(null);
  const [treasureModalOpen, setTreasureModalOpen] = useState(false);
  const [treasurePreferHighScore, setTreasurePreferHighScore] = useState(true);
  const [pickedAppId, setPickedAppId] = useState<number | null>(null);

  const stopActiveStream = useCallback(() => {
    streamGenRef.current += 1;
    if (streamCleanupRef.current) {
      streamCleanupRef.current();
      streamCleanupRef.current = null;
    }
    setIsStreaming(false);
  }, []);

  useEffect(() => {
    return () => {
      stopActiveStream();
    };
  }, [stopActiveStream]);

  useEffect(() => {
    saveViewMode(viewMode);
  }, [viewMode]);

  useEffect(() => {
    setVisibleLimit(PAGE_SIZE);
  }, [
    backlog?.player.steam_id,
    bucketFilter,
    searchQuery,
    sortBy,
    onlyWithScore,
    onlyMustPlay,
    onlyHiddenGems,
    priceFilter,
    platformFilter,
    scoreTierFilter,
    selectedGenre,
    onlyBookmarked,
    showHidden,
  ]);

  // Sync key URL parameters so refreshed/shared views restore the same target & filters.
  useEffect(() => {
    if (initializing) return;
    const url = new URL(window.location.href);
    const params = url.searchParams;

    params.delete('demo');
    params.delete('steam_id');
    params.delete('max_playtime_mins');
    params.delete('dormant_days');
    params.delete('bucket');
    params.delete('genre');
    params.delete('sort');
    params.delete('q');
    params.delete('platform');
    params.delete('hidden_gems');

    if (backlog) {
      if (backlog.player.is_demo) {
        params.set('demo', 'true');
      } else if (!authenticated || lastQuery?.steamId || lastQuery?.input) {
        params.set('steam_id', backlog.player.steam_id);
      }

      if (backlog.criteria.max_playtime_mins !== DEFAULT_CRITERIA.max_playtime_mins) {
        params.set('max_playtime_mins', String(backlog.criteria.max_playtime_mins));
      }
      if (backlog.criteria.dormant_days !== DEFAULT_CRITERIA.dormant_days) {
        params.set('dormant_days', String(backlog.criteria.dormant_days));
      }
      if (bucketFilter !== 'all') params.set('bucket', bucketFilter);
      if (selectedGenre) params.set('genre', selectedGenre);
      if (sortBy !== 'metacritic_desc') params.set('sort', sortBy);
      if (searchQuery.trim()) params.set('q', searchQuery.trim());
      if (platformFilter !== 'all') params.set('platform', platformFilter);
      if (onlyHiddenGems) params.set('hidden_gems', '1');
    }

    const nextSearch = params.toString();
    const nextUrl = `${url.pathname}${nextSearch ? `?${nextSearch}` : ''}${url.hash}`;
    window.history.replaceState({}, '', nextUrl);
  }, [
    authenticated,
    backlog,
    bucketFilter,
    initializing,
    lastQuery,
    onlyHiddenGems,
    platformFilter,
    searchQuery,
    selectedGenre,
    sortBy,
  ]);

  // Keyboard shortcut: `/` focuses the search box when no modal is open.
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key !== '/' || e.metaKey || e.ctrlKey || e.altKey) return;
      if (detailAppId !== null || treasureModalOpen) return;
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target?.isContentEditable) {
        return;
      }
      if (searchInputRef.current) {
        e.preventDefault();
        searchInputRef.current.focus();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [detailAppId, treasureModalOpen]);

  const applyMetacriticItem = useCallback((event: MetacriticItemEvent) => {
    setStreamCompleted(event.completed);
    setStreamTotal(event.total);
    setStreamStatusMessage(null);
    setIsRateLimited(false);

    setBacklog((prev) => {
      if (!prev) return prev;
      const index = prev.games.findIndex((g) => g.app_id === event.app_id);
      if (index === -1) return prev;

      const updatedGames = [...prev.games];
      const existing = updatedGames[index];
      const isAuthoritative = event.status === 'loaded' || event.status === 'no_score';

      updatedGames[index] = {
        ...existing,
        metacritic_score: isAuthoritative ? event.metacritic_score : existing.metacritic_score,
        metacritic_url: isAuthoritative ? event.metacritic_url : existing.metacritic_url,
        genres: isAuthoritative ? event.genres : existing.genres,
        release_date: isAuthoritative ? event.release_date : existing.release_date,
        short_description: isAuthoritative ? event.short_description : existing.short_description,
        is_free: isAuthoritative ? event.is_free : existing.is_free,
        price_formatted: isAuthoritative ? event.price_formatted : existing.price_formatted,
        price_initial_formatted: isAuthoritative
          ? event.price_initial_formatted
          : existing.price_initial_formatted,
        price_final_cents: isAuthoritative ? event.price_final_cents : existing.price_final_cents,
        discount_percent: isAuthoritative ? event.discount_percent : existing.discount_percent,
        platforms: isAuthoritative ? event.platforms : existing.platforms,
        steam_review_percent: isAuthoritative
          ? event.steam_review_percent
          : existing.steam_review_percent,
        steam_review_count: isAuthoritative
          ? event.steam_review_count
          : existing.steam_review_count,
        steam_review_label: isAuthoritative
          ? event.steam_review_label
          : existing.steam_review_label,
        metacritic_status: event.status,
        cached: event.cached,
      };

      const pendingCount = updatedGames.filter(
        (g) => g.metacritic_status === 'pending',
      ).length;

      return {
        ...prev,
        stats: {
          ...prev.stats,
          cached_count: updatedGames.length - pendingCount,
          pending_count: pendingCount,
        },
        games: updatedGames,
      };
    });
  }, []);

  const startMetacriticStream = useCallback(
    async (appIds: number[], forceRefresh = false) => {
      stopActiveStream();
      if (appIds.length === 0) return;

      const batchAppIds = appIds.slice(0, MAX_METACRITIC_JOB_APP_IDS);
      const myGen = streamGenRef.current;
      setIsStreaming(true);
      setStreamCompleted(0);
      setStreamTotal(batchAppIds.length);
      setStreamStatusMessage(null);
      setIsRateLimited(false);

      if (forceRefresh) {
        const targetSet = new Set(batchAppIds);
        setBacklog((prev) => {
          if (!prev) return prev;
          return {
            ...prev,
            games: prev.games.map((game) =>
              targetSet.has(game.app_id)
                ? { ...game, metacritic_status: 'pending', cached: false }
                : game,
            ),
          };
        });
      }

      try {
        const job = await createMetacriticJob(batchAppIds, forceRefresh);
        if (streamGenRef.current !== myGen) {
          return;
        }
        setStreamTotal(job.total);

        const cleanup = subscribeMetacriticJob(job.job_id, {
          onItem: (evt) => {
            if (streamGenRef.current === myGen) {
              applyMetacriticItem(evt);
            }
          },
          onStatus: (statusEvt) => {
            if (streamGenRef.current !== myGen) return;
            setStreamCompleted(statusEvt.completed);
            setStreamTotal(statusEvt.total);
            setStreamStatusMessage(statusEvt.message);
            setIsRateLimited(statusEvt.state === 'rate_limited');
          },
          onDone: (doneEvt) => {
            if (streamGenRef.current !== myGen) return;
            streamCleanupRef.current = null;
            setIsStreaming(false);
            setIsRateLimited(doneEvt.rate_limited > 0);
            if (doneEvt.rate_limited > 0 || doneEvt.failed > 0) {
              setStreamStatusMessage(
                `일부 게임(${doneEvt.rate_limited + doneEvt.failed}개)은 Steam API 제한으로 조회하지 못했습니다. 잠시 후 다시 조회해 주세요.`,
              );
            } else {
              setStreamStatusMessage(null);
            }
          },
          onError: (msg) => {
            if (streamGenRef.current !== myGen) return;
            streamCleanupRef.current = null;
            setIsStreaming(false);
            setStreamStatusMessage(msg);
          },
        });

        streamCleanupRef.current = cleanup;
      } catch (err) {
        if (streamGenRef.current !== myGen) return;
        setIsStreaming(false);
        const msg =
          err instanceof Error
            ? err.message
            : '메타크리틱 조회 작업을 시작하지 못했습니다.';
        setStreamStatusMessage(msg);
      }
    },
    [applyMetacriticItem, stopActiveStream],
  );

  const loadBacklog = useCallback(
    async (params: FetchBacklogParams, preserveUiFilters = false) => {
      stopActiveStream();
      const myLoadGen = ++backlogGenRef.current;

      setLoadingBacklog(true);
      setErrorState(null);
      setToast(null);
      setLastQuery(params);
      setDetailAppId(null);
      setTreasureModalOpen(false);
      setStreamCompleted(0);
      setStreamTotal(0);
      setStreamStatusMessage(null);
      setIsRateLimited(false);

      try {
        const data = await fetchBacklog(params);
        if (backlogGenRef.current !== myLoadGen) return;

        setBacklog(data);
        const prefs = loadAccountPrefs(data.player.steam_id);
        const nextBookmarks = new Set(prefs.bookmarks);
        const nextHidden = new Set(prefs.hidden);
        bookmarkedIdsRef.current = nextBookmarks;
        hiddenIdsRef.current = nextHidden;
        setBookmarkedIds(nextBookmarks);
        setHiddenIds(nextHidden);

        setRecentProfiles(
          saveRecentProfile({
            steam_id: data.player.steam_id,
            persona_name: data.player.persona_name,
            avatar_url: data.player.avatar_url,
            is_demo: data.player.is_demo,
          }),
        );

        if (!preserveUiFilters) {
          setBucketFilter(RESET_BACKLOG_FILTERS.bucketFilter);
          setSearchQuery(RESET_BACKLOG_FILTERS.searchQuery);
          setSelectedGenre(RESET_BACKLOG_FILTERS.selectedGenre);
          setPriceFilter(RESET_BACKLOG_FILTERS.priceFilter);
          setPlatformFilter(RESET_BACKLOG_FILTERS.platformFilter);
          setScoreTierFilter(RESET_BACKLOG_FILTERS.scoreTierFilter);
          setOnlyWithScore(RESET_BACKLOG_FILTERS.onlyWithScore);
          setOnlyMustPlay(RESET_BACKLOG_FILTERS.onlyMustPlay);
          setOnlyHiddenGems(RESET_BACKLOG_FILTERS.onlyHiddenGems);
          setOnlyBookmarked(RESET_BACKLOG_FILTERS.onlyBookmarked);
          setShowHidden(RESET_BACKLOG_FILTERS.showHidden);
        }

        if (data.pending_app_ids.length > 0) {
          void startMetacriticStream(data.pending_app_ids, Boolean(params.refreshCache));
        }
      } catch (err) {
        if (backlogGenRef.current !== myLoadGen) return;
        setBacklog(null);
        if (err instanceof ApiError) {
          setErrorState({ code: err.code, message: err.message });
        } else {
          setErrorState({
            code: 'UNKNOWN_ERROR',
            message:
              err instanceof Error
                ? err.message
                : '라이브러리를 불러오는 중 오류가 발생했습니다.',
          });
        }
      } finally {
        if (backlogGenRef.current === myLoadGen) {
          setLoadingBacklog(false);
        }
      }
    },
    [startMetacriticStream, stopActiveStream],
  );

  useEffect(() => {
    let active = true;

    async function bootstrap() {
      const url = new URL(window.location.href);
      const authError = url.searchParams.get('auth_error');
      const connected = url.searchParams.get('connected');
      const demoParam = url.searchParams.get('demo') === 'true';
      const steamIdParam = url.searchParams.get('steam_id');
      const maxPlaytimeMins = parsePositiveIntParam(url.searchParams.get('max_playtime_mins'));
      const dormantDays = parsePositiveIntParam(url.searchParams.get('dormant_days'));

      const initialBucket = url.searchParams.get('bucket');
      const initialGenre = url.searchParams.get('genre');
      const initialSort = url.searchParams.get('sort');
      const initialQuery = url.searchParams.get('q');
      const initialPlatform = url.searchParams.get('platform');
      if (url.searchParams.get('hidden_gems') === '1') setOnlyHiddenGems(true);

      if (authError || connected) {
        url.searchParams.delete('auth_error');
        url.searchParams.delete('connected');
        window.history.replaceState({}, '', url.pathname + url.search + url.hash);
      }

      if (
        initialBucket === 'all' ||
        initialBucket === 'unplayed' ||
        initialBucket === 'under_one_hour' ||
        initialBucket === 'dormant_over_year'
      ) {
        setBucketFilter(initialBucket);
      }
      if (initialGenre) setSelectedGenre(initialGenre);
      if (
        initialSort === 'treasure_desc' ||
        initialSort === 'metacritic_desc' ||
        initialSort === 'metacritic_asc' ||
        initialSort === 'steam_review_desc' ||
        initialSort === 'price_desc' ||
        initialSort === 'price_asc' ||
        initialSort === 'last_played_asc' ||
        initialSort === 'playtime_asc' ||
        initialSort === 'playtime_desc' ||
        initialSort === 'name_asc'
      ) {
        setSortBy(initialSort);
      }
      if (initialQuery) setSearchQuery(initialQuery);
      if (
        initialPlatform === 'all' ||
        initialPlatform === 'windows' ||
        initialPlatform === 'mac' ||
        initialPlatform === 'linux'
      ) {
        setPlatformFilter(initialPlatform);
      }

      try {
        const [cfg, me] = await Promise.all([fetchConfig(), fetchAuthMe()]);
        if (!active) return;

        setConfig(cfg);
        setAuthenticated(me.authenticated);

        const authErrorMessage = resolveAuthErrorMessage(authError);
        if (authErrorMessage) {
          setErrorState({ code: 'AUTH_ERROR', message: authErrorMessage });
        } else if (demoParam) {
          await loadBacklog({ demo: true, maxPlaytimeMins, dormantDays }, true);
        } else if (steamIdParam) {
          await loadBacklog({ steamId: steamIdParam, maxPlaytimeMins, dormantDays }, true);
        } else if (me.authenticated || connected === '1') {
          await loadBacklog({ maxPlaytimeMins, dormantDays }, true);
        }
      } catch (err) {
        if (!active) return;
        setErrorState({
          code: 'INIT_ERROR',
          message:
            err instanceof Error
              ? err.message
              : '서버 연결 상태를 확인하지 못했습니다.',
        });
      } finally {
        if (active) {
          setInitializing(false);
        }
      }
    }

    void bootstrap();

    return () => {
      active = false;
    };
  }, [loadBacklog]);

  const persistPrefs = useCallback(
    (nextBookmarks: Set<number>, nextHidden: Set<number>) => {
      if (!backlog) return;
      saveAccountPrefs(backlog.player.steam_id, {
        bookmarks: Array.from(nextBookmarks),
        hidden: Array.from(nextHidden),
      });
    },
    [backlog],
  );

  const toggleBookmark = useCallback(
    (appId: number) => {
      const gameName = backlog?.games.find((g) => g.app_id === appId)?.name ?? '게임';
      const next = new Set(bookmarkedIdsRef.current);
      const added = !next.has(appId);
      if (added) {
        next.add(appId);
      } else {
        next.delete(appId);
      }
      bookmarkedIdsRef.current = next;
      setBookmarkedIds(next);
      persistPrefs(next, hiddenIdsRef.current);
      setToast({
        message: added
          ? `'${gameName}'을(를) 보물함에 담았습니다.`
          : `'${gameName}'을(를) 보물함에서 제거했습니다.`,
      });
    },
    [backlog?.games, persistPrefs],
  );

  const toggleHidden = useCallback(
    (appId: number) => {
      const gameName = backlog?.games.find((g) => g.app_id === appId)?.name ?? '게임';
      const next = new Set(hiddenIdsRef.current);
      const hid = !next.has(appId);
      if (hid) {
        next.add(appId);
      } else {
        next.delete(appId);
      }
      hiddenIdsRef.current = next;
      setHiddenIds(next);
      persistPrefs(bookmarkedIdsRef.current, next);
      if (hid) {
        setToast({
          message: `'${gameName}'을(를) 목록에서 숨겼습니다.`,
          undoLabel: '실행 취소',
          onUndo: () => {
            const restoredPrefs = buildHiddenUndoPrefs(
              bookmarkedIdsRef.current,
              hiddenIdsRef.current,
              appId,
            );
            const restoredHidden = new Set(restoredPrefs.hidden);
            hiddenIdsRef.current = restoredHidden;
            setHiddenIds(restoredHidden);
            if (backlog) {
              saveAccountPrefs(backlog.player.steam_id, restoredPrefs);
            }
          },
        });
      } else {
        setToast({ message: `'${gameName}' 숨김을 해제했습니다.` });
      }
    },
    [backlog, persistPrefs],
  );

  const handleApplyCriteria = (nextCriteria: BacklogCriteria) => {
    const baseQuery: FetchBacklogParams =
      lastQuery ?? (backlog?.player.is_demo ? { demo: true } : {});
    void loadBacklog(
      {
        ...baseQuery,
        maxPlaytimeMins: nextCriteria.max_playtime_mins,
        dormantDays: nextCriteria.dormant_days,
      },
      true,
    );
  };

  const handleCancelStream = () => {
    stopActiveStream();
    setStreamStatusMessage(
      '메타크리틱 조회를 중단했습니다. 남은 항목을 나중에 이어서 조회할 수 있습니다.',
    );
  };

  const incompleteAppIds = useMemo(() => {
    if (!backlog) return [];
    return backlog.games
      .filter(
        (g) =>
          g.metacritic_status === 'pending' ||
          g.metacritic_status === 'rate_limited' ||
          g.metacritic_status === 'error',
      )
      .map((g) => g.app_id);
  }, [backlog]);

  const availableGenres = useMemo(() => {
    if (!backlog) return [];
    const genreSet = new Set<string>();
    for (const game of backlog.games) {
      for (const genre of game.genres) {
        genreSet.add(genre);
      }
    }
    return Array.from(genreSet).sort((a, b) => a.localeCompare(b));
  }, [backlog]);

  const visibleGames = useMemo(() => {
    if (!backlog) return [];
    return filterAndSortGames(
      backlog.games,
      {
        bucketFilter,
        searchQuery,
        onlyWithScore,
        onlyMustPlay,
        onlyHiddenGems,
        priceFilter,
        platformFilter,
        scoreTierFilter,
        selectedGenre,
        onlyBookmarked,
        showHidden,
        sortBy,
        maxPlaytimeMins: backlog.criteria.max_playtime_mins,
      },
      bookmarkedIds,
      hiddenIds,
    );
  }, [
    backlog,
    bookmarkedIds,
    bucketFilter,
    hiddenIds,
    onlyBookmarked,
    onlyMustPlay,
    onlyHiddenGems,
    onlyWithScore,
    platformFilter,
    priceFilter,
    scoreTierFilter,
    searchQuery,
    selectedGenre,
    showHidden,
    sortBy,
  ]);

  const pagedGames = useMemo(
    () => visibleGames.slice(0, visibleLimit),
    [visibleGames, visibleLimit],
  );

  const detailGame = useMemo(() => {
    if (!backlog || detailAppId === null) return null;
    return backlog.games.find((g) => g.app_id === detailAppId) ?? null;
  }, [backlog, detailAppId]);

  const detailIndex = useMemo(() => {
    if (detailAppId === null) return -1;
    return visibleGames.findIndex((g) => g.app_id === detailAppId);
  }, [detailAppId, visibleGames]);

  const pickedGame = useMemo(() => {
    if (!backlog || pickedAppId === null) return null;
    return visibleGames.find((g) => g.app_id === pickedAppId) ?? null;
  }, [backlog, pickedAppId, visibleGames]);

  const openTreasurePicker = () => {
    const pick = pickTreasureGame(visibleGames, treasurePreferHighScore, null);
    setPickedAppId(pick?.app_id ?? null);
    setTreasureModalOpen(true);
  };

  const rerollTreasure = (preferHighScore = treasurePreferHighScore) => {
    const pick = pickTreasureGame(visibleGames, preferHighScore, pickedAppId);
    setPickedAppId(pick?.app_id ?? null);
  };

  const handleExportCsv = () => {
    if (!backlog || visibleGames.length === 0) return;
    const csv = buildGamesCsv(
      visibleGames,
      undefined,
      backlog.criteria.max_playtime_mins,
    );
    const blob = new Blob([csv], { type: 'text/csv;charset=utf-8;' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `treasure-backlog-${backlog.player.steam_id}.csv`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
    setToast({ message: `${visibleGames.length}개 게임 목록을 CSV로 저장했습니다.` });
  };

  const handleCopyMarkdown = async (): Promise<boolean> => {
    if (!backlog || visibleGames.length === 0) return false;
    const markdown = buildGamesMarkdown(visibleGames, backlog.player.persona_name);
    try {
      await navigator.clipboard.writeText(markdown);
      setToast({ message: '마크다운 목록을 클립보드에 복사했습니다.' });
      return true;
    } catch {
      return false;
    }
  };

  const handleFilterMustPlayUnplayed = () => {
    setBucketFilter('unplayed');
    setOnlyMustPlay(true);
    setOnlyHiddenGems(false);
  };

  const handleExportPrefsJson = () => {
    if (!backlog) {
      setToast({ message: '아직 열려 있는 보물함이 없어 백업할 수 없습니다.' });
      return;
    }
    const json = exportAccountPrefsJson(backlog.player.steam_id, {
      bookmarks: [...bookmarkedIds],
      hidden: [...hiddenIds],
    });
    const blob = new Blob([json], { type: 'application/json;charset=utf-8;' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `treasure-prefs-${backlog.player.steam_id}.json`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
    setToast({
      message: `보물함 ${bookmarkedIds.size}개, 숨김 ${hiddenIds.size}개를 JSON으로 백업했습니다.`,
    });
  };

  const handleImportPrefsJson = async (file: File) => {
    if (file.size > MAX_IMPORT_JSON_BYTES) {
      setToast({ message: '보물함 JSON 백업 파일이 너무 큽니다. (최대 1 MiB)' });
      return;
    }
    let raw: string;
    try {
      raw = await file.text();
    } catch {
      setToast({ message: '보물함 JSON 백업 파일을 읽을 수 없습니다.' });
      return;
    }
    const imported = parseImportedAccountPrefs(raw);
    if (!imported) {
      setToast({ message: '유효한 보물함 JSON 백업 파일이 아닙니다.' });
      return;
    }
    const importedBookmarks = new Set(imported.bookmarks);
    const importedHidden = new Set(imported.hidden);
    bookmarkedIdsRef.current = importedBookmarks;
    hiddenIdsRef.current = importedHidden;
    setBookmarkedIds(importedBookmarks);
    setHiddenIds(importedHidden);
    if (backlog) saveAccountPrefs(backlog.player.steam_id, imported);
    setToast({
      message: `보물함 복원 완료: 보물함 ${imported.bookmarks.length}개, 숨김 ${imported.hidden.length}개.`,
    });
  };

  const handleSwitchAccount = () => {
    backlogGenRef.current += 1;
    stopActiveStream();
    setBacklog(null);
    setErrorState(null);
    setToast(null);
    setLastQuery(null);
    setDetailAppId(null);
    setTreasureModalOpen(false);
    setInsightsOpen(false);
  };

  const handleLogout = async () => {
    backlogGenRef.current += 1;
    stopActiveStream();
    await logout();
    setAuthenticated(false);
    setBacklog(null);
    setErrorState(null);
    setToast(null);
    setLastQuery(null);
    setDetailAppId(null);
    setTreasureModalOpen(false);
    setInsightsOpen(false);
  };

  const handleResetFilters = () => {
    setBucketFilter(RESET_BACKLOG_FILTERS.bucketFilter);
    setSearchQuery(RESET_BACKLOG_FILTERS.searchQuery);
    setSelectedGenre(RESET_BACKLOG_FILTERS.selectedGenre);
    setPriceFilter(RESET_BACKLOG_FILTERS.priceFilter);
    setPlatformFilter(RESET_BACKLOG_FILTERS.platformFilter);
    setScoreTierFilter(RESET_BACKLOG_FILTERS.scoreTierFilter);
    setOnlyWithScore(RESET_BACKLOG_FILTERS.onlyWithScore);
    setOnlyMustPlay(RESET_BACKLOG_FILTERS.onlyMustPlay);
    setOnlyHiddenGems(RESET_BACKLOG_FILTERS.onlyHiddenGems);
    setOnlyBookmarked(RESET_BACKLOG_FILTERS.onlyBookmarked);
    setShowHidden(RESET_BACKLOG_FILTERS.showHidden);
  };

  const handleSelectRecentProfile = (profile: RecentProfile) => {
    if (profile.is_demo) {
      void loadBacklog({ demo: true });
    } else {
      void loadBacklog({ steamId: profile.steam_id });
    }
  };

  const handleRemoveRecentProfile = (steamId: string) => {
    setRecentProfiles(removeRecentProfile(steamId));
  };

  return (
    <div className="min-h-screen">
      <Header
        player={backlog?.player ?? null}
        criteria={backlog?.criteria}
        authenticated={authenticated}
        onSwitchAccount={handleSwitchAccount}
        onLogout={handleLogout}
      />

      <main className="mx-auto max-w-7xl px-4 py-6 sm:px-6">
        {initializing ? (
          <div className="flex flex-col items-center justify-center gap-3 py-24 text-center">
            <Loader2 className="h-9 w-9 animate-spin text-sky-400" />
            <p className="text-sm font-semibold text-slate-200">
              세션 및 서버 설정을 확인하고 있습니다...
            </p>
          </div>
        ) : loadingBacklog ? (
          <BacklogSkeleton />
        ) : errorState ? (
          <div className="py-8">
            <EmptyOrErrorState
              errorCode={errorState.code}
              errorMessage={errorState.message}
              onRetry={lastQuery ? () => void loadBacklog(lastQuery) : undefined}
              onTryDemo={() => void loadBacklog({ demo: true })}
              onBackToConnect={handleSwitchAccount}
            />
          </div>
        ) : !backlog ? (
          <ConnectPanel
            config={config}
            loading={loadingBacklog}
            recentProfiles={recentProfiles}
            onLookupInput={(input) => void loadBacklog({ input })}
            onLoadDemo={() => void loadBacklog({ demo: true })}
            onSelectRecentProfile={handleSelectRecentProfile}
            onRemoveRecentProfile={handleRemoveRecentProfile}
          />
        ) : (
          <div className="space-y-5">
            <StatsBar
              stats={backlog.stats}
              criteria={backlog.criteria}
              games={backlog.games}
              activeBucket={bucketFilter}
              onSelectBucket={setBucketFilter}
              onOpenTopGame={(game) => setDetailAppId(game.app_id)}
            />

            <ProgressBanner
              isStreaming={isStreaming}
              completed={streamCompleted}
              total={streamTotal}
              statusMessage={streamStatusMessage}
              isRateLimited={isRateLimited}
              incompleteCount={incompleteAppIds.length}
              onCancel={handleCancelStream}
              onRetryPending={() => void startMetacriticStream(incompleteAppIds, false)}
            />

            <FilterBar
              bucketFilter={bucketFilter}
              onBucketChange={setBucketFilter}
              criteria={backlog.criteria}
              onApplyCriteria={handleApplyCriteria}
              totalCount={backlog.stats.target_count}
              visibleCount={visibleGames.length}
              unplayedCount={backlog.stats.unplayed_count}
              underOneHourCount={backlog.stats.under_one_hour_count}
              dormantOverYearCount={backlog.stats.dormant_over_year_count}
              searchQuery={searchQuery}
              onSearchChange={setSearchQuery}
              searchInputRef={searchInputRef}
              sortBy={sortBy}
              onSortChange={setSortBy}
              onlyWithScore={onlyWithScore}
              onToggleOnlyWithScore={() => setOnlyWithScore((v) => !v)}
              onlyMustPlay={onlyMustPlay}
              onToggleOnlyMustPlay={() => setOnlyMustPlay((v) => !v)}
              onlyHiddenGems={onlyHiddenGems}
              onToggleOnlyHiddenGems={() => setOnlyHiddenGems((v) => !v)}
              onExportPrefsJson={handleExportPrefsJson}
              onImportPrefsJson={handleImportPrefsJson}
              priceFilter={priceFilter}
              onPriceFilterChange={setPriceFilter}
              platformFilter={platformFilter}
              onPlatformFilterChange={setPlatformFilter}
              scoreTierFilter={scoreTierFilter}
              onScoreTierFilterChange={setScoreTierFilter}
              selectedGenre={selectedGenre}
              onGenreChange={setSelectedGenre}
              availableGenres={availableGenres}
              bookmarkedCount={bookmarkedIds.size}
              onlyBookmarked={onlyBookmarked}
              onToggleOnlyBookmarked={() => setOnlyBookmarked((v) => !v)}
              hiddenCount={hiddenIds.size}
              showHidden={showHidden}
              onToggleShowHidden={() => setShowHidden((v) => !v)}
              insightsOpen={insightsOpen}
              onToggleInsights={() => setInsightsOpen((v) => !v)}
              viewMode={viewMode}
              onViewModeChange={setViewMode}
              onRefreshMetacritic={() =>
                void startMetacriticStream(
                  backlog.games.map((g) => g.app_id),
                  authenticated,
                )
              }
              isRefreshing={isStreaming}
              onPickTreasure={openTreasurePicker}
              onExportCsv={handleExportCsv}
              onCopyMarkdown={handleCopyMarkdown}
              onResetFilters={handleResetFilters}
            />

            {insightsOpen && (
              <InsightsPanel
                personaName={backlog.player.persona_name}
                totalOwnedGames={backlog.stats.total_owned_games}
                targetCount={backlog.stats.target_count}
                games={backlog.games}
                activeScoreTier={scoreTierFilter}
                selectedGenre={selectedGenre}
                onSelectScoreTier={setScoreTierFilter}
                onSelectGenre={setSelectedGenre}
                onlyMustPlay={onlyMustPlay}
                onlyHiddenGems={onlyHiddenGems}
                onFilterMustPlayUnplayed={handleFilterMustPlayUnplayed}
                onToggleOnlyHiddenGems={() => setOnlyHiddenGems((v) => !v)}
              />
            )}

            {backlog.games.length === 0 ? (
              <div className="rounded-2xl border border-slate-800 bg-slate-900/60 px-6 py-16 text-center">
                <h3 className="text-base font-bold text-white">
                  현재 조건에 해당하는 게임이 없습니다
                </h3>
                <p className="mt-1 text-xs text-slate-400">
                  상단의 &ldquo;기준 설정&rdquo;에서 플레이타임 또는 미접속 기간 조건을 조정해 보세요.
                </p>
              </div>
            ) : visibleGames.length === 0 ? (
              <EmptyOrErrorState isEmptyFilter onResetFilters={handleResetFilters} />
            ) : (
              <>
                {viewMode === 'grid' ? (
                  <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
                    {pagedGames.map((game) => (
                      <GameCard
                        key={game.app_id}
                        game={game}
                        criteria={backlog.criteria}
                        isBookmarked={bookmarkedIds.has(game.app_id)}
                        isHidden={hiddenIds.has(game.app_id)}
                        onOpenDetail={(g) => setDetailAppId(g.app_id)}
                        onToggleBookmark={toggleBookmark}
                        onToggleHidden={toggleHidden}
                        onSelectGenre={setSelectedGenre}
                      />
                    ))}
                  </div>
                ) : (
                  <GameTable
                    games={pagedGames}
                    criteria={backlog.criteria}
                    bookmarkedIds={bookmarkedIds}
                    hiddenIds={hiddenIds}
                    onOpenDetail={(g) => setDetailAppId(g.app_id)}
                    onToggleBookmark={toggleBookmark}
                    onToggleHidden={toggleHidden}
                    onSelectGenre={setSelectedGenre}
                  />
                )}

                {visibleGames.length > visibleLimit && (
                  <div className="flex flex-wrap items-center justify-center gap-3 pt-2">
                    <button
                      type="button"
                      onClick={() => setVisibleLimit((prev) => prev + PAGE_SIZE)}
                      className="rounded-xl border border-slate-700 bg-slate-900 px-5 py-2.5 text-xs font-semibold text-slate-100 transition hover:border-sky-500/50 hover:bg-slate-800"
                    >
                      더 보기 (+{Math.min(PAGE_SIZE, visibleGames.length - visibleLimit)}개)
                    </button>
                    <button
                      type="button"
                      onClick={() => setVisibleLimit(visibleGames.length)}
                      className="rounded-xl border border-slate-800 bg-slate-950/70 px-4 py-2.5 text-xs font-medium text-slate-400 transition hover:text-white"
                    >
                      전체 {visibleGames.length.toLocaleString()}개 모두 보기
                    </button>
                  </div>
                )}
              </>
            )}
          </div>
        )}
      </main>

      <Footer />

      <GameDetailModal
        game={detailGame}
        criteria={backlog?.criteria}
        currentIndex={detailIndex}
        totalCount={visibleGames.length}
        isBookmarked={detailGame ? bookmarkedIds.has(detailGame.app_id) : false}
        isHidden={detailGame ? hiddenIds.has(detailGame.app_id) : false}
        isRefreshing={isStreaming}
        onClose={() => setDetailAppId(null)}
        onPrevGame={
          detailIndex > 0 ? () => setDetailAppId(visibleGames[detailIndex - 1].app_id) : undefined
        }
        onNextGame={
          detailIndex >= 0 && detailIndex < visibleGames.length - 1
            ? () => setDetailAppId(visibleGames[detailIndex + 1].app_id)
            : undefined
        }
        onToggleBookmark={toggleBookmark}
        onToggleHidden={toggleHidden}
        onRefreshSingle={(appId) => void startMetacriticStream([appId], authenticated)}
        onSelectGenre={setSelectedGenre}
      />

      <TreasurePickerModal
        isOpen={treasureModalOpen}
        game={pickedGame}
        preferHighScore={treasurePreferHighScore}
        isBookmarked={pickedGame ? bookmarkedIds.has(pickedGame.app_id) : false}
        candidateCount={visibleGames.length}
        onChangeMode={(prefer) => {
          setTreasurePreferHighScore(prefer);
          rerollTreasure(prefer);
        }}
        onReroll={() => rerollTreasure()}
        onClose={() => setTreasureModalOpen(false)}
        onOpenDetail={(g) => setDetailAppId(g.app_id)}
        onToggleBookmark={toggleBookmark}
      />

      <ScrollToTopButton />

      <ToastBanner
        message={toast?.message ?? null}
        undoLabel={toast?.undoLabel}
        onUndo={toast?.onUndo}
        onDismiss={() => setToast(null)}
      />
    </div>
  );
}

export default App;
