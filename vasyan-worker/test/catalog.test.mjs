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
test('playback search keeps alternate audio IDs and drops music videos', async t => {
  const row = (videoId, musicVideoType) => ({
    musicResponsiveListItemRenderer: {
      title: { simpleText: 'Night , Blooming Jasmine .' },
      navigationEndpoint: {
        watchEndpoint: {
          videoId,
          watchEndpointMusicSupportedConfigs: { watchEndpointMusicConfig: { musicVideoType } },
        },
      },
    },
  });
  const rows = [
    row('B41VJ_6uRKE', 'MUSIC_VIDEO_TYPE_OMV'),
    row('aaaaaaaaaaa', 'MUSIC_VIDEO_TYPE_ATV'),
    row('bbbbbbbbbbb', 'MUSIC_VIDEO_TYPE_ATV'),
  ];
  const sections = [{ musicShelfRenderer: { contents: rows } }];
  const tab = { tabRenderer: { content: { sectionListRenderer: { contents: sections } } } };
  const fetch = t.mock.method(globalThis, 'fetch', async (url, opts) => {
    assert.equal(new URL(url).hostname, 'music.youtube.com');
    assert.match(JSON.parse(opts.body).params, /^EgWKAQIIAW/);
    return Response.json({ contents: { tabbedSearchResultsRenderer: { tabs: [tab] } } });
  });
  const result = await request(handleCatalogRequest, '/v1/catalog/search', {
    q: 'fakemink Night , Blooming Jasmine .', type: 'track', source: 'youtube',
  });
  assert.equal(result.status, 200);
  assert.deepEqual(result.data.items.map((item) => item.id), ['aaaaaaaaaaa', 'bbbbbbbbbbb']);
  assert.equal(fetch.mock.callCount(), 1);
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

test('SoundCloud artist search and details stay on the uploader ID without YouTube', async t => {
  const user = { id: 42, username: 'SC only', description: 'Bio', avatar_url: 'https://i.test/a-large.jpg', followers_count: 7 };
  const upload = { id: 12, title: 'Song', user, duration: 123000,
    media: { transcodings: [{ url: 'https://audio.test/12', format: { protocol: 'progressive' } }] } };
  const unexpected = [];
  t.mock.method(globalThis, 'fetch', async input => {
    const url = new URL(input);
    if (url.href === 'https://soundcloud.com/') return new Response('<script src="//a-v2.sndcdn.com/assets/test.js"></script>');
    if (url.pathname === '/assets/test.js') return new Response(`client_id:"${'x'.repeat(24)}"`);
    if (url.pathname === '/search/users') return Response.json({ collection: [user] });
    if (url.pathname === '/users/42') return Response.json(user);
    if (url.pathname === '/users/42/tracks') return Response.json({ collection: [
      upload, upload, { ...upload, id: 13, user: { ...user, id: 43 } }, { ...upload, id: 14, policy: 'BLOCK' },
    ] });
    unexpected.push(url.pathname);
    return new Response(null, { status: 400 });
  });
  const result = await request(handleCatalogRequest, '/v1/catalog/search', { q: 'SC only', type: 'artist', source: 'soundcloud' });
  assert.equal(result.data.items[0].id, 'sc:user:42');
  const { status, data } = await request(handleCatalogRequest, '/v1/catalog/artists/sc%3Auser%3A42');
  assert.equal(status, 200);
  assert.equal(data.name, user.username);
  assert.equal(data.cover.url, 'https://i.test/a-t500x500.jpg');
  assert.equal(data.followers, 7);
  assert.deepEqual(data.tracks.map(track => track.id), ['sc:12']);
  assert.equal(data.tracks[0].artists[0].id, 'sc:user:42');
  assert.equal((await request(handleCatalogRequest, '/v1/catalog/artists/sc:user:bad')).status, 400);
  assert.deepEqual(unexpected, []);
});
