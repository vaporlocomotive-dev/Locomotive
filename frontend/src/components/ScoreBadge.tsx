import { ExternalLink, Loader2 } from 'lucide-react';
import type { MetacriticStatus } from '../types';
import { sanitizeMetacriticUrl } from '../utils/url';

interface ScoreBadgeProps {
  score: number | null;
  url: string | null;
  status: MetacriticStatus;
  size?: 'sm' | 'md';
}

export function ScoreBadge({ score, url, status, size = 'md' }: ScoreBadgeProps) {
  const sizeClasses =
    size === 'sm' ? 'h-8 min-w-10 px-2 text-sm' : 'h-10 min-w-12 px-2.5 text-base';

  if (status === 'pending') {
    return (
      <span
        className={`inline-flex items-center justify-center gap-1.5 rounded-lg border border-sky-500/30 bg-sky-500/10 font-semibold text-sky-300 ${sizeClasses}`}
        title="메타크리틱 점수 조회 중"
      >
        <Loader2 className="h-3.5 w-3.5 animate-spin" />
        <span className="text-xs">조회중</span>
      </span>
    );
  }

  if (score === null) {
    const label = status === 'rate_limited' || status === 'error' ? '재시도 필요' : 'N/A';
    const tone =
      status === 'rate_limited' || status === 'error'
        ? 'border-amber-500/30 bg-amber-500/10 text-amber-300'
        : 'border-slate-700/80 bg-slate-800/80 text-slate-400';

    return (
      <span
        className={`inline-flex items-center justify-center rounded-lg border px-2.5 text-xs font-medium ${
          size === 'sm' ? 'h-8' : 'h-10'
        } ${tone}`}
        title={
          status === 'no_score'
            ? '등록된 메타크리틱 점수가 없습니다'
            : '점수를 가져오지 못했습니다'
        }
      >
        {label}
      </span>
    );
  }

  let colorClasses = 'bg-rose-500 text-white shadow-rose-500/20';
  if (score >= 75) {
    colorClasses = 'bg-emerald-500 text-slate-950 shadow-emerald-500/25';
  } else if (score >= 50) {
    colorClasses = 'bg-amber-400 text-slate-950 shadow-amber-400/25';
  }

  const safeUrl = sanitizeMetacriticUrl(url);

  const badge = (
    <span
      className={`inline-flex items-center justify-center gap-1 rounded-lg font-extrabold tracking-tight shadow-lg ${sizeClasses} ${colorClasses}`}
    >
      <span>{score}</span>
      {safeUrl && <ExternalLink className="h-3 w-3 opacity-75" />}
    </span>
  );

  if (safeUrl) {
    return (
      <a
        href={safeUrl}
        target="_blank"
        rel="noopener noreferrer"
        title="Metacritic 리뷰 페이지 열기"
        className="inline-flex transition-transform hover:scale-105"
      >
        {badge}
      </a>
    );
  }

  return badge;
}
