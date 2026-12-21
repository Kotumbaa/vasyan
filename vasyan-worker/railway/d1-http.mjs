function normalizeParam(value) {
  if (value === undefined) return null;
  if (typeof value === "boolean") return value ? 1 : 0;
  return value;
}

function formatD1Error(status, payload) {
  const errors = Array.isArray(payload?.errors) ? payload.errors : [];
  const detail = errors
    .map((e) => (e?.code ? `[${e.code}] ${e.message}` : e?.message))
    .filter(Boolean)
    .join("; ");
  return `D1 API error (HTTP ${status})${detail ? `: ${detail}` : ""}`;
}

function toResultItem(item) {
  return {
    success: Boolean(item?.success ?? true),
    meta: item?.meta ?? {
      changes: 0,
      last_row_id: 0,
      changed_db: false,
      duration: 0,
    },
    results: Array.isArray(item?.results) ? item.results : [],
  };
}

/**
 * Cloudflare D1 REST API adapter implementing the D1 binding surface (`prepare`, `batch`, `exec`).
 */
export function createHttpD1Client({
  accountId,
  databaseId,
  apiToken,
  fetchImpl = fetch,
  timeoutMs = 15_000,
}) {
  if (!accountId || !databaseId || !apiToken) {
    throw new Error("createHttpD1Client requires accountId, databaseId, and apiToken");
  }

  const endpoint = `https://api.cloudflare.com/client/v4/accounts/${encodeURIComponent(
    accountId,
  )}/d1/database/${encodeURIComponent(databaseId)}/query`;

  async function callD1(payload) {
    const resp = await fetchImpl(endpoint, {
      method: "POST",
      headers: {
        authorization: `Bearer ${apiToken}`,
        "content-type": "application/json",
      },
      body: JSON.stringify(payload),
      signal: AbortSignal.timeout(timeoutMs),
    });

    let body = null;
    try {
      body = await resp.json();
    } catch {
      body = null;
    }

    if (!resp.ok || body?.success !== true || !Array.isArray(body?.result)) {
      throw new Error(formatD1Error(resp.status, body));
    }

    for (const item of body.result) {
      if (item?.success === false) {
        throw new Error(`D1 statement failed: ${item.error || "unknown error"}`);
      }
    }

    return body.result;
  }

  function createPreparedStatement(sql, boundValues = []) {
    return {
      __sql: sql,
      __params: boundValues,
      bind(...values) {
        return createPreparedStatement(sql, values.map(normalizeParam));
      },
      async first(colName) {
        const [item] = await callD1({ sql, params: boundValues });
        const row = Array.isArray(item?.results) ? item.results[0] : undefined;
        if (!row) return null;
        if (colName !== undefined) return row[colName] ?? null;
        return row;
      },
      async all() {
        const [item] = await callD1({ sql, params: boundValues });
        return toResultItem(item);
      },
      async run() {
        const [item] = await callD1({ sql, params: boundValues });
        return toResultItem(item);
      },
      async raw() {
        const [item] = await callD1({ sql, params: boundValues });
        const rows = Array.isArray(item?.results) ? item.results : [];
        return rows.map((row) => Object.values(row));
      },
    };
  }

  return {
    prepare(sql) {
      return createPreparedStatement(sql);
    },
    async batch(statements) {
      if (!Array.isArray(statements) || statements.length === 0) return [];
      const payload = {
        batch: statements.map((stmt) => ({
          sql: stmt.__sql,
          params: Array.isArray(stmt.__params) ? stmt.__params : [],
        })),
      };
      const items = await callD1(payload);
      return items.map(toResultItem);
    },
    async exec(sql) {
      const start = performance.now();
      const items = await callD1({ sql, params: [] });
      return {
        count: items.length,
        duration: performance.now() - start,
      };
    },
  };
}
