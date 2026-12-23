const METACRITIC_HOSTS = ['metacritic.com', 'www.metacritic.com'] as const;
const STEAM_STORE_HOSTS = ['store.steampowered.com'] as const;
const STEAM_PROFILE_HOSTS = [
  'steamcommunity.com',
  'www.steamcommunity.com',
  'store.steampowered.com',
] as const;
const STEAM_MEDIA_HOST_SUFFIXES = [
  '.steamstatic.com',
] as const;
const STEAM_MEDIA_EXACT_HOSTS = [
  'steamstatic.com',
  'steamcdn-a.akamaihd.net',
  'steamuserimages-a.akamaihd.net',
  'steamstore-a.akamaihd.net',
] as const;

const STEAM_LAUNCH_URL_PATTERN = /^steam:\/\/run\/[1-9]\d{0,9}$/;

function hostMatchesAllowlist(hostname: string, allowedHosts: readonly string[]): boolean {
  const lower = hostname.toLowerCase();
  if (!lower || lower.startsWith('.') || lower.endsWith('.')) {
    return false;
  }
  return allowedHosts.some((allowed) => {
    const normalized = allowed.toLowerCase();
    if (normalized.startsWith('.')) {
      return lower.endsWith(normalized) && lower.length > normalized.length;
    }
    return lower === normalized;
  });
}

export function sanitizeHttpUrl(
  raw: string | null | undefined,
  allowedHosts?: readonly string[],
  allowHttp = false,
): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;

  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return null;
  }

  const validScheme =
    parsed.protocol === 'https:' || (allowHttp && parsed.protocol === 'http:');
  if (!validScheme) {
    return null;
  }

  if (parsed.username || parsed.password) {
    return null;
  }

  if (allowedHosts && (parsed.port !== '' || !hostMatchesAllowlist(parsed.hostname, allowedHosts))) {
    return null;
  }

  return parsed.toString();
}

export function sanitizeMetacriticUrl(raw: string | null | undefined): string | null {
  return sanitizeHttpUrl(raw, [...METACRITIC_HOSTS, '.metacritic.com'], true);
}

export function sanitizeSteamStoreUrl(raw: string | null | undefined): string | null {
  return sanitizeHttpUrl(raw, STEAM_STORE_HOSTS, false);
}

export function sanitizeSteamProfileUrl(raw: string | null | undefined): string | null {
  return sanitizeHttpUrl(raw, STEAM_PROFILE_HOSTS, false);
}

export function sanitizeSteamImageUrl(raw: string | null | undefined): string | null {
  return sanitizeHttpUrl(
    raw,
    [...STEAM_MEDIA_EXACT_HOSTS, ...STEAM_MEDIA_HOST_SUFFIXES],
    false,
  );
}

export function sanitizeSteamLaunchUrl(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!STEAM_LAUNCH_URL_PATTERN.test(trimmed)) {
    return null;
  }
  return trimmed;
}

const AUTH_ERROR_MESSAGES: Record<string, string> = {
  cancelled: 'Steam 로그인이 취소되었습니다.',
  invalid_state: '로그인 상태 검증에 실패했습니다. 다시 로그인해 주세요.',
  invalid_response: 'Steam 인증 응답이 유효하지 않습니다. 다시 시도해 주세요.',
  replay_detected: '만료되었거나 이미 사용된 로그인 응답입니다. 다시 로그인해 주세요.',
  upstream_error: 'Steam 인증 서버와 통신하지 못했습니다. 잠시 후 다시 시도해 주세요.',
  session_failed: '세션 생성에 실패했습니다. 잠시 후 다시 시도해 주세요.',
};

export function resolveAuthErrorMessage(code: string | null | undefined): string | null {
  if (!code) return null;
  const normalized = code.trim().toLowerCase();
  if (!normalized) return null;
  const message = Object.hasOwn(AUTH_ERROR_MESSAGES, normalized)
    ? AUTH_ERROR_MESSAGES[normalized]
    : undefined;
  return message ?? 'Steam 로그인 중 오류가 발생했습니다. 다시 시도해 주세요.';
}
