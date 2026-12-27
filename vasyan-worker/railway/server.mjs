import { DatabaseSync } from "node:sqlite";
import { existsSync, mkdirSync, readFileSync, readdirSync } from "node:fs";
import http from "node:http";
import { dirname, resolve } from "node:path";
import { Readable } from "node:stream";
import { fileURLToPath } from "node:url";
import worker from "../dist/worker.mjs";
import { createHttpD1Client } from "./d1-http.mjs";

const __dirname = dirname(fileURLToPath(import.meta.url));
const rootDir = resolve(__dirname, "..");

const PORT = Number.parseInt(process.env.PORT || "8787", 10);
const HOST = process.env.HOST || "0.0.0.0";
function localDatabasePath() {
  if (process.env.DB_PATH) return process.env.DB_PATH;
  const dir = process.env.DB_DIR || resolve(rootDir, "data");
  const current = resolve(dir, "vasyan-db.sqlite");
  if (!existsSync(dir) || existsSync(current)) return current;
  // Reuse a previous installation on an existing data volume.
  const previous = readdirSync(dir).filter(name => name.endsWith("-db.sqlite"));
  if (previous.length > 1) throw new Error("Multiple databases found. Set DB_PATH explicitly.");
  return previous.length ? resolve(dir, previous[0]) : current;
}
const SCHEMA_PATH = process.env.SCHEMA_PATH || resolve(rootDir, "schema.sql");

const CF_ACCOUNT_ID = process.env.CF_ACCOUNT_ID?.trim() || "";
const CF_D1_DATABASE_ID = process.env.CF_D1_DATABASE_ID?.trim() || "";
const CF_API_TOKEN = process.env.CF_API_TOKEN?.trim() || "";

const cfVarsPresent = [
  CF_ACCOUNT_ID && "CF_ACCOUNT_ID",
  CF_D1_DATABASE_ID && "CF_D1_DATABASE_ID",
  CF_API_TOKEN && "CF_API_TOKEN",
].filter(Boolean);

if (cfVarsPresent.length > 0 && cfVarsPresent.length < 3) {
  const missing = ["CF_ACCOUNT_ID", "CF_D1_DATABASE_ID", "CF_API_TOKEN"].filter(
    (name) => !cfVarsPresent.includes(name),
  );
  throw new Error(
    `Incomplete Cloudflare D1 HTTP configuration. Missing: ${missing.join(", ")}`,
  );
}

const useRemoteD1 = cfVarsPresent.length === 3;
let sqlite = null;
let d1;
let dbLabel;

function normalizeParam(value) {
  if (value === undefined) return null;
  if (typeof value === "boolean") return value ? 1 : 0;
  return value;
}

if (useRemoteD1) {
  d1 = createHttpD1Client({
    accountId: CF_ACCOUNT_ID,
    databaseId: CF_D1_DATABASE_ID,
    apiToken: CF_API_TOKEN,
  });
  dbLabel = `cloudflare-d1-http (${CF_D1_DATABASE_ID})`;
} else {
  const DB_PATH = localDatabasePath();
  if (DB_PATH !== ":memory:") {
    mkdirSync(dirname(DB_PATH), { recursive: true });
  }

  sqlite = new DatabaseSync(DB_PATH);
  sqlite.exec("PRAGMA journal_mode = WAL;");
  sqlite.exec("PRAGMA busy_timeout = 5000;");
  sqlite.exec("PRAGMA foreign_keys = ON;");
  sqlite.exec(readFileSync(SCHEMA_PATH, "utf8"));

  function createPreparedStatement(sql, boundValues = []) {
    const executeRun = () => {
      const info = sqlite.prepare(sql).run(...boundValues);
      return {
        success: true,
        meta: {
          changes: Number(info.changes ?? 0),
          last_row_id: Number(info.lastInsertRowid ?? 0),
          changed_db: Number(info.changes ?? 0) > 0,
          duration: 0,
        },
        results: [],
      };
    };

    const executeAll = () => {
      const rows = sqlite.prepare(sql).all(...boundValues);
      return {
        success: true,
        meta: {
          changes: 0,
          last_row_id: 0,
          changed_db: false,
          duration: 0,
        },
        results: rows,
      };
    };

    return {
      __sql: sql,
      __params: boundValues,
      bind(...values) {
        return createPreparedStatement(sql, values.map(normalizeParam));
      },
      async first(colName) {
        const row = sqlite.prepare(sql).get(...boundValues);
        if (!row) return null;
        if (colName !== undefined) return row[colName] ?? null;
        return row;
      },
      async all() {
        return executeAll();
      },
      async run() {
        return executeRun();
      },
      async raw() {
        const rows = sqlite.prepare(sql).all(...boundValues);
        return rows.map((row) => Object.values(row));
      },
    };
  }

  d1 = {
    prepare(sql) {
      return createPreparedStatement(sql);
    },
    async batch(statements) {
      if (!Array.isArray(statements) || statements.length === 0) return [];
      const results = [];
      sqlite.exec("BEGIN IMMEDIATE;");
      try {
        for (const stmt of statements) {
          const isQuery = /^\s*(SELECT|PRAGMA|WITH|EXPLAIN)\b/i.test(stmt.__sql);
          if (isQuery) {
            results.push(await stmt.all());
          } else {
            results.push(await stmt.run());
          }
        }
        sqlite.exec("COMMIT;");
        return results;
      } catch (err) {
        try {
          sqlite.exec("ROLLBACK;");
        } catch {
          // Ignore rollback failure if transaction already aborted
        }
        throw err;
      }
    },
    async exec(sql) {
      const start = performance.now();
      sqlite.exec(sql);
      return {
        count: 0,
        duration: performance.now() - start,
      };
    },
  };
  dbLabel = DB_PATH;
}

