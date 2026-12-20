import { useEffect, useState } from 'react';
import { fetchCacheStats, purgeExpiredCache } from '../api';
import type { CacheDetailedStats } from '../types';

export function Footer() {
  const [cache, setCache] = useState<CacheDetailedStats | null>(null);
  const [purging, setPurging] = useState(false);
  const [purgeMessage, setPurgeMessage] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    fetchCacheStats()
      .then((data) => {
        if (!cancelled) {
          setCache(data);
        }
      })
      .catch(() => {
        // Cache counts are decorative; omit silently on failure.
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const handlePurgeExpired = async () => {
    if (purging) return;
    setPurging(true);
    setPurgeMessage(null);
    try {
      const result = await purgeExpiredCache();
      const total = result.deleted_metacritic + result.deleted_players;
      setPurgeMessage(
        total > 0
          ? `만료 캐시 ${total.toLocaleString('ko-KR')}건 정리 완료`
          : '정리할 만료 캐시가 없습니다',
      );
      try {
        const refreshed = await fetchCacheStats();
        setCache(refreshed);
      } catch {
        // Keep previous counts if refresh fails after purge.
      }
    } catch {
      setPurgeMessage('만료 캐시 정리 중 오류가 발생했습니다');
    } finally {
      setPurging(false);
    }
  };

  return (
    <footer className="mt-10 border-t border-slate-800/80 bg-slate-900/70 px-4 py-6 text-center text-xs text-slate-400">
      <p className="text-sm font-semibold text-slate-200">내 라이브러리에서 보물찾기</p>
      {cache && (
        <div className="mt-2 flex flex-wrap items-center justify-center gap-2">
          <p>
            캐시된 게임 {cache.total_cached.toLocaleString('ko-KR')}개 · 점수 보유{' '}
            {cache.with_score.toLocaleString('ko-KR')}개
            {cache.discounted_cached > 0 && (
              <> · 할인 중 {cache.discounted_cached.toLocaleString('ko-KR')}개</>
            )}
          </p>
          <button
            type="button"
            disabled={purging}
            onClick={() => void handlePurgeExpired()}
            className="rounded-lg border border-slate-700/80 bg-slate-950/70 px-2.5 py-1 text-[11px] font-medium text-slate-300 transition hover:border-sky-500/50 hover:text-sky-300 disabled:opacity-50"
          >
            {purging ? '정리 중...' : '만료 캐시 정리'}
          </button>
          {purgeMessage && <span className="text-[11px] text-sky-300">{purgeMessage}</span>}
        </div>
      )}
      <p className="mt-2 leading-relaxed text-slate-500">
        Steam은 Valve Corporation의 상표이고, Metacritic은 Metacritic, Inc.의 상표이며 각
        권리자의 소유입니다.
      </p>
    </footer>
  );
}
