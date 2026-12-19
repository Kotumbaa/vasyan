import test from 'node:test';
import assert from 'node:assert/strict';
import { request } from './routes.mjs';
const { handleLyricsRequest } = await import('../src/lyrics.ts');
const song = { trackName: 'Alive', artistName: 'Oliver', duration: 180, syncedLyrics: '[00:01.00]Test' };
const search = (title = 'Alive') => request(handleLyricsRequest, '/v1/me/lyrics/search',
  { title, artist: 'Oliver', durationMs: 180000 });

function mock(t, first, others) {
  t.mock.method(globalThis, 'fetch', async url => {
    if (url.includes('/get?')) {
      assert.equal(new URL(url).searchParams.get('duration'), '180');
      return Response.json(first);
    }
    if (!others) throw Error('offline');
    return Response.json(others);
  });
}
test('reject incorrect exact result and unrelated artists or versions', async t => {
  mock(t, { ...song, trackName: 'Alive (Live)' }, [
    { ...song, artistName: 'Olivera' }, { ...song, trackName: 'Alive (slowed)' }, song
  ]);
  assert.equal((await search()).data.candidate.matchedTrack.title, 'Alive');
  assert.equal((await search('Alive (remix)')).status, 404);
});
test('prefer close duration to inaccurate exact endpoint', async t => {
  mock(t, { ...song, duration: 187 }, [song]);
  assert.equal((await search()).data.candidate.matchedTrack.durationMs, 180000);
});
test('prefer synced search result to plain exact result', async t => {
  mock(t, { ...song, syncedLyrics: null, plainLyrics: 'Test' }, [song]);
  assert.equal((await search()).data.candidate.lyrics.format, 'lrc');
});
test('different cut keeps plain fallback when search fails', async t => {
  mock(t, { ...song, duration: 195, plainLyrics: 'Test' });
  assert.equal((await search()).data.candidate.lyrics.format, 'plain');
});

test('a different instrumental cut cannot suppress the matching vocal take', async t => {
  mock(t, { ...song, duration: 198, instrumental: true, syncedLyrics: null }, [song]);
  assert.equal((await search()).data.candidate.lyrics.format, 'lrc');
});

test('whole words in artist and title are not enough to identify a recording', async t => {
  mock(t, { ...song, artistName: 'Oliver Tree' }, [
    { ...song, trackName: 'Alive Again' }, { ...song, trackName: 'Alive (Acoustic)' },
    { ...song, trackName: 'Alive (Remix)' }, { ...song, trackName: 'Alive (Live)' },
  ]);
  assert.equal((await search()).status, 404);
  for (const tag of ['Acoustic', 'Remix', 'Live']) {
    const title = 'Alive (' + tag + ')';
    assert.equal((await search(title)).data.candidate.matchedTrack.title, title);
  }
});

test('a difference of 8 s is penalized, over 8 s cannot provide timestamps', async t => {
  mock(t, { ...song, duration: 188 }, []);
  const candidate = (await search()).data.candidate;
  assert.ok(candidate.quality.reasons.includes('duration_mismatch'));
  assert.equal(candidate.lyrics.format, 'lrc');
});

test('timestamps from a cut 8001 ms longer are rejected', async t => {
  mock(t, { ...song, duration: 188.001 }, []);
  assert.equal((await search()).status, 404);
});
