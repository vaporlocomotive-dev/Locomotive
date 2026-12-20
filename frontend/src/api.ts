import type {
  AuthMeResponse,
  BacklogResponse,
  CacheDetailedStats,
  CachePurgeResult,
  ConfigResponse,
  CreateJobResponse,
  JobDoneEvent,
  JobStatusEvent,
  MetacriticItemEvent,
} from './types';

export class ApiError extends Error {
  public readonly code: string;
  public readonly status: number;

  constructor(code: string, message: string, status: number) {
    super(message);
    this.name = 'ApiError';
    this.code = code;
    this.status = status;
  }
}

interface ErrorEnvelope {
  error?: {
    code?: string;
    message?: string;
  };
}

async function requestJson<T>(url: string, init?: RequestInit): Promise<T> {
  const response = await fetch(url, {
    credentials: 'include',
    ...init,
    headers: {
      'Content-Type': 'application/json',
      ...(init?.headers ?? {}),
    },
  });

  if (!response.ok) {
    let code = 'HTTP_ERROR';
    let message = `요청 처리 중 오류가 발생했습니다 (HTTP ${response.status}).`;
    try {
      const data = (await response.json()) as ErrorEnvelope;
      if (data.error?.code) code = data.error.code;
      if (data.error?.message) message = data.error.message;
    } catch {
      // Ignore JSON parse failures on non-JSON error responses
    }
    throw new ApiError(code, message, response.status);
  }

  return (await response.json()) as T;
}

export function fetchConfig(): Promise<ConfigResponse> {
  return requestJson<ConfigResponse>('api/config');
}

export function fetchAuthMe(): Promise<AuthMeResponse> {
  return requestJson<AuthMeResponse>('api/auth/me');
}

export async function logout(): Promise<void> {
  await requestJson<{ ok: boolean }>('api/auth/logout', { method: 'POST' });
}

export function fetchCacheStats(): Promise<CacheDetailedStats> {
  return requestJson<CacheDetailedStats>('api/cache/stats');
}

export function purgeExpiredCache(): Promise<CachePurgeResult> {
  return requestJson<CachePurgeResult>('api/cache/purge-expired', { method: 'POST' });
}

export interface FetchBacklogParams {
  steamId?: string;
  input?: string;
  demo?: boolean;
  refreshCache?: boolean;
  maxPlaytimeMins?: number;
  dormantDays?: number;
}

export function fetchBacklog(params: FetchBacklogParams): Promise<BacklogResponse> {
  const search = new URLSearchParams();
  if (params.steamId) search.set('steam_id', params.steamId);
  if (params.input) search.set('input', params.input);
  if (params.demo) search.set('demo', 'true');
  if (params.refreshCache) search.set('refresh_cache', 'true');
  if (params.maxPlaytimeMins !== undefined) {
    search.set('max_playtime_mins', String(params.maxPlaytimeMins));
  }
  if (params.dormantDays !== undefined) {
    search.set('dormant_days', String(params.dormantDays));
  }

  const qs = search.toString();
  return requestJson<BacklogResponse>(`api/backlog${qs ? `?${qs}` : ''}`);
}

export function createMetacriticJob(
  appIds: number[],
  forceRefresh = false,
): Promise<CreateJobResponse> {
  return requestJson<CreateJobResponse>('api/metacritic/jobs', {
    method: 'POST',
    body: JSON.stringify({
      app_ids: appIds,
      force_refresh: forceRefresh,
    }),
  });
}

export interface MetacriticStreamHandlers {
  onItem: (event: MetacriticItemEvent) => void;
  onStatus: (event: JobStatusEvent) => void;
  onDone: (event: JobDoneEvent) => void;
  onError: (message: string) => void;
}

export function subscribeMetacriticJob(
  jobId: string,
  handlers: MetacriticStreamHandlers,
): () => void {
  const source = new EventSource(`api/metacritic/jobs/${encodeURIComponent(jobId)}/events`, {
    withCredentials: true,
  });

  let closedByDone = false;

  source.addEventListener('item', (evt: MessageEvent<string>) => {
    try {
      const payload = JSON.parse(evt.data) as MetacriticItemEvent;
      handlers.onItem(payload);
    } catch {
      // Ignore malformed chunk
    }
  });

  source.addEventListener('status', (evt: MessageEvent<string>) => {
    try {
      const payload = JSON.parse(evt.data) as JobStatusEvent;
      handlers.onStatus(payload);
    } catch {
      // Ignore malformed chunk
    }
  });

  source.addEventListener('done', (evt: MessageEvent<string>) => {
    closedByDone = true;
    try {
      const payload = JSON.parse(evt.data) as JobDoneEvent;
      handlers.onDone(payload);
    } finally {
      source.close();
    }
  });

  source.onerror = () => {
    if (closedByDone) {
      return;
    }
    source.close();
    handlers.onError('메타크리틱 스트리밍 연결이 중단되었습니다. 다시 시도할 수 있습니다.');
  };

  return () => {
    closedByDone = true;
    source.close();
  };
}
