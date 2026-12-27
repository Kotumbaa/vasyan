import test from 'node:test';
import assert from 'node:assert/strict';
import { DatabaseSync } from 'node:sqlite';
import './routes.mjs';
const { handleCatalogRequest } = await import('../src/catalog.ts');

test('daily chart ranks by plays, then recency, without historical padding', async () => {
  const db = new DatabaseSync(':memory:');
  db.exec('CREATE TABLE playback_history(track_id TEXT, track_snapshot TEXT, user_id TEXT, listened_at TEXT)');
  const add = db.prepare('INSERT INTO playback_history VALUES (?, ?, ?, ?)');
  function play(id, user, hours) {
    add.run(id, JSON.stringify({id, title: id, artists: [{name:'Artist'}]}), user,
      new Date(Date.now() - hours * 3600000).toISOString());
  }
  play('old', 'a', 25);
  play('popular', 'a', 23);
  play('popular', 'a', 22);
  play('popular', 'a', 21);
  play('recent', 'a', 2);
  play('recent', 'a', 1);
  play('earlier', 'a', 5);
  play('earlier', 'b', 4);
  const DB = {prepare: sql => ({bind: (...params) => ({
    all: async () => ({results: db.prepare(sql).all(...params)})
  })})};
  for (const window of ['24h','1d','7d']) {
    const url = new URL('https://worker.test/v1/explore/popular?limit=4&window=' + window);
    const response = await handleCatalogRequest({url, request:new Request(url), env:{DB}, requestId:'test'});
    const {items} = await response.json();
    assert.deepEqual(items.map(i => i.track.id), window === '7d'
      ? ['popular','earlier','recent','old'] : ['popular','recent','earlier']);
  }
  db.close();
});
