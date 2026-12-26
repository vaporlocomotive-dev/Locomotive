export function formatPlaytime(minutes: number, includeSuffix = false): string {
  if (minutes === 0) {
    return '미플레이';
  }

  let formatted: string;
  if (minutes < 60) {
    formatted = `${minutes}분`;
  } else {
    const hours = Math.floor(minutes / 60);
    const rem = minutes % 60;
    formatted =
      hours < 100 && rem > 0
        ? `${hours}시간 ${rem}분`
        : `${hours.toLocaleString('ko-KR')}시간`;
  }

  return includeSuffix ? `${formatted} 플레이` : formatted;
}

export function formatLastPlayed(
  lastPlayedAt: number | null,
  playtimeForever: number,
  nowSecs = Math.floor(Date.now() / 1000),
): string | null {
  if (playtimeForever === 0) {
    return null;
  }
  if (lastPlayedAt === null) {
    return '오래전 플레이 (기록 없음)';
  }

  const diffSecs = Math.max(0, nowSecs - lastPlayedAt);
  const daySecs = 86_400;
  const yearSecs = 365 * daySecs;

  if (diffSecs < daySecs) {
    return '오늘 플레이';
  }
  if (diffSecs < 30 * daySecs) {
    return `${Math.floor(diffSecs / daySecs)}일 전`;
  }
  if (diffSecs < yearSecs) {
    return `${Math.min(11, Math.max(1, Math.floor(diffSecs / (30 * daySecs))))}개월 전`;
  }

  const years = Math.floor(diffSecs / yearSecs);
  const remMonths = Math.min(11, Math.floor((diffSecs % yearSecs) / (30 * daySecs)));
  const date = new Date(lastPlayedAt * 1000);
  const yyyyMm = `${date.getFullYear()}.${String(date.getMonth() + 1).padStart(2, '0')}`;

  return remMonths > 0
    ? `${years}년 ${remMonths}개월 전 (${yyyyMm})`
    : `${years}년 전 (${yyyyMm})`;
}

export function formatDormantBadge(dormantDays = 365, short = false): string {
  const label = dormantDays % 365 === 0 ? `${dormantDays / 365}년+` : `${dormantDays}일+`;
  return short ? label : `${label} 미접속`;
}

export function formatUnderLimitLabel(maxPlaytimeMins: number): string {
  if (maxPlaytimeMins === 0) {
    return '0분 (초반 플레이 제외)';
  }
  return maxPlaytimeMins === 60
    ? '1시간 이하 (1~60분)'
    : `${maxPlaytimeMins}분 이하 (1~${maxPlaytimeMins}분)`;
}
