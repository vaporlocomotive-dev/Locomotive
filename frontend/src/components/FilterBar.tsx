import { useEffect, useRef, useState, type RefObject } from 'react';
import {
  BarChart3,
  Bookmark,
  Check,
  Copy,
  Dices,
  Download,
  EyeOff,
  LayoutGrid,
  List,
  RefreshCw,
  RotateCcw,
  Search,
  SlidersHorizontal,
  Upload,
  X,
} from 'lucide-react';
import type { BacklogCriteria, BucketFilter, SortOption, ViewMode } from '../types';
import type { PlatformFilter, PriceFilter, ScoreTierFilter } from '../utils/games';

interface FilterBarProps {
  bucketFilter: BucketFilter;
  onBucketChange: (bucket: BucketFilter) => void;
  criteria: BacklogCriteria;
  onApplyCriteria: (criteria: BacklogCriteria) => void;
  totalCount: number;
  visibleCount: number;
  unplayedCount: number;
  underOneHourCount: number;
  dormantOverYearCount: number;
  searchQuery: string;
  onSearchChange: (value: string) => void;
  searchInputRef: RefObject<HTMLInputElement | null>;
  sortBy: SortOption;
  onSortChange: (sort: SortOption) => void;
  onlyWithScore: boolean;
  onToggleOnlyWithScore: () => void;
  onlyMustPlay: boolean;
  onToggleOnlyMustPlay: () => void;
  onlyHiddenGems: boolean;
  onToggleOnlyHiddenGems: () => void;
  onExportPrefsJson: () => void;
  onImportPrefsJson: (file: File) => void;
  priceFilter: PriceFilter;
  onPriceFilterChange: (price: PriceFilter) => void;
  platformFilter: PlatformFilter;
  onPlatformFilterChange: (platform: PlatformFilter) => void;
  scoreTierFilter: ScoreTierFilter;
  onScoreTierFilterChange: (tier: ScoreTierFilter) => void;
  selectedGenre: string;
  onGenreChange: (genre: string) => void;
  availableGenres: string[];
  bookmarkedCount: number;
  onlyBookmarked: boolean;
  onToggleOnlyBookmarked: () => void;
  hiddenCount: number;
  showHidden: boolean;
  onToggleShowHidden: () => void;
  insightsOpen: boolean;
  onToggleInsights: () => void;
  viewMode: ViewMode;
  onViewModeChange: (mode: ViewMode) => void;
  onRefreshMetacritic: () => void;
  isRefreshing: boolean;
  onPickTreasure: () => void;
  onExportCsv: () => void;
  onCopyMarkdown: () => Promise<boolean>;
  onResetFilters: () => void;
}

const CRITERIA_PRESETS: { label: string; criteria: BacklogCriteria }[] = [
  { label: '기본 (1시간 / 1년)', criteria: { max_playtime_mins: 60, dormant_days: 365 } },
  { label: '환불 기준 (2시간 / 1년)', criteria: { max_playtime_mins: 120, dormant_days: 365 } },
  { label: '반년 휴면 (1시간 / 180일)', criteria: { max_playtime_mins: 60, dormant_days: 180 } },
  { label: '장기 방치 (1시간 / 2년)', criteria: { max_playtime_mins: 60, dormant_days: 730 } },
];

