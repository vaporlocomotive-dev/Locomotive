import { Bookmark, ExternalLink, Eye, EyeOff, Play } from 'lucide-react';
import { formatDormantBadge, formatLastPlayed, formatPlaytime } from '../format';
import type { BacklogCriteria, BacklogGame } from '../types';
import { sanitizeSteamLaunchUrl, sanitizeSteamStoreUrl } from '../utils/url';
import { GameThumbnail } from './GameThumbnail';
import { PriceTag } from './PriceTag';
import { ReviewAndPlatformBadges } from './ReviewAndPlatformBadges';
import { ScoreBadge } from './ScoreBadge';

interface GameTableProps {
  games: BacklogGame[];
  criteria?: BacklogCriteria;
  bookmarkedIds: ReadonlySet<number>;
  hiddenIds: ReadonlySet<number>;
  onOpenDetail: (game: BacklogGame) => void;
  onToggleBookmark: (appId: number) => void;
  onToggleHidden: (appId: number) => void;
  onSelectGenre: (genre: string) => void;
}

export function GameTable({
  games,
  criteria,
  bookmarkedIds,
  hiddenIds,
  onOpenDetail,
  onToggleBookmark,
  onToggleHidden,
  onSelectGenre,
}: GameTableProps) {
  return (
    <div className="overflow-hidden rounded-2xl border border-slate-800 bg-slate-900/75 shadow-xl shadow-black/25">
      <div className="overflow-x-auto">
        <table className="w-full border-collapse text-left text-sm">
          <thead>
            <tr className="border-b border-slate-800 bg-slate-950/70 text-xs font-semibold text-slate-400">
              <th className="px-4 py-3">게임 &amp; 개요</th>
              <th className="px-4 py-3">플레이 시간</th>
              <th className="px-4 py-3">메타크리틱</th>
              <th className="hidden px-4 py-3 xl:table-cell">Steam 평가</th>
              <th className="px-4 py-3">가격</th>
              <th className="hidden px-4 py-3 sm:table-cell">장르</th>
              <th className="hidden px-4 py-3 lg:table-cell">출시일</th>
              <th className="px-4 py-3 text-right">작업</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-800/70">
            {games.map((game) => {
              const lastPlayed = formatLastPlayed(game.last_played_at, game.playtime_forever);
              const isBookmarked = bookmarkedIds.has(game.app_id);
              const isHidden = hiddenIds.has(game.app_id);
              const safeStoreUrl = sanitizeSteamStoreUrl(game.store_url);
              const safeLaunchUrl = sanitizeSteamLaunchUrl(game.launch_url);

              return (
                <tr
                  key={game.app_id}
                  onClick={() => onOpenDetail(game)}
                  className={`cursor-pointer transition hover:bg-slate-800/45 ${
                    isHidden ? 'opacity-60' : ''
                  }`}
                >
                  <td className="max-w-md px-4 py-3">
                    <div className="flex items-center gap-3">
                      <div className="hidden h-11 w-22 shrink-0 overflow-hidden rounded-md bg-slate-950 sm:block">
                        <GameThumbnail
                          src={game.header_image_url}
                          alt={game.name}
                          iconClassName="h-4 w-4 text-slate-500"
                          showLabelOnFallback={false}
                        />
                      </div>
                      <div className="min-w-0">
                        <div className="truncate font-semibold text-white">{game.name}</div>
                        {game.short_description && (
                          <p className="mt-0.5 truncate text-xs text-slate-400">
                            {game.short_description}
                          </p>
                        )}
                      </div>
                    </div>
                  </td>
                  <td className="px-4 py-3 whitespace-nowrap">
                    <div className="flex flex-col items-start gap-1">
                      <div className="flex items-center gap-1.5">
                        <span
                          className={`inline-flex rounded-full px-2.5 py-0.5 text-xs font-semibold ${
                            game.playtime_forever === 0
                              ? 'bg-sky-500/15 text-sky-300'
                              : game.playtime_forever <= (criteria?.max_playtime_mins ?? 60)
                                ? 'bg-amber-500/15 text-amber-300'
                                : 'bg-violet-500/15 text-violet-300'
                          }`}
                        >
                          {formatPlaytime(game.playtime_forever)}
                        </span>
                        {game.is_dormant_over_year && (
                          <span className="rounded bg-violet-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-violet-200">
                            {formatDormantBadge(criteria?.dormant_days, true)}
                          </span>
                        )}
                      </div>
                      {lastPlayed && (
                        <span className="text-[11px] text-slate-400">{lastPlayed}</span>
                      )}
                    </div>
                  </td>
                  <td className="px-4 py-3" onClick={(e) => e.stopPropagation()}>
                    <ScoreBadge
                      score={game.metacritic_score}
                      url={game.metacritic_url}
                      status={game.metacritic_status}
                      size="sm"
                    />
                  </td>
                  <td className="hidden px-4 py-3 whitespace-nowrap xl:table-cell">
                    <ReviewAndPlatformBadges
                      reviewPercent={game.steam_review_percent}
                      reviewCount={game.steam_review_count}
                      reviewLabel={game.steam_review_label}
                      platforms={game.platforms}
                      compact
                    />
                  </td>
                  <td className="px-4 py-3 whitespace-nowrap">
                    <PriceTag
                      isFree={game.is_free}
                      priceFormatted={game.price_formatted}
                      priceInitialFormatted={game.price_initial_formatted}
                      discountPercent={game.discount_percent}
                      status={game.metacritic_status}
                    />
                  </td>
                  <td className="hidden px-4 py-3 sm:table-cell">
                    <div className="flex flex-wrap gap-1">
                      {game.genres.slice(0, 3).map((genre) => (
                        <button
                          key={genre}
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            onSelectGenre(genre);
                          }}
                          className="rounded border border-slate-800 bg-slate-950 px-2 py-0.5 text-[11px] text-slate-300 transition hover:border-sky-500/50 hover:text-sky-300"
                        >
                          {genre}
                        </button>
                      ))}
                      {game.genres.length > 3 && (
                        <span className="rounded border border-slate-800/80 bg-slate-950/70 px-1.5 py-0.5 text-[11px] text-slate-400">
                          +{game.genres.length - 3}
                        </span>
                      )}
                    </div>
                  </td>
                  <td className="hidden px-4 py-3 whitespace-nowrap text-xs text-slate-400 lg:table-cell">
                    {game.release_date ?? '—'}
                  </td>
                  <td
                    className="px-4 py-3 text-right whitespace-nowrap"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <div className="inline-flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => onToggleBookmark(game.app_id)}
                        title={isBookmarked ? '보물함에서 제거' : '보물함에 담기'}
                        className={`rounded-lg border p-1.5 transition ${
                          isBookmarked
                            ? 'border-amber-400/50 bg-amber-400/15 text-amber-300'
                            : 'border-slate-800 bg-slate-950/70 text-slate-400 hover:text-amber-300'
                        }`}
                      >
                        <Bookmark className={`h-3.5 w-3.5 ${isBookmarked ? 'fill-current' : ''}`} />
                      </button>
                      <button
                        type="button"
                        onClick={() => onToggleHidden(game.app_id)}
                        title={isHidden ? '숨김 해제' : '목록에서 숨기기'}
                        className={`rounded-lg border p-1.5 transition ${
                          isHidden
                            ? 'border-sky-500/40 bg-sky-500/15 text-sky-300'
                            : 'border-slate-800 bg-slate-950/70 text-slate-400 hover:text-slate-200'
                        }`}
                      >
                        {isHidden ? (
                          <Eye className="h-3.5 w-3.5" />
                        ) : (
                          <EyeOff className="h-3.5 w-3.5" />
                        )}
                      </button>
                      {safeStoreUrl && (
                        <a
                          href={safeStoreUrl}
                          target="_blank"
                          rel="noopener noreferrer"
                          className="inline-flex items-center gap-1 rounded-lg border border-slate-700 px-2.5 py-1 text-xs text-slate-300 hover:border-sky-500/50 hover:text-sky-300"
                        >
                          상점
                          <ExternalLink className="h-3 w-3" />
                        </a>
                      )}
                      {safeLaunchUrl && (
                        <a
                          href={safeLaunchUrl}
                          className="inline-flex items-center gap-1 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/20"
                        >
                          <Play className="h-3 w-3 fill-current" />
                          실행
                        </a>
                      )}
                    </div>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}
