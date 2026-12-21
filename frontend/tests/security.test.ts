import assert from 'node:assert/strict';
import test from 'node:test';
import type { BacklogGame } from '../src/types.ts';
import { buildGamesCsv, buildGamesMarkdown } from '../src/utils/games.ts';
import {
  resolveAuthErrorMessage,
  sanitizeHttpUrl,
  sanitizeMetacriticUrl,
  sanitizeSteamImageUrl,
  sanitizeSteamLaunchUrl,
  sanitizeSteamProfileUrl,
  sanitizeSteamStoreUrl,
} from '../src/utils/url.ts';

function makeGame(overrides: Partial<BacklogGame>): BacklogGame {
  return {
    app_id: 620,
    name: 'Portal 2',
    playtime_forever: 0,
    last_played_at: null,
    is_dormant_over_year: false,
    bucket: 'unplayed',
    header_image_url: 'https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/620/header.jpg',
    store_url: 'https://store.steampowered.com/app/620',
    launch_url: 'steam://run/620',
    metacritic_score: 95,
    metacritic_url: 'https://www.metacritic.com/game/pc/portal-2',
    genres: ['액션'],
    release_date: '2011년 4월 18일',
    short_description: '테스트',
    is_free: false,
    price_formatted: '₩ 11,000',
    price_initial_formatted: null,
    price_final_cents: 1_100_000,
    discount_percent: 0,
    platforms: { windows: true, mac: false, linux: true },
    steam_review_percent: 98,
    steam_review_count: 394119,
    steam_review_label: '압도적으로 긍정적',
    metacritic_status: 'loaded',
    cached: true,
    ...overrides,
  };
}

test('URL sanitizers reject javascript:, data:, vbscript:, credentials, and spoofed hosts', () => {
  const dangerous = [
    'javascript:alert(1)',
    'JAVASCRIPT:alert(1)',
    'data:text/html,<script>alert(1)</script>',
    'vbscript:msgbox(1)',
    'file:///etc/passwd',
    'https://user:pass@www.metacritic.com/game/pc/portal-2',
    'https://metacritic.com.evil.com/game/pc/portal-2',
    'https://evil-metacritic.com/game/pc/portal-2',
    'https://.metacritic.com/game/pc/portal-2',
    'https://www.metacritic.com:8443/game/pc/portal-2',
    'https://evil.akamaihd.net/pixel.png',
    'https://akamaihd.net/pixel.png',
    'https://evil.com/store',
  ];

  for (const bad of dangerous) {
    assert.equal(sanitizeMetacriticUrl(bad), null, `metacritic should reject ${bad}`);
    assert.equal(sanitizeSteamStoreUrl(bad), null, `store should reject ${bad}`);
    assert.equal(sanitizeSteamProfileUrl(bad), null, `profile should reject ${bad}`);
    assert.equal(sanitizeSteamImageUrl(bad), null, `image should reject ${bad}`);
  }

  assert.equal(sanitizeHttpUrl('javascript:alert(1)'), null);
  assert.equal(sanitizeHttpUrl('http://example.com'), null);
  assert.equal(sanitizeHttpUrl('https://example.com/a'), 'https://example.com/a');

  assert.equal(
    sanitizeMetacriticUrl('https://www.metacritic.com/game/pc/portal-2'),
    'https://www.metacritic.com/game/pc/portal-2',
  );
  assert.equal(
    sanitizeSteamStoreUrl('https://store.steampowered.com/app/620'),
    'https://store.steampowered.com/app/620',
  );
  assert.equal(
    sanitizeSteamProfileUrl('https://steamcommunity.com/profiles/76561198012345678'),
    'https://steamcommunity.com/profiles/76561198012345678',
  );
  assert.equal(
    sanitizeSteamImageUrl('https://avatars.fastly.steamstatic.com/abc_full.jpg'),
    'https://avatars.fastly.steamstatic.com/abc_full.jpg',
  );
  assert.equal(
    sanitizeSteamImageUrl('https://steamcdn-a.akamaihd.net/steamcommunity/public/images/avatars/ab/test.jpg'),
    'https://steamcdn-a.akamaihd.net/steamcommunity/public/images/avatars/ab/test.jpg',
  );
  assert.equal(
    sanitizeSteamImageUrl('https://steamuserimages-a.akamaihd.net/ugc/123/img.jpg'),
    'https://steamuserimages-a.akamaihd.net/ugc/123/img.jpg',
  );
  assert.equal(
    sanitizeSteamImageUrl('https://steamcdn-a.akamaihd.net:8443/img.jpg'),
    null,
  );
});

test('sanitizeSteamLaunchUrl only permits steam://run/<positive-int>', () => {
  assert.equal(sanitizeSteamLaunchUrl('steam://run/620'), 'steam://run/620');
  assert.equal(sanitizeSteamLaunchUrl('steam://run/0'), null);
  assert.equal(sanitizeSteamLaunchUrl('steam://run/620//--evil-flag'), null);
  assert.equal(sanitizeSteamLaunchUrl('steam://openurl/https://evil.example'), null);
  assert.equal(sanitizeSteamLaunchUrl('javascript:alert(1)'), null);
});

test('resolveAuthErrorMessage maps allowlisted codes and blocks phishing text injection', () => {
  assert.equal(resolveAuthErrorMessage(null), null);
  assert.equal(resolveAuthErrorMessage('cancelled'), 'Steam 로그인이 취소되었습니다.');
  assert.equal(
    resolveAuthErrorMessage('Your account is locked! Visit https://evil.example'),
    'Steam 로그인 중 오류가 발생했습니다. 다시 시도해 주세요.',
  );
  // Prototype keys must not leak non-string Object.prototype members into UI state.
  for (const protoKey of ['constructor', '__proto__', 'toString', 'hasOwnProperty', 'valueOf']) {
    assert.equal(
      resolveAuthErrorMessage(protoKey),
      'Steam 로그인 중 오류가 발생했습니다. 다시 시도해 주세요.',
      `prototype key ${protoKey} must use fallback message`,
    );
  }
});

test('buildGamesCsv neutralizes formula injection and sanitizes store URL', () => {
  const malicious = makeGame({
    name: '=HYPERLINK("https://evil.example","Click")',
    genres: ['+SUM(1,2)'],
    release_date: '@cmd',
    steam_review_label: '\n=CMD()',
    store_url: 'javascript:alert(1)',
  });

  const csv = buildGamesCsv([malicious], 1_750_000_000);
  assert.equal(csv.includes('"\'=HYPERLINK(""https://evil.example"",""Click"")"'), true);
  assert.equal(csv.includes("'+SUM(1,2)"), true);
  assert.equal(csv.includes("'@cmd"), true);
  assert.equal(csv.includes('"\'\n=CMD()"'), true);
  assert.equal(csv.includes('javascript:'), false);
});

test('buildGamesMarkdown escapes markdown breakout, HTML/autolinks, and strips unsafe store URLs', () => {
  const malicious = makeGame({
    name: 'Evil](javascript:alert(1))[x <img src=x>',
    store_url: 'javascript:alert(1)',
  });

  const md = buildGamesMarkdown([malicious], 'User\n# Injected <https://evil.example>');
  assert.equal(md.includes('javascript:alert(1)'), false);
  assert.equal(md.includes('User # Injected \\<https://evil.example\\>'), true);
  assert.equal(md.includes('**Evil\\]\\(javascript:alert\\(1\\)\\)\\[x \\<img src=x\\>**'), true);
  assert.equal(/(?<!\\)<img/.test(md), false);
  assert.equal(md.includes('](javascript:'), false);
});
