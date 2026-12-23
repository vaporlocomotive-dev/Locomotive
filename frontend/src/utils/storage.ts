import type { ViewMode } from '../types.ts';
import { sanitizeSteamImageUrl } from './url.ts';

export interface AccountPrefs {
  bookmarks: number[];
  hidden: number[];
}

export interface RecentProfile {
  steam_id: string;
  persona_name: string;
  avatar_url: string;
  is_demo: boolean;
  last_viewed_at: number;
}

const PREFS_KEY_PREFIX = 'treasure_backlog_prefs_v1:';
const RECENT_KEY = 'treasure_backlog_recent_v1';
const VIEW_MODE_KEY = 'treasure_backlog_view_mode_v1';
const MAX_RECENT_PROFILES = 5;

function getStorage(): Storage | null {
  try {
    if (typeof window !== 'undefined' && window.localStorage) {
      return window.localStorage;
    }
  } catch {
    // Ignore storage access restrictions
  }
  return null;
}

export function loadAccountPrefs(steamId: string): AccountPrefs {
  const storage = getStorage();
  if (!storage || !steamId) {
    return { bookmarks: [], hidden: [] };
  }
  try {
    const raw = storage.getItem(`${PREFS_KEY_PREFIX}${steamId}`);
    if (!raw) return { bookmarks: [], hidden: [] };
    const parsed = JSON.parse(raw) as Partial<AccountPrefs>;
    const bookmarks = Array.isArray(parsed.bookmarks)
      ? parsed.bookmarks.filter((n): n is number => typeof n === 'number' && Number.isInteger(n))
      : [];
    const hidden = Array.isArray(parsed.hidden)
      ? parsed.hidden.filter((n): n is number => typeof n === 'number' && Number.isInteger(n))
      : [];
    return { bookmarks, hidden };
  } catch {
    return { bookmarks: [], hidden: [] };
  }
}

export function saveAccountPrefs(steamId: string, prefs: AccountPrefs): void {
  const storage = getStorage();
  if (!storage || !steamId) return;
  try {
    storage.setItem(`${PREFS_KEY_PREFIX}${steamId}`, JSON.stringify(prefs));
  } catch {
    // Ignore quota errors
  }
}

export function buildHiddenUndoPrefs(
  latestBookmarks: ReadonlySet<number>,
  currentHidden: ReadonlySet<number>,
  appId: number,
): AccountPrefs {
  const hidden = new Set(currentHidden);
  hidden.delete(appId);
  return {
    bookmarks: Array.from(latestBookmarks),
    hidden: Array.from(hidden),
  };
}

export function loadRecentProfiles(): RecentProfile[] {
  const storage = getStorage();
  if (!storage) return [];
  try {
    const raw = storage.getItem(RECENT_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (item): item is RecentProfile =>
          Boolean(item) &&
          typeof item.steam_id === 'string' &&
          typeof item.persona_name === 'string' &&
          typeof item.avatar_url === 'string' &&
          typeof item.is_demo === 'boolean' &&
          typeof item.last_viewed_at === 'number',
      )
      .map((item) => ({
        ...item,
        avatar_url: sanitizeSteamImageUrl(item.avatar_url) ?? '',
      }));
  } catch {
    return [];
  }
}

export function saveRecentProfile(profile: Omit<RecentProfile, 'last_viewed_at'>): RecentProfile[] {
  const sanitizedProfile = {
    ...profile,
    avatar_url: sanitizeSteamImageUrl(profile.avatar_url) ?? '',
  };
  const current = loadRecentProfiles().filter((p) => p.steam_id !== sanitizedProfile.steam_id);
  const next: RecentProfile[] = [
    { ...sanitizedProfile, last_viewed_at: Date.now() },
    ...current,
  ].slice(0, MAX_RECENT_PROFILES);

  const storage = getStorage();
  if (storage) {
    try {
      storage.setItem(RECENT_KEY, JSON.stringify(next));
    } catch {
      // Ignore quota errors
    }
  }
  return next;
}

export function removeRecentProfile(steamId: string): RecentProfile[] {
  const next = loadRecentProfiles().filter((p) => p.steam_id !== steamId);
  const storage = getStorage();
  if (storage) {
    try {
      storage.setItem(RECENT_KEY, JSON.stringify(next));
    } catch {
      // Ignore quota errors
    }
  }
  return next;
}

export function loadViewMode(): ViewMode {
  const storage = getStorage();
  if (!storage) return 'grid';
  try {
    const val = storage.getItem(VIEW_MODE_KEY);
    return val === 'table' ? 'table' : 'grid';
  } catch {
    return 'grid';
  }
}

export function saveViewMode(mode: ViewMode): void {
  const storage = getStorage();
  if (!storage) return;
  try {
    storage.setItem(VIEW_MODE_KEY, mode);
  } catch {
    // Ignore quota errors
  }
}

export function exportAccountPrefsJson(steamId: string, prefs: AccountPrefs): string {
  return JSON.stringify(
    {
      version: 1,
      steam_id: steamId,
      exported_at: new Date().toISOString(),
      bookmarks: [...prefs.bookmarks],
      hidden: [...prefs.hidden],
    },
    null,
    2,
  );
}

function sanitizeIdList(value: unknown): number[] | null {
  if (!Array.isArray(value)) return null;
  const seen = new Set<number>();
  const result: number[] = [];
  for (const entry of value) {
    if (typeof entry === 'number' && Number.isSafeInteger(entry) && entry >= 0) {
      if (!seen.has(entry)) {
        seen.add(entry);
        result.push(entry);
      }
    }
  }
  return result;
}

// Backup files are a few KiB at most; reject oversized input before parsing (DoS guard).
export const MAX_IMPORT_JSON_BYTES = 1024 * 1024;

export function parseImportedAccountPrefs(rawJson: string): AccountPrefs | null {
  if (rawJson.length > MAX_IMPORT_JSON_BYTES) return null;
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson);
  } catch {
    return null;
  }
  if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
    return null;
  }
  const candidate = parsed as { bookmarks?: unknown; hidden?: unknown };
  const hasBookmarks = candidate.bookmarks !== undefined;
  const hasHidden = candidate.hidden !== undefined;
  if (!hasBookmarks && !hasHidden) return null;

  const bookmarks = hasBookmarks ? sanitizeIdList(candidate.bookmarks) : [];
  const hidden = hasHidden ? sanitizeIdList(candidate.hidden) : [];
  if (hasBookmarks && bookmarks === null) return null;
  if (hasHidden && hidden === null) return null;

  return { bookmarks: bookmarks ?? [], hidden: hidden ?? [] };
}
