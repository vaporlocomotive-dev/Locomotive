import { useEffect, useState } from 'react';
import { Bookmark, Dices, ExternalLink, Info, Play, Sparkles, X } from 'lucide-react';
import { formatLastPlayed, formatPlaytime } from '../format';
import type { BacklogGame } from '../types';
import { sanitizeSteamLaunchUrl, sanitizeSteamStoreUrl } from '../utils/url';
import { GameThumbnail } from './GameThumbnail';
import { PriceTag } from './PriceTag';
import { ReviewAndPlatformBadges } from './ReviewAndPlatformBadges';
import { ScoreBadge } from './ScoreBadge';

interface TreasurePickerModalProps {
  isOpen: boolean;
  game: BacklogGame | null;
  preferHighScore: boolean;
  isBookmarked: boolean;
  candidateCount: number;
  onChangeMode: (preferHighScore: boolean) => void;
  onReroll: () => void;
  onClose: () => void;
  onOpenDetail: (game: BacklogGame) => void;
  onToggleBookmark: (appId: number) => void;
}

export function TreasurePickerModal({
  isOpen,
  game,
  preferHighScore,
  isBookmarked,
  candidateCount,
  onChangeMode,
  onReroll,
  onClose,
  onOpenDetail,
  onToggleBookmark,
}: TreasurePickerModalProps) {
  const [rolling, setRolling] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    const prevOverflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';

    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onClose();
      }
    };
    window.addEventListener('keydown', handleKey);
    return () => {
      document.body.style.overflow = prevOverflow;
      window.removeEventListener('keydown', handleKey);
    };
  }, [isOpen, onClose]);

  useEffect(() => {
    if (!rolling) return;
    const timer = window.setTimeout(() => setRolling(false), 220);
    return () => window.clearTimeout(timer);
  }, [rolling]);

  if (!isOpen) return null;

  const triggerReroll = () => {
    setRolling(true);
    onReroll();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-labelledby="treasure-picker-title"
    >
      <div
        className="relative w-full max-w-lg overflow-hidden rounded-3xl border border-amber-500/35 bg-[#0f1726] shadow-2xl shadow-black/70"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-slate-800 px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-gradient-to-br from-amber-400 to-emerald-400 text-slate-950">
              <Sparkles className="h-4 w-4" />
            </div>
            <div>
              <h2 id="treasure-picker-title" className="text-base font-extrabold text-white">
                오늘의 보물 뽑기
              </h2>
              <p className="text-[11px] text-slate-400">
                현재 필터 조건 {candidateCount.toLocaleString()}개 중에서 골랐습니다
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={onClose}
            aria-label="닫기"
            className="flex h-8 w-8 items-center justify-center rounded-full border border-slate-800 bg-slate-900 text-slate-300 transition hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="p-5">
          <div className="mb-4 flex items-center gap-1.5 rounded-xl border border-slate-800 bg-slate-950/70 p-1">
            <button
              type="button"
              onClick={() => onChangeMode(true)}
              className={`flex-1 rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                preferHighScore
                  ? 'bg-amber-400 text-slate-950'
                  : 'text-slate-400 hover:text-white'
              }`}
            >
              명작 우선 (점수 가중)
            </button>
            <button
              type="button"
              onClick={() => onChangeMode(false)}
              className={`flex-1 rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                !preferHighScore
                  ? 'bg-sky-500 text-slate-950'
                  : 'text-slate-400 hover:text-white'
              }`}
            >
              완전 랜덤
            </button>
          </div>

          {!game ? (
            <div className="rounded-2xl border border-slate-800 bg-slate-950/60 p-8 text-center text-sm text-slate-400">
              추첨할 수 있는 게임이 없습니다. 필터를 조정해 주세요.
            </div>
          ) : (
            <div
              className={`overflow-hidden rounded-2xl border border-slate-800 bg-slate-900/80 transition-opacity duration-200 ${
                rolling ? 'opacity-60' : 'opacity-100'
              }`}
            >
              <div className="relative aspect-[460/215] w-full overflow-hidden bg-slate-950">
                <GameThumbnail src={game.header_image_url} alt={game.name} />
                <div className="absolute right-2.5 top-2.5">
                  <ScoreBadge
                    score={game.metacritic_score}
                    url={game.metacritic_url}
                    status={game.metacritic_status}
                  />
                </div>
                <div className="absolute left-2.5 top-2.5">
                  <span className="inline-flex rounded-full border border-slate-700/80 bg-slate-950/85 px-2.5 py-0.5 text-[11px] font-semibold text-slate-200 backdrop-blur-sm">
                    {formatPlaytime(game.playtime_forever, true)}
                  </span>
                </div>
              </div>

              <div className="space-y-2.5 p-4">
                <h3 className="text-lg font-extrabold text-white">{game.name}</h3>

                <div className="flex flex-wrap items-center justify-between gap-2">
                  <PriceTag
                    isFree={game.is_free}
                    priceFormatted={game.price_formatted}
                    priceInitialFormatted={game.price_initial_formatted}
                    discountPercent={game.discount_percent}
                    status={game.metacritic_status}
                  />
                  {formatLastPlayed(game.last_played_at, game.playtime_forever) && (
                    <span className="text-[11px] text-slate-400">
                      {formatLastPlayed(game.last_played_at, game.playtime_forever)}
                    </span>
                  )}
                </div>

                <ReviewAndPlatformBadges
                  reviewPercent={game.steam_review_percent}
                  reviewCount={game.steam_review_count}
                  reviewLabel={game.steam_review_label}
                  platforms={game.platforms}
                />

                {game.genres.length > 0 && (
                  <div className="flex flex-wrap gap-1.5">
                    {game.genres.slice(0, 4).map((genre) => (
                      <span
                        key={genre}
                        className="rounded-md border border-slate-800 bg-slate-950 px-2 py-0.5 text-[11px] text-slate-300"
                      >
                        {genre}
                      </span>
                    ))}
                  </div>
                )}

                {game.short_description && (
                  <p className="line-clamp-3 text-xs leading-relaxed text-slate-300">
                    {game.short_description}
                  </p>
                )}
              </div>
            </div>
          )}

          <div className="mt-4 flex flex-wrap items-center justify-between gap-2">
            <button
              type="button"
              disabled={!game}
              onClick={triggerReroll}
              className="inline-flex items-center gap-1.5 rounded-xl bg-amber-400 px-4 py-2.5 text-xs font-bold text-slate-950 transition hover:bg-amber-300 disabled:opacity-50"
            >
              <Dices className="h-4 w-4" />
              다른 보물 뽑기
            </button>

            {game && (
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onClick={() => onToggleBookmark(game.app_id)}
                  className={`inline-flex items-center gap-1 rounded-xl border px-3 py-2 text-xs font-semibold transition ${
                    isBookmarked
                      ? 'border-amber-400/50 bg-amber-400/15 text-amber-200'
                      : 'border-slate-700 bg-slate-900 text-slate-200 hover:bg-slate-800'
                  }`}
                >
                  <Bookmark className={`h-3.5 w-3.5 ${isBookmarked ? 'fill-current' : ''}`} />
                  보물함
                </button>
                <button
                  type="button"
                  onClick={() => {
                    onClose();
                    onOpenDetail(game);
                  }}
                  className="inline-flex items-center gap-1 rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-xs font-semibold text-slate-200 hover:bg-slate-800"
                >
                  <Info className="h-3.5 w-3.5" />
                  상세
                </button>
                {(() => {
                  const safeStoreUrl = sanitizeSteamStoreUrl(game.store_url);
                  const safeLaunchUrl = sanitizeSteamLaunchUrl(game.launch_url);
                  return (
                    <>
                      {safeStoreUrl && (
                        <a
                          href={safeStoreUrl}
                          target="_blank"
                          rel="noopener noreferrer"
                          className="inline-flex items-center gap-1 rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-xs font-semibold text-slate-200 hover:text-sky-300"
                        >
                          상점
                          <ExternalLink className="h-3 w-3" />
                        </a>
                      )}
                      {safeLaunchUrl && (
                        <a
                          href={safeLaunchUrl}
                          className="inline-flex items-center gap-1 rounded-xl bg-emerald-500 px-3.5 py-2 text-xs font-bold text-slate-950 hover:bg-emerald-400"
                        >
                          <Play className="h-3.5 w-3.5 fill-current" />
                          실행
                        </a>
                      )}
                    </>
                  );
                })()}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
