import { useEffect, useState } from 'react';
import { BarChart3, Check, Copy, Gem, Sparkles } from 'lucide-react';
import type { BacklogGame } from '../types';
import {
  buildInsightsShareText,
  computeLibraryInsights,
  type ScoreTierFilter,
} from '../utils/games';

interface InsightsPanelProps {
  personaName: string;
  totalOwnedGames: number;
  targetCount: number;
  games: BacklogGame[];
  activeScoreTier: ScoreTierFilter;
  selectedGenre: string;
  onSelectScoreTier: (tier: ScoreTierFilter) => void;
  onSelectGenre: (genre: string) => void;
  onlyMustPlay: boolean;
  onlyHiddenGems: boolean;
  onFilterMustPlayUnplayed: () => void;
  onToggleOnlyHiddenGems: () => void;
}

export function InsightsPanel({
  personaName,
  totalOwnedGames,
  targetCount,
  games,
  activeScoreTier,
  selectedGenre,
  onSelectScoreTier,
  onSelectGenre,
  onlyMustPlay,
  onlyHiddenGems,
  onFilterMustPlayUnplayed,
  onToggleOnlyHiddenGems,
}: InsightsPanelProps) {
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1800);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const insights = computeLibraryInsights(games);
  const topGame = games.reduce<BacklogGame | null>((best, curr) => {
    if (curr.metacritic_score === null) return best;
    if (!best || (best.metacritic_score ?? -1) < curr.metacritic_score) return curr;
    return best;
  }, null);

  const tierRows: {
    id: ScoreTierFilter;
    label: string;
    count: number;
    barClass: string;
  }[] = [
    {
      id: '90plus',
      label: '90점+ 역대급',
      count: insights.scoreTiers.tier90Plus,
      barClass: 'bg-emerald-400',
    },
    {
      id: '80to89',
      label: '80~89점 명작',
      count: insights.scoreTiers.tier80To89,
      barClass: 'bg-emerald-500/80',
    },
    {
      id: '75to79',
      label: '75~79점 호평',
      count: insights.scoreTiers.tier75To79,
      barClass: 'bg-teal-400/80',
    },
    {
      id: '50to74',
      label: '50~74점 무난',
      count: insights.scoreTiers.tier50To74,
      barClass: 'bg-amber-400',
    },
    {
      id: 'under50',
      label: '50점 미만',
      count: insights.scoreTiers.tierUnder50,
      barClass: 'bg-rose-500',
    },
    {
      id: 'no_score',
      label: '점수 미등록',
      count: insights.scoreTiers.noScore,
      barClass: 'bg-slate-600',
    },
  ];

  const maxTierCount = Math.max(1, ...tierRows.map((r) => r.count));
  const maxGenreCount = Math.max(1, ...insights.topGenres.map((g) => g.count));

  const handleCopySummary = async () => {
    const text = buildInsightsShareText(
      personaName,
      totalOwnedGames,
      targetCount,
      insights,
      topGame,
    );
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
    } catch {
      // Ignore clipboard permissions error
    }
  };

  return (
    <section className="rounded-2xl border border-slate-800 bg-slate-900/80 p-5 shadow-lg shadow-black/20">
      <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <BarChart3 className="h-4 w-4 text-sky-400" />
          <h3 className="text-sm font-extrabold text-white">보물 인사이트 리포트</h3>
          <span className="text-xs text-slate-400">
            (막대를 클릭하면 해당 조건으로 바로 필터링됩니다)
          </span>
        </div>

        <button
          type="button"
          onClick={() => void handleCopySummary()}
          className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-800 px-3 py-1.5 text-xs font-semibold text-slate-200 transition hover:border-sky-500/50 hover:text-white"
        >
          {copied ? (
            <>
              <Check className="h-3.5 w-3.5 text-emerald-400" />
              <span className="text-emerald-300">리포트 복사됨</span>
            </>
          ) : (
            <>
              <Copy className="h-3.5 w-3.5" />
              <span>리포트 요약 복사</span>
            </>
          )}
        </button>
      </div>

      <div className="grid gap-5 lg:grid-cols-3">
        {/* Column 1: Metacritic Score Tiers */}
        <div className="rounded-xl border border-slate-800/80 bg-slate-950/60 p-4">
          <h4 className="mb-3 text-xs font-semibold text-slate-300">메타크리틱 점수 분포</h4>
          <div className="space-y-2">
            {tierRows.map((row) => {
              const active = activeScoreTier === row.id;
              const widthPct = row.count > 0 ? Math.max(6, Math.round((row.count / maxTierCount) * 100)) : 0;
              return (
                <button
                  key={row.id}
                  type="button"
                  onClick={() => onSelectScoreTier(active ? 'all' : row.id)}
                  className={`flex w-full items-center gap-2.5 rounded-lg px-2 py-1 text-left text-xs transition ${
                    active ? 'bg-sky-500/15 ring-1 ring-sky-500/50' : 'hover:bg-slate-900'
                  }`}
                >
                  <span className="w-24 shrink-0 text-slate-300">{row.label}</span>
                  <div className="h-2 flex-1 overflow-hidden rounded-full bg-slate-800">
                    <div
                      className={`h-full rounded-full transition-all ${row.barClass}`}
                      style={{ width: `${widthPct}%` }}
                    />
                  </div>
                  <span className="w-8 text-right font-mono font-semibold text-slate-200">
                    {row.count}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        {/* Column 2: Top Dormant Genres */}
        <div className="rounded-xl border border-slate-800/80 bg-slate-950/60 p-4">
          <h4 className="mb-3 text-xs font-semibold text-slate-300">잠든 상위 장르 TOP 6</h4>
          {insights.topGenres.length === 0 ? (
            <p className="py-8 text-center text-xs text-slate-500">
              장르 정보를 불러오는 중입니다...
            </p>
          ) : (
            <div className="space-y-2">
              {insights.topGenres.map((item) => {
                const active = selectedGenre === item.genre;
                const widthPct = Math.max(8, Math.round((item.count / maxGenreCount) * 100));
                return (
                  <button
                    key={item.genre}
                    type="button"
                    onClick={() => onSelectGenre(active ? '' : item.genre)}
                    className={`flex w-full items-center gap-2.5 rounded-lg px-2 py-1 text-left text-xs transition ${
                      active ? 'bg-sky-500/15 ring-1 ring-sky-500/50' : 'hover:bg-slate-900'
                    }`}
                  >
                    <span className="w-24 shrink-0 truncate text-slate-200">{item.genre}</span>
                    <div className="h-2 flex-1 overflow-hidden rounded-full bg-slate-800">
                      <div
                        className="h-full rounded-full bg-sky-400/85"
                        style={{ width: `${widthPct}%` }}
                      />
                    </div>
                    <span className="w-16 shrink-0 text-right font-mono text-[11px] text-slate-300">
                      {item.count}개
                      {item.avgScore !== null ? ` · ${item.avgScore}` : ''}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* Column 3: Treasure Highlights */}
        <div className="flex flex-col justify-between gap-3 rounded-xl border border-slate-800/80 bg-slate-950/60 p-4">
          <h4 className="text-xs font-semibold text-slate-300">핵심 보물 하이라이트</h4>

          <div className="space-y-2.5">
            <button
              type="button"
              onClick={onFilterMustPlayUnplayed}
              className={`flex w-full cursor-pointer items-center justify-between rounded-xl border bg-emerald-500/10 px-3 py-2.5 text-left transition hover:border-emerald-400/60 ${
                onlyMustPlay
                  ? 'border-emerald-400 ring-2 ring-emerald-400/40'
                  : 'border-emerald-500/20'
              }`}
            >
              <div className="flex items-center gap-2 text-xs text-emerald-100">
                <Gem className="h-4 w-4 text-emerald-400" />
                <span>80점+ 미플레이 명작</span>
              </div>
              <span className="text-sm font-extrabold text-emerald-300">
                {insights.mustPlayUnplayedCount}개
                <span className="ml-1 text-[11px] font-normal text-emerald-200/75">
                  / 총 {insights.mustPlayCount}개
                </span>
              </span>
            </button>

            <div className="flex items-center justify-between rounded-xl border border-slate-800 bg-slate-900/70 px-3 py-2.5">
              <span className="text-xs text-slate-300">80점+ 명작 상점가 합계</span>
              <span className="text-sm font-extrabold text-white">
                ₩ {insights.mustPlayValueKrw.toLocaleString('ko-KR')}
              </span>
            </div>

            <button
              type="button"
              aria-pressed={onlyHiddenGems}
              onClick={onToggleOnlyHiddenGems}
              className={`flex w-full cursor-pointer items-center justify-between rounded-xl border bg-amber-500/10 px-3 py-2.5 text-left transition hover:border-amber-400/60 ${
                onlyHiddenGems
                  ? 'border-amber-400 ring-2 ring-amber-400/40'
                  : 'border-amber-500/20'
              }`}
            >
              <div className="flex items-center gap-2 text-xs text-amber-100">
                <Sparkles className="h-4 w-4 text-amber-400" />
                <span>메타크리틱 미등록 Steam 85%+</span>
              </div>
              <span className="text-sm font-extrabold text-amber-300">
                {insights.steamHiddenGemsCount}개
              </span>
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
