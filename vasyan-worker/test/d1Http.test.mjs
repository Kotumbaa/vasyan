import test from "node:test";
import assert from "node:assert/strict";
import { createHttpD1Client } from "../railway/d1-http.mjs";

test("createHttpD1Client sends normalized params and handles first/all/run/raw", async () => {
  const calls = [];
  const client = createHttpD1Client({
    accountId: "acc123",
    databaseId: "db456",
    apiToken: "tok789",
    fetchImpl: async (url, init) => {
      calls.push({ url, init, body: JSON.parse(init.body) });
      return new Response(
        JSON.stringify({
          success: true,
          errors: [],
          result: [
            {
              success: true,
              meta: { changes: 0, last_row_id: 0, changed_db: false, duration: 0.4 },
              results: [{ id: "u1", active: 1 }],
            },
          ],
        }),
        { status: 200, headers: { "content-type": "application/json" } },
      );
    },
  });

  const row = await client.prepare("SELECT id, active FROM users WHERE id = ? AND active = ? AND bio = ?")
    .bind("u1", true, undefined)
    .first();
  assert.deepEqual(row, { id: "u1", active: 1 });
  assert.equal(calls[0].url, "https://api.cloudflare.com/client/v4/accounts/acc123/d1/database/db456/query");
  assert.equal(calls[0].init.headers.authorization, "Bearer tok789");
  assert.deepEqual(calls[0].body.params, ["u1", 1, null]);

  const col = await client.prepare("SELECT id FROM users").first("id");
  assert.equal(col, "u1");

  const allRes = await client.prepare("SELECT id, active FROM users").all();
  assert.equal(allRes.success, true);
  assert.equal(allRes.results.length, 1);

  const rawRows = await client.prepare("SELECT id, active FROM users").raw();
  assert.deepEqual(rawRows, [["u1", 1]]);
});

test("createHttpD1Client sends batch requests and propagates API errors without leaking token", async () => {
  const payloads = [];
  const okClient = createHttpD1Client({
    accountId: "acc123",
    databaseId: "db456",
    apiToken: "super-secret",
    fetchImpl: async (_url, init) => {
      payloads.push(JSON.parse(init.body));
      return new Response(
        JSON.stringify({
          success: true,
          result: [
            { success: true, meta: { changes: 1 }, results: [] },
            { success: true, meta: { changes: 0 }, results: [{ c: 1 }] },
          ],
        }),
        { status: 200 },
      );
    },
  });

  const res = await okClient.batch([
    okClient.prepare("INSERT INTO t (v) VALUES (?)").bind(false),
    okClient.prepare("SELECT count(*) AS c FROM t"),
  ]);
  assert.equal(res.length, 2);
  assert.deepEqual(payloads[0], {
    batch: [
      { sql: "INSERT INTO t (v) VALUES (?)", params: [0] },
      { sql: "SELECT count(*) AS c FROM t", params: [] },
    ],
  });

  const errClient = createHttpD1Client({
    accountId: "acc123",
    databaseId: "db456",
    apiToken: "super-secret",
    fetchImpl: async () =>
      new Response(
        JSON.stringify({
          success: false,
          errors: [{ code: 7403, message: "The given account is not valid" }],
        }),
        { status: 403 },
      ),
  });

  await assert.rejects(
    () => errClient.prepare("SELECT 1").all(),
    (err) => {
      assert.match(err.message, /HTTP 403/);
      assert.match(err.message, /7403/);
      assert.ok(!err.message.includes("super-secret"));
      return true;
    },
  );
});
