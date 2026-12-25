import { Bookmark, Clock, ExternalLink, Eye, EyeOff, History, Play } from 'lucide-react';
import { formatDormantBadge, formatLastPlayed, formatPlaytime } from '../format';
import type { BacklogCriteria, BacklogGame } from '../types';
import { shouldActivateCardOnKeyDown } from '../utils/games';
import { sanitizeSteamLaunchUrl, sanitizeSteamStoreUrl } from '../utils/url';
import { GameThumbnail } from './GameThumbnail';
import { PriceTag } from './PriceTag';
import { ReviewAndPlatformBadges } from './ReviewAndPlatformBadges';
import { ScoreBadge } from './ScoreBadge';

interface GameCardProps {
  game: BacklogGame;
  criteria?: BacklogCriteria;
  isBookmarked: boolean;
  isHidden: boolean;
  onOpenDetail: (game: BacklogGame) => void;
  onToggleBookmark: (appId: number) => void;
  onToggleHidden: (appId: number) => void;
  onSelectGenre: (genre: string) => void;
}

export function GameCard({
  game,
  criteria,
  isBookmarked,
  isHidden,
  onOpenDetail,
  onToggleBookmark,
  onToggleHidden,
  onSelectGenre,
}: GameCardProps) {
  const playtimeLabel = formatPlaytime(game.playtime_forever, true);
  const lastPlayedLabel = formatLastPlayed(game.last_played_at, game.playtime_forever);
  const safeStoreUrl = sanitizeSteamStoreUrl(game.store_url);
  const safeLaunchUrl = sanitizeSteamLaunchUrl(game.launch_url);

  const maxPlaytime = criteria?.max_playtime_mins ?? 60;
  const playtimeTone =
    game.playtime_forever === 0
      ? 'border-sky-500/35 bg-sky-950/85 text-sky-300'
      : game.playtime_forever <= maxPlaytime
        ? 'border-amber-500/35 bg-amber-950/85 text-amber-300'
        : 'border-violet-500/40 bg-violet-950/85 text-violet-200';

  return (
    <article
      tabIndex={0}
      onClick={() => onOpenDetail(game)}
      onKeyDown={(e) => {
        if (shouldActivateCardOnKeyDown(e)) {
          e.preventDefault();
          onOpenDetail(game);
        }
      }}
      className={`group flex cursor-pointer flex-col overflow-hidden rounded-2xl border bg-slate-900/75 shadow-lg shadow-black/25 outline-none transition hover:-translate-y-0.5 hover:border-slate-700 focus-visible:ring-2 focus-visible:ring-sky-500 ${
        isHidden
          ? 'border-slate-800/50 opacity-60'
          : isBookmarked
            ? 'border-amber-500/40'
            : 'border-slate-800/90'
      }`}
    >
      <div className="relative aspect-[460/215] w-full overflow-hidden bg-slate-950">
        <GameThumbnail
          src={game.header_image_url}
          alt={game.name}
          className="h-full w-full object-cover transition duration-300 group-hover:scale-105"
        />

        <div className="absolute left-2.5 top-2.5 flex flex-wrap gap-1.5">
          <span
            className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11px] font-semibold backdrop-blur-sm ${playtimeTone}`}
          >
            <Clock className="h-3 w-3" />
            {playtimeLabel}
          </span>
          {game.is_dormant_over_year && (
            <span className="inline-flex items-center gap-1 rounded-full border border-violet-400/40 bg-violet-950/85 px-2 py-0.5 text-[11px] font-semibold text-violet-200 backdrop-blur-sm">
              <History className="h-3 w-3" />
              {formatDormantBadge(criteria?.dormant_days, false)}
            </span>
          )}
        </div>

        <div
          className="absolute right-2.5 top-2.5"
          onClick={(e) => e.stopPropagation()}
        >
          <ScoreBadge
            score={game.metacritic_score}
            url={game.metacritic_url}
            status={game.metacritic_status}
          />
        </div>
      </div>

      <div className="flex flex-1 flex-col justify-between p-4">
        <div>
          <h3 className="line-clamp-2 text-sm font-bold leading-snug text-white group-hover:text-sky-200">
            {game.name}
          </h3>

          <div className="mt-2 flex flex-wrap items-center justify-between gap-2">
            <PriceTag
              isFree={game.is_free}
              priceFormatted={game.price_formatted}
              priceInitialFormatted={game.price_initial_formatted}
              discountPercent={game.discount_percent}
              status={game.metacritic_status}
            />
            {game.release_date && (
              <span className="text-[11px] text-slate-500">{game.release_date}</span>
            )}
          </div>

          {lastPlayedLabel && (
            <p className="mt-1.5 text-[11px] text-slate-400">
              마지막 플레이: {lastPlayedLabel}
            </p>
          )}

          <div className="mt-2">
            <ReviewAndPlatformBadges
              reviewPercent={game.steam_review_percent}
              reviewCount={game.steam_review_count}
              reviewLabel={game.steam_review_label}
              platforms={game.platforms}
              compact
            />
          </div>

          {game.genres.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1.5">
              {game.genres.slice(0, 3).map((genre) => (
                <button
                  key={genre}
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onSelectGenre(genre);
                  }}
                  title={`'${genre}' 장르로 필터링`}
                  className="rounded-md border border-slate-800 bg-slate-950/80 px-2 py-0.5 text-[11px] text-slate-300 transition hover:border-sky-500/50 hover:text-sky-300"
                >
                  {genre}
                </button>
              ))}
              {game.genres.length > 3 && (
                <span className="rounded-md border border-slate-800/80 bg-slate-950/60 px-1.5 py-0.5 text-[11px] text-slate-400">
                  +{game.genres.length - 3}
                </span>
              )}
            </div>
          )}

          {game.short_description && (
            <p className="mt-2.5 line-clamp-2 text-xs leading-relaxed text-slate-400">
              {game.short_description}
            </p>
          )}
        </div>

        <div
          className="mt-4 flex items-center justify-between gap-2 border-t border-slate-800/80 pt-3"
          onClick={(e) => e.stopPropagation()}
        >
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => onToggleBookmark(game.app_id)}
              title={isBookmarked ? '보물함에서 제거' : '보물함에 담기'}
              aria-label={isBookmarked ? '보물함에서 제거' : '보물함에 담기'}
              className={`rounded-lg border p-1.5 transition ${
                isBookmarked
                  ? 'border-amber-400/50 bg-amber-400/15 text-amber-300'
                  : 'border-slate-800 bg-slate-950/70 text-slate-400 hover:border-slate-700 hover:text-amber-300'
              }`}
            >
              <Bookmark className={`h-3.5 w-3.5 ${isBookmarked ? 'fill-current' : ''}`} />
            </button>
            <button
              type="button"
              onClick={() => onToggleHidden(game.app_id)}
              title={isHidden ? '숨김 해제' : '목록에서 숨기기'}
              aria-label={isHidden ? '숨김 해제' : '목록에서 숨기기'}
              className={`rounded-lg border p-1.5 transition ${
                isHidden
                  ? 'border-sky-500/40 bg-sky-500/15 text-sky-300'
                  : 'border-slate-800 bg-slate-950/70 text-slate-400 hover:border-slate-700 hover:text-slate-200'
              }`}
            >
              {isHidden ? <Eye className="h-3.5 w-3.5" /> : <EyeOff className="h-3.5 w-3.5" />}
            </button>
            {safeStoreUrl && (
              <a
                href={safeStoreUrl}
                target="_blank"
                rel="noopener noreferrer"
                className="ml-1 inline-flex items-center gap-1 text-xs font-medium text-slate-300 transition hover:text-sky-300"
              >
                <span>상점</span>
                <ExternalLink className="h-3 w-3" />
              </a>
            )}
          </div>

          {safeLaunchUrl && (
            <a
              href={safeLaunchUrl}
              className="inline-flex items-center gap-1 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1 text-xs font-semibold text-emerald-300 transition hover:bg-emerald-500/20"
            >
              <Play className="h-3 w-3 fill-current" />
              <span>Steam 실행</span>
            </a>
          )}
        </div>
      </div>
    </article>
  );
}
