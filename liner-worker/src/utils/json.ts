export type JsonRecord = Record<string, unknown>;

export function asRecord(value: unknown): JsonRecord | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as JsonRecord)
    : null;
}

export function asArray(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

export function recordAt(value: unknown, ...keys: string[]): JsonRecord | null {
  let cur: unknown = value;
  for (const key of keys) {
    const rec = asRecord(cur);
    if (!rec) return null;
    cur = rec[key];
  }
  return asRecord(cur);
}

export function walkRecords(value: unknown, visit: (rec: JsonRecord) => void): void {
  if (!value || typeof value !== "object") return;
  if (Array.isArray(value)) {
    for (const item of value) walkRecords(item, visit);
    return;
  }
  const rec = value as JsonRecord;
  visit(rec);
  for (const child of Object.values(rec)) {
    if (child && typeof child === "object") {
      walkRecords(child, visit);
    }
  }
}

export function findFirst(
  value: unknown,
  predicate: (rec: JsonRecord) => boolean,
): JsonRecord | null {
  if (!value || typeof value !== "object") return null;
  if (Array.isArray(value)) {
    for (const item of value) {
      const found = findFirst(item, predicate);
      if (found) return found;
    }
    return null;
  }
  const rec = value as JsonRecord;
  if (predicate(rec)) return rec;
  for (const child of Object.values(rec)) {
    if (child && typeof child === "object") {
      const found = findFirst(child, predicate);
      if (found) return found;
    }
  }
  return null;
}
