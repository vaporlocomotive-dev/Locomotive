import { useState, type FormEvent } from 'react';
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  ExternalLink,
  History,
  Info,
  KeyRound,
  Search,
  Sparkles,
  X,
} from 'lucide-react';
import type { ConfigResponse } from '../types';
import type { RecentProfile } from '../utils/storage';
import { sanitizeSteamImageUrl } from '../utils/url';

interface ConnectPanelProps {
  config: ConfigResponse | null;
  loading: boolean;
  recentProfiles: RecentProfile[];
  onLookupInput: (input: string) => void;
  onLoadDemo: () => void;
  onSelectRecentProfile: (profile: RecentProfile) => void;
  onRemoveRecentProfile: (steamId: string) => void;
}

export function ConnectPanel({
  config,
  loading,
  recentProfiles,
  onLookupInput,
  onLoadDemo,
  onSelectRecentProfile,
  onRemoveRecentProfile,
}: ConnectPanelProps) {
  const [input, setInput] = useState('');

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    const trimmed = input.trim();
    if (!trimmed) return;
    onLookupInput(trimmed);
  };

  return (
    <section className="mx-auto max-w-5xl py-6 sm:py-10">
      <div className="mb-8 text-center">
        <div className="mb-3 inline-flex items-center gap-2 rounded-full border border-emerald-500/25 bg-emerald-500/10 px-3.5 py-1 text-xs font-semibold text-emerald-300">
          <CheckCircle2 className="h-3.5 w-3.5" />
          0분 미플레이 · 1~60분 플레이 · 1년 이상 미접속 게임 자동 필터링
        </div>
        <h2 className="text-2xl font-extrabold tracking-tight text-white sm:text-4xl">
          내 라이브러리에서 보물찾기
        </h2>
        <p className="mx-auto mt-3 max-w-2xl text-sm leading-relaxed text-slate-400 sm:text-base">
          Steam 계정을 연결하면 한 번도 실행하지 않은 게임, 1시간 이하로 플레이한 게임,
          그리고 플레이타임과 무관하게 1년 이상 손대지 않은 게임의 메타크리틱 점수·장르·가격·개요를
          한눈에 정리해 드립니다.
        </p>
      </div>

      {config && !config.steam_api_configured && (
        <div className="mb-6 flex flex-col gap-3 rounded-2xl border border-amber-500/30 bg-amber-500/10 p-4 text-sm text-amber-100 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-start gap-3">
            <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-amber-400" />
            <div>
              <p className="font-semibold text-amber-200">
                현재 서버에 <code className="rounded bg-amber-950/60 px-1.5 py-0.5">STEAM_API_KEY</code>가
                설정되어 있지 않습니다.
              </p>
              <p className="mt-1 text-xs text-amber-200/80">
                실제 Steam 라이브러리를 조회하려면{' '}
                <a
                  href="https://steamcommunity.com/dev/apikey"
                  target="_blank"
                  rel="noopener noreferrer"
                  className="inline-flex items-center gap-1 underline hover:text-white"
                >
                  Steam Dev API Key 페이지
                  <ExternalLink className="h-3 w-3" />
                </a>
                에서 키를 발급받아 <code className="rounded bg-amber-950/60 px-1">backend/.env</code>에
                입력하세요. 키 없이도 아래 <strong>데모 라이브러리</strong>로 실제 메타크리틱 조회를 바로
                체험할 수 있습니다.
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={loading}
            onClick={onLoadDemo}
            className="inline-flex shrink-0 items-center justify-center gap-2 rounded-xl bg-amber-400 px-4 py-2 text-xs font-bold text-slate-950 transition hover:bg-amber-300 disabled:opacity-50"
          >
            <Sparkles className="h-3.5 w-3.5" />
            데모 체험하기
          </button>
        </div>
      )}

      <div className="grid gap-5 md:grid-cols-2">
        {/* Option 1: Steam OpenID */}
        <div className="flex flex-col justify-between rounded-2xl border border-slate-800 bg-slate-900/75 p-6 shadow-xl shadow-black/30">
          <div>
            <div className="mb-4 inline-flex h-11 w-11 items-center justify-center rounded-xl border border-emerald-500/30 bg-emerald-500/10 text-emerald-400">
              <KeyRound className="h-5 w-5" />
            </div>
            <h3 className="text-lg font-bold text-white">Steam 공식 로그인 (OpenID 2.0)</h3>
            <p className="mt-2 text-sm leading-relaxed text-slate-400">
              Steam 공식 인증 페이지로 이동해 안전하게 로그인합니다. 비밀번호는 서버에 전달되지
              않으며 SteamID64만 세션 쿠키로 저장됩니다.
            </p>
          </div>

          <div className="mt-6">
            <a
              href="api/auth/steam/login"
              className="flex w-full items-center justify-center gap-2.5 rounded-xl bg-gradient-to-r from-[#4c6b22] to-[#5c7e10] px-5 py-3 text-sm font-bold text-white shadow-lg shadow-lime-950/50 transition hover:brightness-110"
            >
              <span>Steam으로 로그인</span>
              <ArrowRight className="h-4 w-4" />
            </a>
            <p className="mt-2.5 text-center text-[11px] text-slate-500">
              아래 안내에 따라 &ldquo;게임 세부 정보&rdquo;를 공개로 설정해야 조회할 수 있습니다.
            </p>
          </div>
        </div>

        {/* Option 2: Direct Steam URL / SteamID lookup */}
        <div className="flex flex-col justify-between rounded-2xl border border-slate-800 bg-slate-900/75 p-6 shadow-xl shadow-black/30">
          <div>
            <div className="mb-4 inline-flex h-11 w-11 items-center justify-center rounded-xl border border-sky-500/30 bg-sky-500/10 text-sky-400">
              <Search className="h-5 w-5" />
            </div>
            <h3 className="text-lg font-bold text-white">프로필 URL / SteamID 직접 조회</h3>
            <p className="mt-2 text-sm leading-relaxed text-slate-400">
              로그인 없이 공개 Steam 프로필 주소, 커스텀 ID 또는 17자리 SteamID64를 입력해 바로
              백로그를 분석합니다.
            </p>
          </div>

          <form onSubmit={handleSubmit} className="mt-6 space-y-3">
            <input
              type="text"
              value={input}
              onChange={(e) => setInput(e.target.value)}
              placeholder="예: https://steamcommunity.com/id/gabelogannewell 또는 76561198..."
              className="w-full rounded-xl border border-slate-700/80 bg-slate-950/80 px-4 py-3 text-sm text-white placeholder-slate-500 outline-none transition focus:border-sky-500 focus:ring-2 focus:ring-sky-500/20"
            />
            <button
              type="submit"
              disabled={loading || input.trim().length === 0}
              className="flex w-full items-center justify-center gap-2 rounded-xl bg-sky-500 px-5 py-3 text-sm font-bold text-slate-950 transition hover:bg-sky-400 disabled:cursor-not-allowed disabled:opacity-50"
            >
              <Search className="h-4 w-4" />
              <span>{loading ? '라이브러리 불러오는 중...' : '라이브러리 조회하기'}</span>
            </button>
          </form>
        </div>
      </div>

      {/* Steam privacy settings guide */}
      <div className="mt-6 rounded-2xl border border-slate-800/90 bg-slate-900/50 p-5">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-start gap-2.5">
            <Info className="mt-0.5 h-4 w-4 shrink-0 text-sky-400" />
            <div>
              <h3 className="text-sm font-bold text-slate-100">
                Steam &ldquo;게임 세부 정보&rdquo; 공개 설정 안내
              </h3>
              <p className="mt-0.5 text-xs text-slate-400">
                보유 게임 목록과 플레이 시간을 불러오려면 Steam 공개 설정이 필요합니다.
              </p>
            </div>
          </div>
          <a
            href="https://steamcommunity.com/my/edit/settings"
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-xl border border-sky-500/30 bg-sky-500/10 px-3.5 py-2 text-xs font-semibold text-sky-300 transition hover:bg-sky-500/20 hover:text-sky-200"
          >
            <span>Steam 공개 설정 열기</span>
            <ExternalLink className="h-3.5 w-3.5" />
          </a>
        </div>

        <ol className="mt-4 grid gap-3 sm:grid-cols-3">
          <li className="rounded-xl border border-slate-800/80 bg-slate-950/60 p-3.5">
            <p className="text-xs font-semibold text-slate-200">
              <span className="mr-1.5 text-sky-400">1.</span>프로필 수정 &gt; 공개 설정
            </p>
            <p className="mt-1 text-[11px] leading-relaxed text-slate-400">
              Steam 로그인 후 위 버튼으로 이동하거나 프로필의 <strong>프로필 수정 &gt; 공개 설정</strong>을
              엽니다.
            </p>
          </li>
          <li className="rounded-xl border border-slate-800/80 bg-slate-950/60 p-3.5">
            <p className="text-xs font-semibold text-slate-200">
              <span className="mr-1.5 text-sky-400">2.</span>게임 세부 정보 공개
            </p>
            <p className="mt-1 text-[11px] leading-relaxed text-slate-400">
              <strong>내 프로필</strong>과 <strong>게임 세부 정보</strong>를 모두{' '}
              <strong>공개</strong>로 변경합니다. (친구 전용·비공개는 조회 불가)
            </p>
          </li>
          <li className="rounded-xl border border-slate-800/80 bg-slate-950/60 p-3.5">
            <p className="text-xs font-semibold text-slate-200">
              <span className="mr-1.5 text-sky-400">3.</span>플레이 시간 비공개 해제
            </p>
            <p className="mt-1 text-[11px] leading-relaxed text-slate-400">
              미플레이·1시간 이하 필터링을 위해 아래 <strong>총 플레이 시간 비공개</strong> 체크를
              해제합니다.
            </p>
          </li>
        </ol>

        <p className="mt-3 text-[11px] text-slate-500">
          변경 사항은 Steam에 자동 저장되며, 반영까지 잠시 걸릴 수 있습니다.
        </p>
      </div>

      {/* Demo mode */}
      <div className="mt-6 flex flex-col items-center justify-between gap-4 rounded-2xl border border-slate-800/90 bg-slate-900/50 px-6 py-4 sm:flex-row">
        <div className="text-center sm:text-left">
          <p className="text-sm font-semibold text-slate-200">
            계정 연결 전에 동작부터 빠르게 확인해 보고 싶으신가요?
          </p>
          <p className="mt-0.5 text-xs text-slate-400">
            실제 Steam 게임 25종(미플레이 12개 · 1시간 이하 8개 · 1년 이상 미접속 6개)으로 실시간 메타크리틱 스트리밍과 캐시를 체험합니다.
          </p>
        </div>
        <button
          type="button"
          disabled={loading}
          onClick={onLoadDemo}
          className="inline-flex shrink-0 items-center gap-2 rounded-xl border border-slate-700 bg-slate-800/90 px-4 py-2.5 text-xs font-semibold text-white transition hover:border-sky-500/50 hover:bg-slate-800 disabled:opacity-50"
        >
          <Sparkles className="h-4 w-4 text-amber-400" />
          데모 라이브러리로 체험하기
        </button>
      </div>

      {recentProfiles.length > 0 && (
        <div className="mt-6 rounded-2xl border border-slate-800/90 bg-slate-900/50 p-5">
          <div className="mb-3 flex items-center gap-2 text-xs font-semibold text-slate-300">
            <History className="h-3.5 w-3.5 text-sky-400" />
            <span>최근 조회한 라이브러리</span>
          </div>
          <div className="flex flex-wrap gap-2.5">
            {recentProfiles.map((profile) => {
              const safeAvatarUrl = sanitizeSteamImageUrl(profile.avatar_url);
              return (
              <div
                key={profile.steam_id}
                className="group inline-flex items-center gap-2 rounded-xl border border-slate-800 bg-slate-950/75 p-1.5 pr-2 transition hover:border-sky-500/40"
              >
                <button
                  type="button"
                  disabled={loading}
                  onClick={() => onSelectRecentProfile(profile)}
                  className="inline-flex items-center gap-2 text-left disabled:opacity-50"
                >
                  {safeAvatarUrl ? (
                    <img
                      src={safeAvatarUrl}
                      alt={profile.persona_name}
                      className="h-7 w-7 rounded-lg object-cover"
                    />
                  ) : (
                    <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-slate-800 text-xs font-bold text-slate-300">
                      {profile.persona_name.slice(0, 1).toUpperCase()}
                    </div>
                  )}
                  <div>
                    <div className="flex items-center gap-1.5 text-xs font-semibold text-slate-100 group-hover:text-sky-300">
                      <span className="max-w-36 truncate">{profile.persona_name}</span>
                      {profile.is_demo && (
                        <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-amber-300">
                          데모
                        </span>
                      )}
                    </div>
                    <div className="text-[10px] text-slate-500">
                      {profile.is_demo ? 'Demo Library' : profile.steam_id}
                    </div>
                  </div>
                </button>
                <button
                  type="button"
                  onClick={() => onRemoveRecentProfile(profile.steam_id)}
                  aria-label={`${profile.persona_name} 기록 삭제`}
                  className="rounded-md p-1 text-slate-500 transition hover:bg-slate-800 hover:text-slate-200"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
              );
            })}
          </div>
        </div>
      )}
    </section>
  );
}
