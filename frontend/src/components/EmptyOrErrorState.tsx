import { AlertTriangle, ExternalLink, Lock, RotateCcw, SearchX, Sparkles } from 'lucide-react';

interface EmptyOrErrorStateProps {
  errorCode?: string | null;
  errorMessage?: string | null;
  isEmptyFilter?: boolean;
  onRetry?: () => void;
  onResetFilters?: () => void;
  onTryDemo?: () => void;
  onBackToConnect?: () => void;
}

export function EmptyOrErrorState({
  errorCode,
  errorMessage,
  isEmptyFilter,
  onRetry,
  onResetFilters,
  onTryDemo,
  onBackToConnect,
}: EmptyOrErrorStateProps) {
  if (isEmptyFilter) {
    return (
      <div className="flex flex-col items-center justify-center rounded-2xl border border-slate-800 bg-slate-900/60 px-6 py-14 text-center">
        <SearchX className="h-10 w-10 text-slate-500" />
        <h3 className="mt-3 text-base font-bold text-white">
          조건에 일치하는 게임이 없습니다
        </h3>
        <p className="mt-1 text-xs text-slate-400">
          검색어, 장르, 점수 필터를 조정하거나 초기화해 보세요.
        </p>
        {onResetFilters && (
          <button
            type="button"
            onClick={onResetFilters}
            className="mt-4 inline-flex items-center gap-1.5 rounded-xl bg-sky-500 px-4 py-2 text-xs font-bold text-slate-950 transition hover:bg-sky-400"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            필터 초기화
          </button>
        )}
      </div>
    );
  }

  if (errorCode === 'PRIVATE_PROFILE') {
    return (
      <div className="mx-auto max-w-2xl rounded-2xl border border-amber-500/35 bg-amber-500/10 p-6">
        <div className="flex items-start gap-3">
          <Lock className="mt-0.5 h-6 w-6 shrink-0 text-amber-400" />
          <div>
            <h3 className="text-base font-bold text-amber-200">
              Steam 게임 라이브러리가 비공개로 설정되어 있습니다
            </h3>
            <p className="mt-1 text-sm text-amber-100/85">
              Steam 정책상 &ldquo;게임 세부 정보&rdquo;가 공개 상태여야 보유 게임과 플레이 시간을
              조회할 수 있습니다.
            </p>
            <ol className="mt-3 list-inside list-decimal space-y-1 text-xs text-amber-100/90">
              <li>Steam 클라이언트 또는 웹사이트에서 본인 프로필로 이동합니다.</li>
              <li>
                <strong>프로필 수정 &gt; 공개 설정</strong> 메뉴를 엽니다.
              </li>
              <li>
                <strong>게임 세부 정보</strong> 항목을 <strong>공개</strong>로 변경하고, 총 플레이
                시간 비공개 체크를 해제합니다.
              </li>
              <li>자동 저장된 뒤 잠시 후 아래 다시 시도 버튼을 눌러 주세요.</li>
            </ol>
            <div className="mt-4 flex flex-wrap gap-2">
              <a
                href="https://steamcommunity.com/my/edit/settings"
                target="_blank"
                rel="noopener noreferrer"
                className="inline-flex items-center gap-1.5 rounded-xl border border-amber-400/40 bg-amber-500/15 px-4 py-2 text-xs font-semibold text-amber-100 transition hover:bg-amber-500/25"
              >
                <ExternalLink className="h-3.5 w-3.5" />
                Steam 공개 설정 열기
              </a>
              {onRetry && (
                <button
                  type="button"
                  onClick={onRetry}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-amber-400 px-4 py-2 text-xs font-bold text-slate-950 transition hover:bg-amber-300"
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                  다시 시도
                </button>
              )}
              {onBackToConnect && (
                <button
                  type="button"
                  onClick={onBackToConnect}
                  className="rounded-xl border border-amber-400/30 px-4 py-2 text-xs font-semibold text-amber-100 hover:bg-amber-500/15"
                >
                  다른 계정 선택
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="mx-auto max-w-2xl rounded-2xl border border-rose-500/30 bg-rose-500/10 p-6">
      <div className="flex items-start gap-3">
        <AlertTriangle className="mt-0.5 h-6 w-6 shrink-0 text-rose-400" />
        <div>
          <h3 className="text-base font-bold text-rose-200">
            라이브러리를 불러오지 못했습니다
          </h3>
          <p className="mt-1 text-sm text-rose-100/90">
            {errorMessage ?? '알 수 없는 오류가 발생했습니다.'}
          </p>
          <div className="mt-4 flex flex-wrap gap-2">
            {onRetry && (
              <button
                type="button"
                onClick={onRetry}
                className="inline-flex items-center gap-1.5 rounded-xl bg-rose-500 px-4 py-2 text-xs font-bold text-white transition hover:bg-rose-400"
              >
                <RotateCcw className="h-3.5 w-3.5" />
                다시 시도
              </button>
            )}
            {onTryDemo && (
              <button
                type="button"
                onClick={onTryDemo}
                className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900 px-4 py-2 text-xs font-semibold text-slate-200 hover:bg-slate-800"
              >
                <Sparkles className="h-3.5 w-3.5 text-amber-400" />
                데모로 체험하기
              </button>
            )}
            {onBackToConnect && (
              <button
                type="button"
                onClick={onBackToConnect}
                className="rounded-xl border border-rose-400/30 px-4 py-2 text-xs font-semibold text-rose-100 hover:bg-rose-500/15"
              >
                연결 화면으로 돌아가기
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
