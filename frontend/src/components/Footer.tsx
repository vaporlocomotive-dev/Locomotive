import { useEffect, useState } from 'react';

interface HealthCache {
  total_cached: number;
  with_score: number;
}

export function Footer() {
  const [cache, setCache] = useState<HealthCache | null>(null);

  useEffect(() => {
    let cancelled = false;
    fetch('/api/health')
      .then((res) => (res.ok ? res.json() : null))
      .then((data: { ok?: boolean; cache?: HealthCache } | null) => {
        if (cancelled) return;
        if (data?.ok && typeof data.cache?.total_cached === 'number') {
          setCache(data.cache);
        }
      })
      .catch(() => {
        // Cache counts are decorative; omit silently on failure.
      });
    return () => {
      cancelled = true;
    };
  }, []);

  return (
    <footer className="mt-10 border-t border-slate-800/80 bg-slate-900/70 px-4 py-6 text-center text-xs text-slate-400">
      <p className="text-sm font-semibold text-slate-200">내 라이브러리에서 보물찾기</p>
      {cache && (
        <p className="mt-1">
          캐시된 게임 {cache.total_cached.toLocaleString('ko-KR')}개 · 점수 보유{' '}
          {cache.with_score.toLocaleString('ko-KR')}개
        </p>
      )}
      <p className="mt-2 leading-relaxed text-slate-500">
        Steam은 Valve Corporation의 상표이고, Metacritic은 Metacritic, Inc.의 상표이며 각
        권리자의 소유입니다.
      </p>
    </footer>
  );
}