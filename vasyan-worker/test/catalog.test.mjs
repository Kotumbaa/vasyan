import test from 'node:test';
import assert from 'node:assert/strict';
import { request } from './routes.mjs';
import { dedupeResults, rankMergedResults, detectTrackVariantTags } from '../src/recordings.ts';
const { handleCatalogRequest } = await import('../src/catalog.ts');
const search = (q, source = '') => request(handleCatalogRequest, '/v1/catalog/search', { q, source });
const song = (id, durationMs, title = 'three days') =>
  ({ id, type: 'track', title, durationMs, artists: [{ name: 'yarche' }] });

test('unknown duration cannot suppress two distinct versions', () => {
  const items = [song('a', 0), song('b', 180000), song('c', 185000), song('d', 210000)];
  for (const list of [items, [...items.slice(1), items[0]]]) {
    assert.deepEqual(dedupeResults(list).map(i => i.id), ['b', 'd']);
  }
});
test('whole words and explicit remix request', () => {
  assert.equal(detectTrackVariantTags('Alive Discover', 'Oliver'), '');
  const results = [song('sc:1', 123000), song('b', 123000, 'three days (remix)')];
  assert.equal(rankMergedResults(results, 'three days yarche')[0].id, 'sc:1');
  assert.equal(rankMergedResults(results, 'three days yarche remix')[0].id, 'b');
});
test('Spotify track keeps its ID even with a source filter and no scheme', async t => {
  const id = 'a'.repeat(22);
  const entity = { uri: 'spotify:track:' + id, title: 'three days', subtitle: 'yarche', duration: 123000 };
  t.mock.method(globalThis, 'fetch', async () => new Response(
    '<script id="__NEXT_DATA__">' + JSON.stringify({ props: { pageProps: { state: { data: { entity } } } } }) + '</script>'));
  const q = 'open.spotify.com/intl-ru/track/' + id;
  assert.equal((await search(q, 'spotify')).data.items[0].id, 'sp:' + id);
  entity.uri = 'spotify:track:' + 'b'.repeat(22);
  assert.equal((await search(q)).status, 404);
});
test('YouTube never substitutes an unrelated selected entry', async t => {
  const items = [{ playlistPanelVideoRenderer: { videoId: 'bbbbbbbbbbb', selected: true, title: { simpleText: 'other' } } }];
  t.mock.method(globalThis, 'fetch', async () => Response.json({
    contents: { twoColumnWatchNextResults: { playlist: { playlist: { contents: items } } } }
  }));
  assert.equal((await search('https://youtu.be/aaaaaaaaaaa')).status, 404);
  assert.equal((await search('https://youtube.com/shorts/aaaaaaaaaaaa')).status, 404);
  items.push({ playlistPanelVideoRenderer: { videoId: 'aaaaaaaaaaa', title: { simpleText: 'actual' } } });
  assert.equal((await search('https://youtu.be/aaaaaaaaaaa')).data.items[0].id, 'aaaaaaaaaaa');
});
test('three days SoundCloud URL resolves exactly or reports unavailable', async t => {
  const q = 'https://soundcloud.com/arches-632262993/three-days-prod-b4nditskiy-mp3';
  const record = { id: 2133245550, kind: 'track', title: 'three days', user: { username: 'yarche' },
    media: { transcodings: [{ url: 'https://audio.test/song', format: { protocol: 'progressive' } }] } };
  t.mock.method(globalThis, 'fetch', async url => {
    if (url === 'https://soundcloud.com/') return new Response('<script src="//a-v2.sndcdn.com/assets/test.js"></script>');
    if (url.endsWith('test.js')) return new Response('client_id:"' + 'x'.repeat(24) + '"');
    assert.equal(new URL(url).searchParams.get('url'), q);
    return Response.json(record);
  });
  assert.equal((await search(q, 'soundcloud')).data.items[0].id, 'sc:2133245550');
  record.streamable = false;
  assert.equal((await search(q)).status, 404);
});
