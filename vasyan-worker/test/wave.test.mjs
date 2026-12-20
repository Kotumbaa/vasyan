import test from 'node:test';
import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import { readFileSync } from 'node:fs';
import './routes.mjs';
const { handleLibraryRequest } = await import('../src/library.ts');
const { handleRecommendationsRequest } = await import('../src/recommendations.ts');

function fixture(t) {
  const db = new DatabaseSync(':memory:');
  db.exec(readFileSync(new URL('../schema.sql', import.meta.url), 'utf8'));
  t.after(() => db.close());
  for (const id of ['one', 'two']) {
    db.prepare(`INSERT INTO users (id,email,username,display_name,password_hash,password_salt,created_at,updated_at)
      VALUES (?,?,?,?,'','','','')`).run(id,id,id,id);
  }
  t.mock.method(globalThis, 'fetch', async () => { throw Error('offline'); });
  const env = { DB: { prepare: sql => ({ bind: (...args) => ({
    run: () => db.prepare(sql).run(...args),
    all: () => ({results: db.prepare(sql).all(...args)}),
  }) }) } };
  async function call(userId, path, body) {
    const url = new URL('/v1/me/' + path, 'https://worker.test');
    const request = new Request(url, body ? {method:'POST', body:JSON.stringify(body)} : {});
    const handler = path.startsWith('recommendations') ? handleRecommendationsRequest : handleLibraryRequest;
    return handler({env,userId,user:{id:userId},url,request,requestId:'test'});
  }
  const store = (user, trackId, fields={}) => call(user,'playback/events',{
    trackId, playbackSessionId:'player', listeningSessionId:'listen',
    trackSnapshot:{id:trackId,title:trackId,artists:[{name:'artist-'+trackId}]},
    trackDurationMs:100000, ...fields,
  });
  const wave = (id, opts={}) => call(id,'recommendations/wave',{vibe:'favorite', ...opts});
  return {call,store,wave,db};
}

test('retries, late start and progress cannot overwrite a completed listen across accounts', async t => {
  const {call,store} = fixture(t);
  const end = {completed:true,playedDurationMs:100000,completionRate:1,loopCount:1};
  for (const e of [{},{playedDurationMs:30000},end,end,{}, {skipped:true}]) {
    assert.equal((await store('one','a',e)).status,204);
  }
  await store('two','a',{skipped:true});
  const first = (await (await call('one','history')).json()).items;
  assert.equal(first.length,1);
  assert.equal(first[0].completed,true);
  assert.equal(first[0].loopCount,1);
  assert.equal(first[0].playedDurationMs,100000);
  const second = (await (await call('two','history')).json()).items;
  assert.equal(second.length,1);
  assert.equal(second[0].skipped,true);
});

test('one account shares history between devices, excludes skips and previous results, never falls back to hits', async t => {
  const {store,wave,db} = fixture(t);
  assert.equal((await wave('one')).status,503);
  await store('one','pending');
  assert.equal((await wave('one')).status,503);
  assert.equal(fetch.mock.callCount(),0);
  await store('one','a',{completed:true,completionRate:1,playbackSessionId:'phone'});
  await store('one','b',{skipped:true});
  await store('two','c',{completed:true,completionRate:1});
  db.exec("UPDATE playback_history SET listened_at='2025-01-01T00:00:00.000Z'");
  for (const [user,id] of [['one','a'],['two','c']]) {
    const batch = await (await wave(user)).json();
    assert.deepEqual(batch.items.map(x=>x.id), [id]);
    assert.equal((await wave(user,{excludeIds:[id]})).status,503);
    assert.equal((await wave(user,{vibe:'discover'})).status,503);
  }
});

test('recent phone plays remain seeds but do not immediately repeat on a fresh desktop', async t => {
  const {store, wave, db} = fixture(t);
  await store('one','recent',{playbackSessionId:'phone', playedDurationMs:80000, completionRate:0.8});
  await store('two','other',{completed:true,completionRate:1});
  const contents = ['recent','new'].map(videoId=>({
    playlistPanelVideoRenderer:{videoId,title:{simpleText:videoId}}
  }));
  fetch.mock.mockImplementation(async () => Response.json({
    contents:{twoColumnWatchNextResults:{playlist:{playlist:{contents}}}}
  }));
  const ids = async (user, vibe) => (await (await wave(user,{vibe,excludeIds:[]})).json())
    .items.map(t=>t.id).sort();
  for (const vibe of ['favorite','all']) {
    assert.deepEqual(await ids('one',vibe), ['new']);
    assert.deepEqual(await ids('two',vibe), ['new','recent']);
  }
  db.exec("UPDATE playback_history SET listened_at='2025-01-01T00:00:00.000Z'");
  assert.deepEqual(await ids('one','all'), ['new','recent']);
});

test('balance changes familiar picks and discovery excludes likes, skipped tracks and duplicates', async t => {
  const {db,store,wave} = fixture(t);
  const track = {id:'liked',title:'Song',artists:[{name:'Listener'}]};
  db.prepare('INSERT INTO liked_tracks (user_id,track_id,track_snapshot,liked_at) VALUES (?,?,?,?)')
    .run('one',track.id,JSON.stringify(track),'2026-01-01');
  await store('one','skip',{skipped:true});
  const contents = ['skip','fresh','fresh','blocked'].map(videoId=>({
    playlistPanelVideoRenderer:{videoId,title:{simpleText:videoId}}
  }));
  fetch.mock.mockImplementation(async () => Response.json({
    contents:{twoColumnWatchNextResults:{playlist:{playlist:{contents}}}}
  }));
  const batch = async (exploration,vibe='all') => {
    const r = await wave('one',{vibe,exploration,excludeIds:['blocked']});
    assert.equal(r.status,200);
    return (await r.json()).items.map(t=>t.id);
  };
  assert.deepEqual(await batch(0.2),['liked','fresh']);
  assert.deepEqual(await batch(0.8),['fresh']);
  assert.deepEqual(await batch(0.2,'discover'),['fresh']);
});
