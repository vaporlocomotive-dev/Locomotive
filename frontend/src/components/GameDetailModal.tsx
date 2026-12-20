import { useEffect } from 'react';
import {
  Bookmark,
  Calendar,
  ChevronLeft,
  ChevronRight,
  Clock,
  ExternalLink,
  Eye,
  EyeOff,
  History,
  Play,
  RefreshCw,
  X,
} from 'lucide-react';
import { formatDormantBadge, formatLastPlayed, formatPlaytime } from '../format';
import type { BacklogCriteria, BacklogGame } from '../types';
import { sanitizeSteamLaunchUrl, sanitizeSteamStoreUrl } from '../utils/url';
import { GameThumbnail } from './GameThumbnail';
import { PriceTag } from './PriceTag';
import { ReviewAndPlatformBadges } from './ReviewAndPlatformBadges';
import { ScoreBadge } from './ScoreBadge';

interface GameDetailModalProps {
  game: BacklogGame | null;
  criteria?: BacklogCriteria;
  currentIndex?: number;
  totalCount?: number;
  isBookmarked: boolean;
  isHidden: boolean;
  isRefreshing: boolean;
  onClose: () => void;
  onPrevGame?: () => void;
  onNextGame?: () => void;
  onToggleBookmark: (appId: number) => void;
  onToggleHidden: (appId: number) => void;
  onRefreshSingle: (appId: number) => void;
  onSelectGenre: (genre: string) => void;
}