const env = {
  DB: d1,
  AI: undefined,
  LASTFM_API_KEY: process.env.LASTFM_API_KEY,
  JWT_SECRET: process.env.JWT_SECRET,
  EDGE_KEY: process.env.EDGE_KEY,
  ENVIRONMENT: process.env.ENVIRONMENT || "development",
};

const ctx = {
  waitUntil(promise) {
    Promise.resolve(promise).catch((err) => {
      console.error("[vasyan-railway] waitUntil error:", err);
    });
  },
  passThroughOnException() {},
};

function buildRequestUrl(req) {
  const forwardedProto = req.headers["x-forwarded-proto"];
  const proto = Array.isArray(forwardedProto)
    ? forwardedProto[0]
    : (forwardedProto || "http").split(",")[0].trim();

  const forwardedHost = req.headers["x-forwarded-host"];
  const host = Array.isArray(forwardedHost)
    ? forwardedHost[0]
    : (forwardedHost || req.headers.host || `127.0.0.1:${PORT}`).split(",")[0].trim();

  return `${proto}://${host}${req.url || "/"}`;
}

function buildHeaders(nodeHeaders) {
  const headers = new Headers();
  for (const [key, value] of Object.entries(nodeHeaders)) {
    if (value === undefined) continue;
    if (Array.isArray(value)) {
      for (const item of value) headers.append(key, item);
    } else {
      headers.set(key, value);
    }
  }
  return headers;
}

const server = http.createServer(async (req, res) => {
  const abortController = new AbortController();
  res.on("close", () => {
    if (!res.writableEnded) abortController.abort();
  });

  try {
    const method = (req.method || "GET").toUpperCase();
    const hasBody = method !== "GET" && method !== "HEAD";
    const requestInit = {
      method,
      headers: buildHeaders(req.headers),
      signal: abortController.signal,
    };

    if (hasBody) {
      requestInit.body = Readable.toWeb(req);
      requestInit.duplex = "half";
    }

    const webRequest = new Request(buildRequestUrl(req), requestInit);
    const webResponse = await worker.fetch(webRequest, env, ctx);

    res.statusCode = webResponse.status;
    res.statusMessage = webResponse.statusText;

    const setCookies =
      typeof webResponse.headers.getSetCookie === "function"
        ? webResponse.headers.getSetCookie()
        : [];
    for (const [key, value] of webResponse.headers.entries()) {
      if (key.toLowerCase() === "set-cookie") continue;
      res.setHeader(key, value);
    }
    if (setCookies.length > 0) {
      res.setHeader("set-cookie", setCookies);
    }

    if (!webResponse.body || method === "HEAD") {
      res.end();
      return;
    }

    const bodyStream = Readable.fromWeb(webResponse.body);
    bodyStream.on("error", (err) => {
      if (!abortController.signal.aborted) {
        console.error("[vasyan-railway] stream error:", err);
      }
      if (!res.headersSent) {
        res.statusCode = 502;
        res.end("Stream error");
      } else {
        res.destroy();
      }
    });
    res.on("close", () => {
      bodyStream.destroy();
    });
    bodyStream.pipe(res);
  } catch (err) {
    console.error("[vasyan-railway] request error:", err);
    if (!res.headersSent) {
      res.statusCode = 500;
      res.setHeader("content-type", "application/json; charset=utf-8");
      res.end(JSON.stringify({ error: { code: "INTERNAL_ERROR", message: "Internal server error." } }));
    } else {
      res.end();
    }
  }
});

server.listen(PORT, HOST, () => {
  console.log(`[vasyan-railway] listening on http://${HOST}:${PORT} (db: ${dbLabel})`);
});

let shuttingDown = false;
function shutdown(signal) {
  if (shuttingDown) return;
  shuttingDown = true;
  console.log(`[vasyan-railway] received ${signal}, shutting down...`);
  server.close(() => {
    try {
      sqlite?.close();
    } catch {
      // Ignore close error on exit
    }
    process.exit(0);
  });
  setTimeout(() => process.exit(0), 5000).unref();
}

process.on("SIGTERM", () => shutdown("SIGTERM"));
process.on("SIGINT", () => shutdown("SIGINT"));
