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
import { ConnectPanel } from './components/ConnectPanel';
import { EmptyOrErrorState } from './components/EmptyOrErrorState';
import { FilterBar } from './components/FilterBar';
import { GameCard } from './components/GameCard';
import { GameDetailModal } from './components/GameDetailModal';
import { GameTable } from './components/GameTable';
import { Header } from './components/Header';
import { ProgressBanner } from './components/ProgressBanner';
import { StatsBar } from './components/StatsBar';
import { TreasurePickerModal } from './components/TreasurePickerModal';
import type {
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
  type PriceFilter,
} from './utils/games';
import {
  loadAccountPrefs,
  loadRecentProfiles,
  loadViewMode,
  removeRecentProfile,
  saveAccountPrefs,
  saveRecentProfile,
  saveViewMode,
  type RecentProfile,
} from './utils/storage';
import { resolveAuthErrorMessage } from './utils/url';

const PAGE_SIZE = 48;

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
  const [priceFilter, setPriceFilter] = useState<PriceFilter>('all');
  const [selectedGenre, setSelectedGenre] = useState('');
  const [onlyBookmarked, setOnlyBookmarked] = useState(false);
  const [showHidden, setShowHidden] = useState(false);
  const [viewMode, setViewMode] = useState<ViewMode>(() => loadViewMode());
  const [visibleLimit, setVisibleLimit] = useState(PAGE_SIZE);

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
    priceFilter,
    selectedGenre,
    onlyBookmarked,
    showHidden,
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

      const myGen = streamGenRef.current;
      setIsStreaming(true);
      setStreamCompleted(0);
      setStreamTotal(appIds.length);
      setStreamStatusMessage(null);
      setIsRateLimited(false);

      if (forceRefresh) {
        const targetSet = new Set(appIds);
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
        const job = await createMetacriticJob(appIds, forceRefresh);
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
    async (params: FetchBacklogParams) => {
      stopActiveStream();
      const myLoadGen = ++backlogGenRef.current;

      setLoadingBacklog(true);
      setErrorState(null);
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
        setBookmarkedIds(new Set(prefs.bookmarks));
        setHiddenIds(new Set(prefs.hidden));

        setRecentProfiles(
          saveRecentProfile({
            steam_id: data.player.steam_id,
            persona_name: data.player.persona_name,
            avatar_url: data.player.avatar_url,
            is_demo: data.player.is_demo,
          }),
        );

        setBucketFilter('all');
        setSearchQuery('');
        setSelectedGenre('');
        setPriceFilter('all');
        setOnlyWithScore(false);
        setOnlyMustPlay(false);
        setOnlyBookmarked(false);
        setShowHidden(false);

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

      if (authError || connected) {
        url.searchParams.delete('auth_error');
        url.searchParams.delete('connected');
        window.history.replaceState({}, '', url.pathname + url.search + url.hash);
      }

      try {
        const [cfg, me] = await Promise.all([fetchConfig(), fetchAuthMe()]);
        if (!active) return;

        setConfig(cfg);
        setAuthenticated(me.authenticated);

        const authErrorMessage = resolveAuthErrorMessage(authError);
        if (authErrorMessage) {
          setErrorState({ code: 'AUTH_ERROR', message: authErrorMessage });
        } else if (me.authenticated || connected === '1') {
          await loadBacklog({});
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
      setBookmarkedIds((prev) => {
        const next = new Set(prev);
        if (next.has(appId)) {
          next.delete(appId);
        } else {
          next.add(appId);
        }
        persistPrefs(next, hiddenIds);
        return next;
      });
    },
    [hiddenIds, persistPrefs],
  );

  const toggleHidden = useCallback(
    (appId: number) => {
      setHiddenIds((prev) => {
        const next = new Set(prev);
        if (next.has(appId)) {
          next.delete(appId);
        } else {
          next.add(appId);
        }
        persistPrefs(bookmarkedIds, next);
        return next;
      });
    },
    [bookmarkedIds, persistPrefs],
  );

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
        priceFilter,
        selectedGenre,
        onlyBookmarked,
        showHidden,
        sortBy,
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
    onlyWithScore,
    priceFilter,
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
    const csv = buildGamesCsv(visibleGames);
    const blob = new Blob([csv], { type: 'text/csv;charset=utf-8;' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `treasure-backlog-${backlog.player.steam_id}.csv`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
  };

  const handleCopyMarkdown = async (): Promise<boolean> => {
    if (!backlog || visibleGames.length === 0) return false;
    const markdown = buildGamesMarkdown(visibleGames, backlog.player.persona_name);
    try {
      await navigator.clipboard.writeText(markdown);
      return true;
    } catch {
      return false;
    }
  };

  const handleSwitchAccount = () => {
    backlogGenRef.current += 1;
    stopActiveStream();
    setBacklog(null);
    setErrorState(null);
    setLastQuery(null);
    setDetailAppId(null);
    setTreasureModalOpen(false);
  };

  const handleLogout = async () => {
    backlogGenRef.current += 1;
    stopActiveStream();
    await logout();
    setAuthenticated(false);
    setBacklog(null);
    setErrorState(null);
    setLastQuery(null);
    setDetailAppId(null);
    setTreasureModalOpen(false);
  };

  const handleResetFilters = () => {
    setBucketFilter('all');
    setSearchQuery('');
    setSelectedGenre('');
    setPriceFilter('all');
    setOnlyWithScore(false);
    setOnlyMustPlay(false);
    setOnlyBookmarked(false);
    setShowHidden(false);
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
        authenticated={authenticated}
        onSwitchAccount={handleSwitchAccount}
        onLogout={handleLogout}
      />

      <main className="mx-auto max-w-7xl px-4 py-6 sm:px-6">
        {initializing || loadingBacklog ? (
          <div className="flex flex-col items-center justify-center gap-3 py-24 text-center">
            <Loader2 className="h-9 w-9 animate-spin text-sky-400" />
            <p className="text-sm font-semibold text-slate-200">
              {initializing
                ? '세션 및 서버 설정을 확인하고 있습니다...'
                : 'Steam 보유 게임 목록을 불러오고 있습니다...'}
            </p>
          </div>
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
              priceFilter={priceFilter}
              onPriceFilterChange={setPriceFilter}
              selectedGenre={selectedGenre}
              onGenreChange={setSelectedGenre}
              availableGenres={availableGenres}
              bookmarkedCount={bookmarkedIds.size}
              onlyBookmarked={onlyBookmarked}
              onToggleOnlyBookmarked={() => setOnlyBookmarked((v) => !v)}
              hiddenCount={hiddenIds.size}
              showHidden={showHidden}
              onToggleShowHidden={() => setShowHidden((v) => !v)}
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

            {backlog.games.length === 0 ? (
              <div className="rounded-2xl border border-slate-800 bg-slate-900/60 px-6 py-16 text-center">
                <h3 className="text-base font-bold text-white">
                  미플레이, 1시간 이하 또는 1년 이상 미접속 게임이 없습니다
                </h3>
                <p className="mt-1 text-xs text-slate-400">
                  모든 보유 게임을 최근 1년 이내에 1시간 이상 플레이하셨네요!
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

      <GameDetailModal
        game={detailGame}
        isBookmarked={detailGame ? bookmarkedIds.has(detailGame.app_id) : false}
        isHidden={detailGame ? hiddenIds.has(detailGame.app_id) : false}
        isRefreshing={isStreaming}
        onClose={() => setDetailAppId(null)}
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
    </div>
  );
}

export default App;