export function GameDetailModal({
  game,
  criteria,
  currentIndex,
  totalCount,
  isBookmarked,
  isHidden,
  isRefreshing,
  onClose,
  onPrevGame,
  onNextGame,
  onToggleBookmark,
  onToggleHidden,
  onRefreshSingle,
  onSelectGenre,
}: GameDetailModalProps) {
  useEffect(() => {
    if (!game) return;
    const prevOverflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';

    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onClose();
        return;
      }
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (
        e.target instanceof HTMLElement &&
        (['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target.tagName) || e.target.isContentEditable)
      ) {
        return;
      }
      if (e.key === 'ArrowLeft' && onPrevGame) {
        e.preventDefault();
        onPrevGame();
      } else if (e.key === 'ArrowRight' && onNextGame) {
        e.preventDefault();
        onNextGame();
      } else if (e.key === 'b' || e.key === 'B') {
        e.preventDefault();
        onToggleBookmark(game.app_id);
      } else if (e.key === 'h' || e.key === 'H') {
        e.preventDefault();
        onToggleHidden(game.app_id);
      }
    };
    window.addEventListener('keydown', handleKey);
    return () => {
      document.body.style.overflow = prevOverflow;
      window.removeEventListener('keydown', handleKey);
    };
  }, [game, onClose, onPrevGame, onNextGame, onToggleBookmark, onToggleHidden]);

  if (!game) return null;

  const playtimeLabel = formatPlaytime(game.playtime_forever, true);
  const lastPlayedLabel = formatLastPlayed(game.last_played_at, game.playtime_forever);
  const safeStoreUrl = sanitizeSteamStoreUrl(game.store_url);
  const safeLaunchUrl = sanitizeSteamLaunchUrl(game.launch_url);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-labelledby="game-detail-title"
    >
      <div
        className="relative max-h-[90vh] w-full max-w-2xl overflow-y-auto rounded-3xl border border-slate-700/80 bg-[#0f1726] shadow-2xl shadow-black/70"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="relative aspect-[460/215] w-full overflow-hidden bg-slate-950">
          <GameThumbnail src={game.header_image_url} alt={game.name} />
          <div className="pointer-events-none absolute inset-0 bg-gradient-to-t from-[#0f1726] via-transparent to-black/30" />

          <button
            type="button"
            onClick={onClose}
            aria-label="닫기"
            className="absolute right-3.5 top-3.5 flex h-9 w-9 items-center justify-center rounded-full border border-slate-700/80 bg-slate-950/80 text-slate-200 backdrop-blur-sm transition hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>

          <div className="absolute bottom-3.5 left-4 right-4 flex items-end justify-between gap-3">
            <div className="flex flex-wrap gap-1.5">
              <span
                className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-xs font-semibold backdrop-blur-sm ${
                  game.playtime_forever === 0
                    ? 'border-sky-500/40 bg-sky-950/85 text-sky-300'
                    : game.playtime_forever <= (criteria?.max_playtime_mins ?? 60)
                      ? 'border-amber-500/40 bg-amber-950/85 text-amber-300'
                      : 'border-violet-500/40 bg-violet-950/85 text-violet-200'
                }`}
              >
                <Clock className="h-3.5 w-3.5" />
                {playtimeLabel}
              </span>
              {game.is_dormant_over_year && (
                <span className="inline-flex items-center gap-1 rounded-full border border-violet-400/40 bg-violet-950/85 px-2.5 py-0.5 text-xs font-semibold text-violet-200 backdrop-blur-sm">
                  <History className="h-3.5 w-3.5" />
                  {formatDormantBadge(criteria?.dormant_days, false)}
                </span>
              )}
            </div>

            <ScoreBadge
              score={game.metacritic_score}
              url={game.metacritic_url}
              status={game.metacritic_status}
            />
          </div>
        </div>

        <div className="space-y-4 p-6">
          <div>
            <div className="flex flex-wrap items-start justify-between gap-3">
              <h2
                id="game-detail-title"
                className="text-xl font-extrabold tracking-tight text-white sm:text-2xl"
              >
                {game.name}
              </h2>
              <span className="rounded-md border border-slate-800 bg-slate-950 px-2 py-0.5 text-[11px] font-mono text-slate-400">
                AppID {game.app_id}
              </span>
            </div>

            <div className="mt-3 flex flex-wrap items-center gap-3">
              <PriceTag
                isFree={game.is_free}
                priceFormatted={game.price_formatted}
                priceInitialFormatted={game.price_initial_formatted}
                discountPercent={game.discount_percent}
                status={game.metacritic_status}
              />

              {game.release_date && (
                <span className="inline-flex items-center gap-1 text-xs text-slate-400">
                  <Calendar className="h-3.5 w-3.5" />
                  {game.release_date}
                </span>
              )}

              {lastPlayedLabel && (
                <span className="inline-flex items-center gap-1 text-xs text-slate-400">
                  <History className="h-3.5 w-3.5" />
                  마지막 플레이: {lastPlayedLabel}
                </span>
              )}
            </div>

            <div className="mt-2.5">
              <ReviewAndPlatformBadges
                reviewPercent={game.steam_review_percent}
                reviewCount={game.steam_review_count}
                reviewLabel={game.steam_review_label}
                platforms={game.platforms}
              />
            </div>
          </div>

          {game.genres.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {game.genres.map((genre) => (
                <button
                  key={genre}
                  type="button"
                  onClick={() => {
                    onSelectGenre(genre);
                    onClose();
                  }}
                  title={`'${genre}' 장르로 필터링`}
                  className="rounded-lg border border-slate-700/80 bg-slate-900 px-2.5 py-1 text-xs font-medium text-slate-200 transition hover:border-sky-500/50 hover:text-sky-300"
                >
                  #{genre}
                </button>
              ))}
            </div>
          )}

          <div className="rounded-2xl border border-slate-800 bg-slate-950/60 p-4">
            <h3 className="text-xs font-semibold text-slate-400">게임 개요</h3>
            <p className="mt-1.5 text-sm leading-relaxed text-slate-200">
              {game.short_description ??
                (game.metacritic_status === 'pending'
                  ? 'Steam Store에서 게임 개요를 불러오는 중입니다...'
                  : '등록된 게임 개요가 없습니다.')}
            </p>
          </div>

          {typeof currentIndex === 'number' &&
            currentIndex >= 0 &&
            typeof totalCount === 'number' &&
            totalCount > 0 && (
              <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-slate-800/80 bg-slate-950/50 px-3 py-2 text-xs text-slate-400">
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    aria-label="이전 게임"
                    disabled={!onPrevGame}
                    onClick={() => onPrevGame?.()}
                    className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-slate-900 px-2 py-1 text-slate-200 transition hover:bg-slate-800 disabled:opacity-40"
                  >
                    <ChevronLeft className="h-3.5 w-3.5" />
                    이전
                  </button>
                  <span className="font-mono text-slate-300">
                    {currentIndex + 1} / {totalCount}
                  </span>
                  <button
                    type="button"
                    aria-label="다음 게임"
                    disabled={!onNextGame}
                    onClick={() => onNextGame?.()}
                    className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-slate-900 px-2 py-1 text-slate-200 transition hover:bg-slate-800 disabled:opacity-40"
                  >
                    다음
                    <ChevronRight className="h-3.5 w-3.5" />
                  </button>
                </div>
                <span className="text-[11px] text-slate-500">
                  ←/→ 이동 · B 보물함 · H 숨김 · ESC 닫기
                </span>
              </div>
            )}

          <div className="flex flex-wrap items-center justify-between gap-2.5 border-t border-slate-800 pt-4">
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => onToggleBookmark(game.app_id)}
                className={`inline-flex items-center gap-1.5 rounded-xl border px-3 py-2 text-xs font-semibold transition ${
                  isBookmarked
                    ? 'border-amber-400/50 bg-amber-400/15 text-amber-200'
                    : 'border-slate-700 bg-slate-900 text-slate-300 hover:bg-slate-800'
                }`}
              >
                <Bookmark className={`h-3.5 w-3.5 ${isBookmarked ? 'fill-current' : ''}`} />
                {isBookmarked ? '보물함 담김' : '보물함 담기'}
              </button>

              <button
                type="button"
                onClick={() => onToggleHidden(game.app_id)}
                className={`inline-flex items-center gap-1.5 rounded-xl border px-3 py-2 text-xs font-semibold transition ${
                  isHidden
                    ? 'border-sky-500/40 bg-sky-500/15 text-sky-200'
                    : 'border-slate-700 bg-slate-900 text-slate-300 hover:bg-slate-800'
                }`}
              >
                {isHidden ? (
                  <>
                    <Eye className="h-3.5 w-3.5" />
                    숨김 해제
                  </>
                ) : (
                  <>
                    <EyeOff className="h-3.5 w-3.5" />
                    목록에서 숨기기
                  </>
                )}
              </button>

              <button
                type="button"
                disabled={isRefreshing}
                onClick={() => onRefreshSingle(game.app_id)}
                className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-xs font-semibold text-slate-300 transition hover:bg-slate-800 disabled:opacity-50"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${isRefreshing ? 'animate-spin' : ''}`} />
                정보 다시 조회
              </button>
            </div>

            <div className="flex items-center gap-2">
              {safeStoreUrl && (
                <a
                  href={safeStoreUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900 px-3.5 py-2 text-xs font-semibold text-slate-200 transition hover:border-sky-500/50 hover:text-sky-300"
                >
                  <span>Steam 상점</span>
                  <ExternalLink className="h-3.5 w-3.5" />
                </a>
              )}
              {safeLaunchUrl && (
                <a
                  href={safeLaunchUrl}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-500 px-4 py-2 text-xs font-bold text-slate-950 transition hover:bg-emerald-400"
                >
                  <Play className="h-3.5 w-3.5 fill-current" />
                  <span>Steam 실행</span>
                </a>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
