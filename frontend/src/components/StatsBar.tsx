import { Award, Clock, Gamepad, History, Library } from 'lucide-react';
import type { BacklogCriteria, BacklogGame, BacklogStats, BucketFilter } from '../types';

interface StatsBarProps {
  stats: BacklogStats;
  criteria: BacklogCriteria;
  games: BacklogGame[];
  activeBucket: BucketFilter;
  onSelectBucket: (bucket: BucketFilter) => void;
  onOpenTopGame: (game: BacklogGame) => void;
}

export function StatsBar({
  stats,
  criteria,
  games,
  activeBucket,
  onSelectBucket,
  onOpenTopGame,
}: StatsBarProps) {
  const scoredGames = games.filter((g) => g.metacritic_score !== null);
  const avgScore =
    scoredGames.length > 0
      ? Math.round(
          scoredGames.reduce((acc, g) => acc + (g.metacritic_score ?? 0), 0) /
            scoredGames.length,
        )
      : null;

  const topGame = scoredGames.reduce<BacklogGame | null>((best, current) => {
    if (!best) return current;
    return (current.metacritic_score ?? 0) > (best.metacritic_score ?? 0) ? current : best;
  }, null);

  const pricedGames = games.filter((g) => g.price_final_cents !== null);
  const totalValueKrw = Math.round(
    pricedGames.reduce((acc, g) => acc + (g.price_final_cents ?? 0), 0) / 100,
  );

  const cardRing = (bucket: BucketFilter, color: string) =>
    activeBucket === bucket
      ? `ring-2 ${color} border-transparent bg-slate-900`
      : 'border-slate-800 bg-slate-900/75 hover:border-slate-700';

  const underLimitLabel =
    criteria.max_playtime_mins === 60
      ? '1시간 이하 (1~60분)'
      : `${criteria.max_playtime_mins}분 이하 (1~${criteria.max_playtime_mins}분)`;
  const dormantLabel =
    criteria.dormant_days === 365
      ? '1년 이상 미접속'
      : `${criteria.dormant_days}일+ 미접속`;

  return (
    <div className="grid gap-3.5 sm:grid-cols-2 lg:grid-cols-5">
      <button
        type="button"
        aria-pressed={activeBucket === 'all'}
        onClick={() => onSelectBucket('all')}
        className={`rounded-2xl border p-4 text-left transition ${cardRing('all', 'ring-sky-500/70')}`}
      >
        <div className="flex items-center justify-between text-xs font-medium text-slate-400">
          <span>전체 보유 게임</span>
          <Library className="h-4 w-4 text-slate-400" />
        </div>
        <div className="mt-2 flex items-baseline gap-2">
          <span className="text-2xl font-extrabold text-white">
            {stats.total_owned_games.toLocaleString()}
          </span>
          <span className="text-xs text-slate-400">
            중 대상 {stats.target_count.toLocaleString()}개
          </span>
        </div>
        {pricedGames.length > 0 && (
          <p className="mt-1 truncate text-[11px] text-emerald-300/90">
            현재 상점가 합계 ₩ {totalValueKrw.toLocaleString('ko-KR')}
          </p>
        )}
      </button>

      <button
        type="button"
        aria-pressed={activeBucket === 'unplayed'}
        onClick={() => onSelectBucket('unplayed')}
        className={`rounded-2xl border p-4 text-left transition ${cardRing('unplayed', 'ring-sky-400/70')}`}
      >
        <div className="flex items-center justify-between text-xs font-medium text-slate-400">
          <span>미플레이 (0분)</span>
          <Gamepad className="h-4 w-4 text-sky-400" />
        </div>
        <div className="mt-2 flex items-baseline gap-2">
          <span className="text-2xl font-extrabold text-sky-300">
            {stats.unplayed_count.toLocaleString()}
          </span>
          <span className="text-xs text-slate-400">한 번도 실행 안 함</span>
        </div>
      </button>

      <button
        type="button"
        aria-pressed={activeBucket === 'under_one_hour'}
        onClick={() => onSelectBucket('under_one_hour')}
        className={`rounded-2xl border p-4 text-left transition ${cardRing('under_one_hour', 'ring-amber-400/70')}`}
      >
        <div className="flex items-center justify-between text-xs font-medium text-slate-400">
          <span>{underLimitLabel}</span>
          <Clock className="h-4 w-4 text-amber-400" />
        </div>
        <div className="mt-2 flex items-baseline gap-2">
          <span className="text-2xl font-extrabold text-amber-300">
            {stats.under_one_hour_count.toLocaleString()}
          </span>
          <span className="text-xs text-slate-400">초반만 플레이</span>
        </div>
      </button>

      <button
        type="button"
        aria-pressed={activeBucket === 'dormant_over_year'}
        onClick={() => onSelectBucket('dormant_over_year')}
        className={`rounded-2xl border p-4 text-left transition ${cardRing('dormant_over_year', 'ring-violet-400/70')}`}
      >
        <div className="flex items-center justify-between text-xs font-medium text-slate-400">
          <span>{dormantLabel}</span>
          <History className="h-4 w-4 text-violet-400" />
        </div>
        <div className="mt-2 flex items-baseline gap-2">
          <span className="text-2xl font-extrabold text-violet-300">
            {stats.dormant_over_year_count.toLocaleString()}
          </span>
          <span className="text-xs text-slate-400">플레이타임 무관</span>
        </div>
      </button>

      <div className="rounded-2xl border border-slate-800 bg-slate-900/75 p-4">
        <div className="flex items-center justify-between text-xs font-medium text-slate-400">
          <span>평균 메타크리틱 / 추천작</span>
          <Award className="h-4 w-4 text-emerald-400" />
        </div>
        <div className="mt-2 flex items-baseline gap-2">
          <span className="text-2xl font-extrabold text-emerald-300">
            {avgScore !== null ? `${avgScore}점` : '—'}
          </span>
          {topGame ? (
            <button
              type="button"
              onClick={() => onOpenTopGame(topGame)}
              title="최고 점수 게임 상세 보기"
              className="truncate text-xs text-slate-300 underline decoration-slate-700 underline-offset-2 transition hover:text-sky-300 hover:decoration-sky-400"
            >
              최고: {topGame.name} ({topGame.metacritic_score})
            </button>
          ) : (
            <span className="truncate text-xs text-slate-400">
              {scoredGames.length}개 점수 확인
            </span>
          )}
        </div>
      </div>
    </div>
  );
}