export function FilterBar({
  bucketFilter,
  onBucketChange,
  criteria,
  onApplyCriteria,
  totalCount,
  visibleCount,
  unplayedCount,
  underOneHourCount,
  dormantOverYearCount,
  searchQuery,
  onSearchChange,
  searchInputRef,
  sortBy,
  onSortChange,
  onlyWithScore,
  onToggleOnlyWithScore,
  onlyMustPlay,
  onToggleOnlyMustPlay,
  onlyHiddenGems,
  onToggleOnlyHiddenGems,
  onExportPrefsJson,
  onImportPrefsJson,
  priceFilter,
  onPriceFilterChange,
  platformFilter,
  onPlatformFilterChange,
  scoreTierFilter,
  onScoreTierFilterChange,
  selectedGenre,
  onGenreChange,
  availableGenres,
  bookmarkedCount,
  onlyBookmarked,
  onToggleOnlyBookmarked,
  hiddenCount,
  showHidden,
  onToggleShowHidden,
  insightsOpen,
  onToggleInsights,
  viewMode,
  onViewModeChange,
  onRefreshMetacritic,
  isRefreshing,
  onPickTreasure,
  onExportCsv,
  onCopyMarkdown,
  onResetFilters,
}: FilterBarProps) {
  const [copied, setCopied] = useState(false);
  const [criteriaOpen, setCriteriaOpen] = useState(false);
  const prefsFileInputRef = useRef<HTMLInputElement | null>(null);
  const [draftPlaytime, setDraftPlaytime] = useState(String(criteria.max_playtime_mins));
  const [draftDormantDays, setDraftDormantDays] = useState(String(criteria.dormant_days));

  useEffect(() => {
    setDraftPlaytime(String(criteria.max_playtime_mins));
    setDraftDormantDays(String(criteria.dormant_days));
  }, [criteria.max_playtime_mins, criteria.dormant_days]);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1800);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const handleCopy = async () => {
    const ok = await onCopyMarkdown();
    if (ok) {
      setCopied(true);
    }
  };

  const handleSubmitCriteria = () => {
    const mins = Math.max(0, Math.min(600, Number(draftPlaytime) || 0));
    const days = Math.max(30, Math.min(3650, Number(draftDormantDays) || 365));
    onApplyCriteria({ max_playtime_mins: mins, dormant_days: days });
    setCriteriaOpen(false);
  };

  const underLimitLabel =
    criteria.max_playtime_mins === 60
      ? '1시간 이하 (1~60분)'
      : `${criteria.max_playtime_mins}분 이하 (1~${criteria.max_playtime_mins}분)`;
  const dormantLabel =
    criteria.dormant_days === 365
      ? '1년 이상 미접속'
      : `${criteria.dormant_days}일+ 미접속`;

  const tabs: { id: BucketFilter; label: string; count: number }[] = [
    { id: 'all', label: '전체 대상', count: totalCount },
    { id: 'unplayed', label: '미플레이 (0분)', count: unplayedCount },
    { id: 'under_one_hour', label: underLimitLabel, count: underOneHourCount },
    { id: 'dormant_over_year', label: dormantLabel, count: dormantOverYearCount },
  ];

  const activeFilterChips: { label: string; onClear: () => void }[] = [];
  if (bucketFilter !== 'all') {
    const tabLabel = tabs.find((t) => t.id === bucketFilter)?.label ?? bucketFilter;
    activeFilterChips.push({ label: tabLabel, onClear: () => onBucketChange('all') });
  }
  if (searchQuery.trim()) {
    activeFilterChips.push({
      label: `검색: "${searchQuery.trim()}"`,
      onClear: () => onSearchChange(''),
    });
  }
  if (selectedGenre) {
    activeFilterChips.push({
      label: `장르: ${selectedGenre}`,
      onClear: () => onGenreChange(''),
    });
  }
  if (priceFilter !== 'all') {
    const priceLabels: Record<PriceFilter, string> = {
      all: '전체 가격',
      paid: '유료 게임',
      free: '무료 게임',
      discounted: '할인 중',
    };
    activeFilterChips.push({
      label: priceLabels[priceFilter],
      onClear: () => onPriceFilterChange('all'),
    });
  }
  if (platformFilter !== 'all') {
    const platformLabels: Record<PlatformFilter, string> = {
      all: '전체 OS',
      windows: 'OS: Windows',
      mac: 'OS: macOS',
      linux: 'OS: Linux',
    };
    activeFilterChips.push({
      label: platformLabels[platformFilter],
      onClear: () => onPlatformFilterChange('all'),
    });
  }
  if (scoreTierFilter !== 'all') {
    const tierLabels: Record<ScoreTierFilter, string> = {
      all: '전체 점수',
      '90plus': '메타 90점+',
      '80to89': '메타 80~89점',
      '75to79': '메타 75~79점',
      '50to74': '메타 50~74점',
      under50: '메타 50점 미만',
      no_score: '메타 미등록',
    };
    activeFilterChips.push({
      label: tierLabels[scoreTierFilter],
      onClear: () => onScoreTierFilterChange('all'),
    });
  }
  if (onlyWithScore) {
    activeFilterChips.push({ label: '점수 있음만', onClear: onToggleOnlyWithScore });
  }
  if (onlyMustPlay) {
    activeFilterChips.push({ label: '80점+ 명작', onClear: onToggleOnlyMustPlay });
  }
  if (onlyHiddenGems) {
    activeFilterChips.push({
      label: '숨은 보물 (Steam 85%+)',
      onClear: onToggleOnlyHiddenGems,
    });
  }
  if (onlyBookmarked) {
    activeFilterChips.push({ label: '보물함만', onClear: onToggleOnlyBookmarked });
  }
  if (showHidden) {
    activeFilterChips.push({ label: '숨긴 게임 포함', onClear: onToggleShowHidden });
  }

  return (
    <div className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/75 p-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-1.5 rounded-xl bg-slate-950/70 p-1">
          {tabs.map((tab) => {
            const active = bucketFilter === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                aria-pressed={active}
                onClick={() => onBucketChange(tab.id)}
                className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                  active
                    ? 'bg-sky-500 text-slate-950 shadow-sm'
                    : 'text-slate-300 hover:bg-slate-800 hover:text-white'
                }`}
              >
                <span>{tab.label}</span>
                <span
                  className={`rounded-full px-1.5 py-0.5 text-[10px] ${
                    active ? 'bg-slate-950/20 text-slate-950' : 'bg-slate-800 text-slate-400'
                  }`}
                >
                  {tab.count}
                </span>
              </button>
            );
          })}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={visibleCount === 0}
            onClick={onPickTreasure}
            className="inline-flex items-center gap-1.5 rounded-xl bg-gradient-to-r from-amber-400 to-emerald-400 px-3.5 py-2 text-xs font-extrabold text-slate-950 shadow-lg shadow-amber-500/15 transition hover:brightness-105 disabled:cursor-not-allowed disabled:opacity-45"
          >
            <Dices className="h-3.5 w-3.5" />
            <span>보물 뽑기</span>
          </button>

          <button
            type="button"
            aria-expanded={insightsOpen}
            onClick={onToggleInsights}
            className={`inline-flex items-center gap-1.5 rounded-xl border px-3 py-2 text-xs font-semibold transition ${
              insightsOpen
                ? 'border-sky-500/60 bg-sky-500/15 text-sky-300'
                : 'border-slate-700/80 bg-slate-800 text-slate-200 hover:border-slate-600'
            }`}
          >
            <BarChart3 className="h-3.5 w-3.5" />
            <span className="hidden sm:inline">리포트</span>
          </button>

          <button
            type="button"
            aria-expanded={criteriaOpen}
            onClick={() => setCriteriaOpen((v) => !v)}
            className={`inline-flex items-center gap-1.5 rounded-xl border px-3 py-2 text-xs font-semibold transition ${
              criteriaOpen ||
              criteria.max_playtime_mins !== 60 ||
              criteria.dormant_days !== 365
                ? 'border-violet-400/50 bg-violet-500/15 text-violet-200'
                : 'border-slate-700/80 bg-slate-800 text-slate-200 hover:border-slate-600'
            }`}
          >
            <SlidersHorizontal className="h-3.5 w-3.5" />
            <span className="hidden sm:inline">기준 설정</span>
          </button>

          <div className="inline-flex rounded-xl border border-slate-800 bg-slate-950/70 p-1">
            <button
              type="button"
              onClick={() => onViewModeChange('grid')}
              title="카드 보기"
              className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium transition ${
                viewMode === 'grid'
                  ? 'bg-slate-800 text-white'
                  : 'text-slate-400 hover:text-slate-200'
              }`}
            >
              <LayoutGrid className="h-3.5 w-3.5" />
              카드
            </button>
            <button
              type="button"
              onClick={() => onViewModeChange('table')}
              title="목록 보기"
              className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium transition ${
                viewMode === 'table'
                  ? 'bg-slate-800 text-white'
                  : 'text-slate-400 hover:text-slate-200'
              }`}
            >
              <List className="h-3.5 w-3.5" />
              목록
            </button>
          </div>

          <button
            type="button"
            disabled={visibleCount === 0}
            onClick={onExportCsv}
            title="현재 필터된 목록을 CSV로 저장"
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700/80 bg-slate-800 px-3 py-2 text-xs font-semibold text-slate-200 transition hover:border-slate-600 hover:bg-slate-700 disabled:opacity-45"
          >
            <Download className="h-3.5 w-3.5" />
            <span className="hidden sm:inline">CSV</span>
          </button>

          <button
            type="button"
            disabled={visibleCount === 0}
            onClick={() => void handleCopy()}
            title="현재 필터된 목록을 마크다운으로 복사"
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700/80 bg-slate-800 px-3 py-2 text-xs font-semibold text-slate-200 transition hover:border-slate-600 hover:bg-slate-700 disabled:opacity-45"
          >
            {copied ? (
              <>
                <Check className="h-3.5 w-3.5 text-emerald-400" />
                <span className="hidden text-emerald-300 sm:inline">복사됨</span>
              </>
            ) : (
              <>
                <Copy className="h-3.5 w-3.5" />
                <span className="hidden sm:inline">복사</span>
              </>
            )}
          </button>

          <button
            type="button"
            onClick={onRefreshMetacritic}
            disabled={isRefreshing}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700/80 bg-slate-800 px-3 py-2 text-xs font-semibold text-slate-200 transition hover:border-sky-500/50 hover:bg-slate-700 disabled:opacity-50"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${isRefreshing ? 'animate-spin' : ''}`} />
            <span>새로고침</span>
          </button>
        </div>
      </div>

      {criteriaOpen && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-violet-500/30 bg-violet-950/20 p-3 text-xs">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="mr-1 font-semibold text-violet-200">프리셋:</span>
            {CRITERIA_PRESETS.map((preset) => {
              const isCurrent =
                criteria.max_playtime_mins === preset.criteria.max_playtime_mins &&
                criteria.dormant_days === preset.criteria.dormant_days;
              return (
                <button
                  key={preset.label}
                  type="button"
                  onClick={() => {
                    onApplyCriteria(preset.criteria);
                    setCriteriaOpen(false);
                  }}
                  className={`rounded-lg border px-2.5 py-1 font-medium transition ${
                    isCurrent
                      ? 'border-violet-400 bg-violet-400/20 text-violet-100'
                      : 'border-slate-700 bg-slate-900 text-slate-300 hover:border-violet-400/50'
                  }`}
                >
                  {preset.label}
                </button>
              );
            })}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <label className="inline-flex items-center gap-1.5 text-slate-300">
              <span>최대 플레이타임(분)</span>
              <input
                type="number"
                min={0}
                max={600}
                value={draftPlaytime}
                onChange={(e) => setDraftPlaytime(e.target.value)}
                className="w-20 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-xs text-white outline-none focus:border-violet-400"
              />
            </label>
            <label className="inline-flex items-center gap-1.5 text-slate-300">
              <span>미접속 기간(일)</span>
              <input
                type="number"
                min={30}
                max={3650}
                value={draftDormantDays}
                onChange={(e) => setDraftDormantDays(e.target.value)}
                className="w-20 rounded-lg border border-slate-700 bg-slate-950 px-2 py-1 text-xs text-white outline-none focus:border-violet-400"
              />
            </label>
            <button
              type="button"
              onClick={handleSubmitCriteria}
              className="rounded-lg bg-violet-400 px-3 py-1.5 text-xs font-bold text-slate-950 transition hover:bg-violet-300"
            >
              적용
            </button>
          </div>

          <div className="flex w-full flex-wrap items-center gap-1.5 border-t border-violet-500/20 pt-2.5">
            <span className="mr-1 font-semibold text-violet-200">보물함 도구:</span>
            <button
              type="button"
              onClick={onExportPrefsJson}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 font-medium text-slate-300 transition hover:border-violet-400/50"
            >
              <Download className="h-3.5 w-3.5" />
              보물함 백업 (JSON)
            </button>
            <button
              type="button"
              onClick={() => prefsFileInputRef.current?.click()}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 font-medium text-slate-300 transition hover:border-violet-400/50"
            >
              <Upload className="h-3.5 w-3.5" />
              보물함 복원 (JSON)
            </button>
            <input
              ref={prefsFileInputRef}
              type="file"
              accept=".json,application/json"
              className="hidden"
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file) onImportPrefsJson(file);
                e.target.value = '';
              }}
            />
          </div>
        </div>
      )}

      <div className="flex flex-wrap items-center gap-2.5">
        <div className="relative min-w-52 flex-1">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-500" />
          <input
            ref={searchInputRef}
            type="text"
            value={searchQuery}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder="제목·장르·개요 검색... (/ 단축키)"
            className="w-full rounded-xl border border-slate-800 bg-slate-950/80 py-2 pl-9 pr-8 text-xs text-white placeholder-slate-500 outline-none transition focus:border-sky-500"
          />
          {searchQuery && (
            <button
              type="button"
              onClick={() => onSearchChange('')}
              aria-label="검색어 지우기"
              className="absolute right-2.5 top-1/2 -translate-y-1/2 rounded p-0.5 text-slate-500 hover:text-slate-200"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
        </div>

        <select
          value={sortBy}
          onChange={(e) => onSortChange(e.target.value as SortOption)}
          aria-label="정렬 기준"
          className="rounded-xl border border-slate-800 bg-slate-950/80 px-3 py-2 text-xs font-medium text-slate-200 outline-none focus:border-sky-500"
        >
          <option value="treasure_desc">보물 추천순 (종합)</option>
          <option value="metacritic_desc">메타크리틱 높은 순</option>
          <option value="metacritic_asc">메타크리틱 낮은 순</option>
          <option value="steam_review_desc">Steam 평가 높은 순</option>
          <option value="price_desc">가격 높은 순</option>
          <option value="price_asc">가격 낮은 순</option>
          <option value="last_played_asc">오래 안 한 순</option>
          <option value="playtime_asc">플레이 시간 적은 순</option>
          <option value="playtime_desc">플레이 시간 많은 순</option>
          <option value="name_asc">이름 순 (A-Z)</option>
        </select>

        <select
          value={selectedGenre}
          onChange={(e) => onGenreChange(e.target.value)}
          aria-label="장르 필터"
          className="rounded-xl border border-slate-800 bg-slate-950/80 px-3 py-2 text-xs font-medium text-slate-200 outline-none focus:border-sky-500"
        >
          <option value="">전체 장르</option>
          {availableGenres.map((genre) => (
            <option key={genre} value={genre}>
              {genre}
            </option>
          ))}
        </select>

        <select
          value={priceFilter}
          onChange={(e) => onPriceFilterChange(e.target.value as PriceFilter)}
          aria-label="가격 필터"
          className="rounded-xl border border-slate-800 bg-slate-950/80 px-3 py-2 text-xs font-medium text-slate-200 outline-none focus:border-sky-500"
        >
          <option value="all">전체 가격</option>
          <option value="paid">유료 게임</option>
          <option value="free">무료 게임</option>
          <option value="discounted">할인 중</option>
        </select>

        <select
          value={platformFilter}
          onChange={(e) => onPlatformFilterChange(e.target.value as PlatformFilter)}
          aria-label="플랫폼 필터"
          className="rounded-xl border border-slate-800 bg-slate-950/80 px-3 py-2 text-xs font-medium text-slate-200 outline-none focus:border-sky-500"
        >
          <option value="all">전체 OS</option>
          <option value="windows">Windows</option>
          <option value="mac">macOS</option>
          <option value="linux">Linux</option>
        </select>

        <button
          type="button"
          aria-pressed={onlyWithScore}
          onClick={onToggleOnlyWithScore}
          className={`rounded-xl border px-3 py-2 text-xs font-semibold transition ${
            onlyWithScore
              ? 'border-sky-500/60 bg-sky-500/15 text-sky-300'
              : 'border-slate-800 bg-slate-950/70 text-slate-400 hover:text-slate-200'
          }`}
        >
          점수 있음만
        </button>

        <button
          type="button"
          aria-pressed={onlyMustPlay}
          onClick={onToggleOnlyMustPlay}
          className={`rounded-xl border px-3 py-2 text-xs font-semibold transition ${
            onlyMustPlay
              ? 'border-emerald-500/60 bg-emerald-500/15 text-emerald-300'
              : 'border-slate-800 bg-slate-950/70 text-slate-400 hover:text-slate-200'
          }`}
        >
          80점+ 명작
        </button>

        <button
          type="button"
          aria-pressed={onlyHiddenGems}
          onClick={onToggleOnlyHiddenGems}
          className={`rounded-xl border px-3 py-2 text-xs font-semibold transition ${
            onlyHiddenGems
              ? 'border-amber-400/60 bg-amber-400/15 text-amber-200'
              : 'border-slate-800 bg-slate-950/70 text-slate-400 hover:text-slate-200'
          }`}
        >
          숨은 보물 (Steam 85%+)
        </button>

        <button
          type="button"
          aria-pressed={onlyBookmarked}
          onClick={onToggleOnlyBookmarked}
          className={`inline-flex items-center gap-1 rounded-xl border px-3 py-2 text-xs font-semibold transition ${
            onlyBookmarked
              ? 'border-amber-400/60 bg-amber-400/15 text-amber-200'
              : 'border-slate-800 bg-slate-950/70 text-slate-400 hover:text-slate-200'
          }`}
        >
          <Bookmark className={`h-3.5 w-3.5 ${onlyBookmarked ? 'fill-current' : ''}`} />
          보물함 ({bookmarkedCount})
        </button>

        {hiddenCount > 0 && (
          <button
            type="button"
            aria-pressed={showHidden}
            onClick={onToggleShowHidden}
            className={`inline-flex items-center gap-1 rounded-xl border px-3 py-2 text-xs font-semibold transition ${
              showHidden
                ? 'border-violet-400/60 bg-violet-400/15 text-violet-200'
                : 'border-slate-800 bg-slate-950/70 text-slate-400 hover:text-slate-200'
            }`}
          >
            <EyeOff className="h-3.5 w-3.5" />
            숨김 ({hiddenCount})
          </button>
        )}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-slate-800/70 pt-2.5 text-xs">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-slate-400">
            현재 <strong className="text-white">{visibleCount.toLocaleString()}</strong>개 표시
            {visibleCount !== totalCount && (
              <span className="text-slate-500"> (대상 {totalCount.toLocaleString()}개 중)</span>
            )}
          </span>

          {activeFilterChips.map((chip) => (
            <button
              key={chip.label}
              type="button"
              onClick={chip.onClear}
              className="inline-flex items-center gap-1 rounded-full border border-sky-500/30 bg-sky-500/10 px-2.5 py-0.5 text-[11px] font-medium text-sky-200 transition hover:bg-sky-500/20"
            >
              <span>{chip.label}</span>
              <X className="h-3 w-3" />
            </button>
          ))}
        </div>

        {activeFilterChips.length > 0 && (
          <button
            type="button"
            onClick={onResetFilters}
            className="inline-flex items-center gap-1 text-[11px] font-semibold text-slate-400 transition hover:text-white"
          >
            <RotateCcw className="h-3 w-3" />
            필터 전체 초기화
          </button>
        )}
      </div>
    </div>
  );
}
