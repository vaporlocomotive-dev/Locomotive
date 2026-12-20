import { ExternalLink, Gem, LogOut, RefreshCw, Sparkles } from 'lucide-react';
import { formatPlaytime } from '../format';
import type { BacklogCriteria, PlayerProfile } from '../types';
import { sanitizeSteamImageUrl, sanitizeSteamProfileUrl } from '../utils/url';

interface HeaderProps {
  player: PlayerProfile | null;
  criteria?: BacklogCriteria;
  authenticated: boolean;
  onSwitchAccount: () => void;
  onLogout: () => void;
}

export function Header({
  player,
  criteria,
  authenticated,
  onSwitchAccount,
  onLogout,
}: HeaderProps) {
  let subtitle =
    '미플레이(0분) · 1시간 이하(1~60분) · 1년 이상 미접속 게임 메타크리틱 & 개요 탐색';
  if (criteria && (criteria.max_playtime_mins !== 60 || criteria.dormant_days !== 365)) {
    const dormantText =
      criteria.dormant_days % 365 === 0
        ? `${criteria.dormant_days / 365}년 이상`
        : `${criteria.dormant_days}일 이상`;
    subtitle =
      criteria.max_playtime_mins === 0
        ? `미플레이(0분) · ${dormantText} 미접속 게임 메타크리틱 & 개요 탐색`
        : `미플레이(0분) · ${formatPlaytime(criteria.max_playtime_mins)} 이하(1~${criteria.max_playtime_mins}분) · ${dormantText} 미접속 게임 메타크리틱 & 개요 탐색`;
  }
  return (
    <header className="sticky top-0 z-30 border-b border-slate-800/80 bg-[#0b111d]/85 backdrop-blur-md">
      <div className="mx-auto flex max-w-7xl items-center justify-between gap-4 px-4 py-3.5 sm:px-6">
        <div className="flex items-center gap-3">
          <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-gradient-to-br from-sky-500 to-emerald-500 text-slate-950 shadow-lg shadow-sky-500/20">
            <Gem className="h-5 w-5" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-base font-bold tracking-tight text-white sm:text-lg">
                내 라이브러리에서 보물찾기
              </h1>
              <span className="hidden rounded-full border border-sky-500/30 bg-sky-500/10 px-2 py-0.5 text-[11px] font-medium text-sky-300 sm:inline-flex">
                Steam × Metacritic
              </span>
            </div>
            <p className="text-xs text-slate-400">{subtitle}</p>
          </div>
        </div>

        {player && (() => {
          const safeAvatarUrl = sanitizeSteamImageUrl(player.avatar_url);
          const safeProfileUrl = sanitizeSteamProfileUrl(player.profile_url);
          return (
          <div className="flex items-center gap-2.5 sm:gap-3">
            <div className="flex items-center gap-2.5 rounded-xl border border-slate-800 bg-slate-900/90 px-2.5 py-1.5">
              {safeAvatarUrl ? (
                <img
                  src={safeAvatarUrl}
                  alt={player.persona_name}
                  className="h-7 w-7 rounded-lg object-cover ring-1 ring-slate-700"
                />
              ) : (
                <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-slate-800 text-xs font-bold text-slate-300">
                  {player.persona_name.slice(0, 1).toUpperCase()}
                </div>
              )}

              <div className="hidden sm:block">
                <div className="flex items-center gap-1.5">
                  <span className="max-w-36 truncate text-xs font-semibold text-slate-100">
                    {player.persona_name}
                  </span>
                  {player.is_demo && (
                    <span className="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-amber-300">
                      <Sparkles className="h-2.5 w-2.5" />
                      데모
                    </span>
                  )}
                </div>
                {!player.is_demo && safeProfileUrl && (
                  <a
                    href={safeProfileUrl}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="inline-flex items-center gap-1 text-[11px] text-slate-400 hover:text-sky-300"
                  >
                    Steam 프로필
                    <ExternalLink className="h-2.5 w-2.5" />
                  </a>
                )}
              </div>
            </div>

            <button
              type="button"
              onClick={onSwitchAccount}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700/80 bg-slate-900 px-3 py-2 text-xs font-medium text-slate-200 transition hover:border-slate-600 hover:bg-slate-800"
            >
              <RefreshCw className="h-3.5 w-3.5" />
              <span className="hidden sm:inline">다른 계정</span>
            </button>

            {authenticated && (
              <button
                type="button"
                onClick={onLogout}
                title="로그아웃"
                className="inline-flex items-center gap-1.5 rounded-xl border border-rose-500/25 bg-rose-500/10 px-3 py-2 text-xs font-medium text-rose-200 transition hover:bg-rose-500/20"
              >
                <LogOut className="h-3.5 w-3.5" />
                <span className="hidden sm:inline">로그아웃</span>
              </button>
            )}
          </div>
          );
        })()}
      </div>
    </header>
  );
}
