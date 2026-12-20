import test from 'node:test';
import assert from 'node:assert/strict';
import { request } from './routes.mjs';
const { handleStreamProxyRequest } = await import('../src/streamProxy.ts');

const audio = (id, title, duration, username = '2hollis') => ({
  id, title, duration, user: { username },
  media: { transcodings: [{ url: `https://audio.test/${id}`, format: { protocol: 'progressive' } }] },
});

function mockSoundCloud(t, tracks) {
  const calls = [];
  t.mock.method(globalThis, 'fetch', async (input) => {
    const url = new URL(input);
    if (url.href === 'https://soundcloud.com/') {
      return new Response('<script src="//a-v2.sndcdn.com/assets/test.js"></script>');
    }
    if (url.pathname === '/assets/test.js') return new Response(`client_id:"${'x'.repeat(24)}"`);
    if (url.pathname === '/search/tracks') {
      assert.equal(url.searchParams.get('limit'), '25');
      return Response.json({ collection: tracks });
    }
    if (url.pathname.startsWith('/tracks/')) {
      calls.push(url.pathname);
      return Response.json(tracks.find((track) => track.id === Number(url.pathname.split('/').pop())));
    }
    if (url.host === 'stream.test') return new Response(`audio for ${url.pathname}`);
    assert.equal(url.host, 'audio.test');
    calls.push(url.pathname);
    return Response.json({ url: `https://stream.test${url.pathname}` });
  });
  return calls;
}

const resolve = (params) => request(
  (ctx) => handleStreamProxyRequest({
    ...ctx, env: { DB: { prepare: () => ({ bind: () => ({ first: async () => null }) }) } },
  }),
  '/v1/stream/resolve', params,
);

test('fallback refuses different 2hollis tracks, remixes and similar titles', async (t) => {
  const calls = mockSoundCloud(t, [
    audio(31, 'bounce', 89_000),
    audio(32, 'heart attack', 165_000),
    audio(33, 'flash (remix)', 165_000),
    audio(34, 'flashback', 165_000),
    audio(35, 'flash', 165_000, '2hollis fan'),
    audio(36, 'flash', 171_000),
  ]);
  for (const [title, durationMs] of [['beginning', 89_000], ['flash', 165_000]]) {
    assert.equal((await resolve({ title, artist: '2hollis', durationMs })).status, 502);
  }
  assert.deepEqual(calls, []);
  const explicitRemix = await resolve({ title: 'flash (remix)', artist: '2hollis', durationMs: 165_000 });
  assert.equal(explicitRemix.data.recordingId, 'sc:33');
});

test('eligible label release outranks unofficial results and reply pins the upload ID', async (t) => {
  const calls = mockSoundCloud(t, [
    audio(41, 'Alive Discover', 165_000, 'Oliver'),
    {
      ...audio(42, 'Oliver — Alive Discover [Official Audio]', 166_000, 'Label'),
      publisher_metadata: { artist: 'Oliver' },
    },
  ]);
  const result = await resolve({
    title: 'Alive Discover', artist: 'Oliver, Guest', primaryArtist: 'Oliver',
    videoId: 'sp:reference', durationMs: 165_000,
  });
  assert.equal(result.status, 200);
  assert.equal(result.data.recordingId, 'sc:42');
  assert.equal(result.data.durationMs, 166_000);
  assert.equal(new URL(result.data.url).search, '?videoId=sc%3A42');
  assert.deepEqual(calls, ['/42']);
  const differentReference = await resolve({
    title: 'Alive Discover', artist: 'Oliver, Guest', primaryArtist: 'Oliver',
    videoId: 'sp:reference', durationMs: 178_000,
  });
  assert.equal(differentReference.status, 502);
  const { handleStreamProxyRequest: coldWorker } =
    await import(new URL('../src/streamProxy.ts?isolated', import.meta.url));
  const url = new URL(result.data.url);
  const playback = await coldWorker({ url, request: new Request(url), requestId: 'play' });
  assert.equal(playback.status, 200);
  assert.equal(await playback.text(), 'audio for /42');
  assert.deepEqual(calls, ['/42', '/tracks/42', '/42']);
});

test('exact SoundCloud ID plays the selected variant and refuses blocked uploads', async (t) => {
  const calls = mockSoundCloud(t, [
    { ...audio(51, 'flash', 165_000), policy: 'SNIP' },
    audio(52, 'flash (remix)', 166_000),
  ]);
  assert.equal((await resolve({ videoId: 'sc:51', title: 'flash', artist: '2hollis', durationMs: 165_000 })).status, 502);
  assert.equal((await resolve({ videoId: 'sc:52' })).data.recordingId, 'sc:52');
  assert.deepEqual(calls, ['/tracks/51', '/tracks/52', '/52']);
});

test('one-character title tokens distinguish recordings', async (t) => {
  const calls = mockSoundCloud(t, [
    audio(61, 'Track 1', 140_000, "'68"),
    audio(62, 'Track 7', 140_000, "'68"),
    audio(63, 'Track 7 M', 140_000, "'68"),
    audio(64, "'68 - Track 7 N", 140_000, "'68"),
  ]);
  const result = await resolve({ title: 'Track 7 n', artist: "'68", durationMs: 140_000 });
  assert.equal(result.data.recordingId, 'sc:64');
  assert.deepEqual(calls, ['/64']);
});

test('a matching protected upload stays unavailable alongside a playable different song', async (t) => {
  const flash = audio(71, 'flash', 164_153);
  flash.media.transcodings[0].format.protocol = 'ctr-encrypted-hls';
  const calls = mockSoundCloud(t, [flash, audio(72, 'heart attack', 165_000)]);
  const result = await resolve({ title: 'flash', artist: '2hollis', durationMs: 165_001 });
  assert.equal(result.status, 502);
  assert.match(result.data.message, /sc:matching-recording-unavailable/);
  assert.deepEqual(calls, []);
});
