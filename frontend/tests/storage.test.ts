import assert from 'node:assert/strict';
import test from 'node:test';
import type { AccountPrefs } from '../src/utils/storage.ts';
import {
  buildHiddenUndoPrefs,
  exportAccountPrefsJson,
  MAX_IMPORT_JSON_BYTES,
  parseImportedAccountPrefs,
} from '../src/utils/storage.ts';

test('exportAccountPrefsJson round-trips through parseImportedAccountPrefs', () => {
  const prefs: AccountPrefs = { bookmarks: [1, 2, 3], hidden: [4, 5] };
  const json = exportAccountPrefsJson('76561198000000000', prefs);
  const exported = JSON.parse(json) as Record<string, unknown>;

  assert.equal(exported.version, 1);
  assert.equal(exported.steam_id, '76561198000000000');
  assert.equal(typeof exported.exported_at, 'string');
  assert.equal(json.includes('\n  "version": 1'), true);

  const parsed = parseImportedAccountPrefs(json);
  assert.deepEqual(parsed, prefs);
});

test('parseImportedAccountPrefs deduplicates preserving order and drops invalid entries', () => {
  const json = JSON.stringify({
    version: 1,
    steam_id: '76561198000000001',
    bookmarks: [3, 1, 3, 2, -4, 2.5, '7', 7, null],
    hidden: [9, 9, 0],
  });
  const parsed = parseImportedAccountPrefs(json);
  assert.deepEqual(parsed, { bookmarks: [3, 1, 2, 7], hidden: [9, 0] });
});

test('parseImportedAccountPrefs returns null for malformed JSON or non-object roots', () => {
  assert.equal(parseImportedAccountPrefs('{not json'), null);
  assert.equal(parseImportedAccountPrefs('[1,2]'), null);
  assert.equal(parseImportedAccountPrefs('42'), null);
  assert.equal(parseImportedAccountPrefs('"abc"'), null);
  assert.equal(parseImportedAccountPrefs('null'), null);
});

test('parseImportedAccountPrefs requires bookmarks or hidden to be arrays', () => {
  assert.equal(parseImportedAccountPrefs('{}'), null);
  assert.equal(parseImportedAccountPrefs('{"bookmarks": 1}'), null);
  assert.equal(parseImportedAccountPrefs('{"hidden": null}'), null);
  assert.deepEqual(parseImportedAccountPrefs('{"bookmarks": [1]}'), {
    bookmarks: [1],
    hidden: [],
  });
  assert.deepEqual(parseImportedAccountPrefs('{"hidden": [2]}'), {
    bookmarks: [],
    hidden: [2],
  });
});
test('parseImportedAccountPrefs rejects oversized payloads beyond MAX_IMPORT_JSON_BYTES', () => {
  const huge = JSON.stringify({ bookmarks: [1, 2, 3], hidden: [], pad: 'x'.repeat(MAX_IMPORT_JSON_BYTES) });
  assert.equal(parseImportedAccountPrefs(huge), null);
});

test('buildHiddenUndoPrefs preserves bookmarks added after the hide', () => {
  // User hides app 620 when bookmarks were [1]; later bookmarks app 2 before clicking Undo.
  const latestBookmarks = new Set([1, 2]);
  const currentHidden = new Set([620, 730]);

  const restored = buildHiddenUndoPrefs(latestBookmarks, currentHidden, 620);

  assert.deepEqual(restored.bookmarks, [1, 2]);
  assert.deepEqual(restored.hidden, [730]);
});
