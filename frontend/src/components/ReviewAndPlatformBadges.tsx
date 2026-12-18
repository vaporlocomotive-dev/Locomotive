import type { Platforms } from '../types';

interface ReviewAndPlatformBadgesProps {
  reviewPercent: number | null;
  reviewCount: number | null;
  reviewLabel: string | null;
  platforms: Platforms | null;
  compact?: boolean;
}

export function ReviewAndPlatformBadges({
  reviewPercent,
  reviewCount,
  reviewLabel,
  platforms,
  compact = false,
}: ReviewAndPlatformBadgesProps) {
  if (reviewPercent === null && platforms === null) {
    return null;
  }

  let reviewTone = 'border-rose-500/30 bg-rose-500/10 text-rose-300';
  if (reviewPercent !== null) {
    if (reviewPercent >= 80) {
      reviewTone = 'border-emerald-500/30 bg-emerald-500/10 text-emerald-300';
    } else if (reviewPercent >= 60) {
      reviewTone = 'border-amber-500/30 bg-amber-500/10 text-amber-300';
    }
  }

  return (
    <div className="flex flex-wrap items-center justify-between gap-1.5">
      {reviewPercent !== null ? (
        <span
          className={`inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[11px] font-medium ${reviewTone}`}
          title={
            reviewCount !== null
              ? `Steam 평가 ${reviewCount.toLocaleString('ko-KR')}개 기준`
              : undefined
          }
        >
          <span>Steam {reviewPercent}%</span>
          {!compact && reviewLabel && (
            <span className="opacity-85">· {reviewLabel}</span>
          )}
        </span>
      ) : (
        <span />
      )}

      {platforms && (
        <span className="inline-flex items-center gap-1 text-[10px] font-semibold text-slate-400">
          {platforms.windows && (
            <span className="rounded border border-slate-800 bg-slate-950/75 px-1.5 py-0.5">
              Win
            </span>
          )}
          {platforms.mac && (
            <span className="rounded border border-slate-800 bg-slate-950/75 px-1.5 py-0.5">
              Mac
            </span>
          )}
          {platforms.linux && (
            <span className="rounded border border-slate-800 bg-slate-950/75 px-1.5 py-0.5">
              Linux
            </span>
          )}
        </span>
      )}
    </div>
  );
}
