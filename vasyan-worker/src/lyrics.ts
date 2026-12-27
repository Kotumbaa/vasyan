import { detectTrackVariantTags } from "./recordings";
import { fetchYouTubeTrackMeta } from "./catalog";
import { baseHeaders, errorResponse, jsonResponse, safeDecodeURIComponent } from "./http";
import type {
  LyricsCandidate,
  LyricsQuality,
  LyricsSearchResult,
  LyricsStreamEvent,
  RequestContext,
  SubRouterHandler,
  TrackArtist,
} from "./types";

interface LrclibRecord {
  id?: number;
  trackName?: string;
  artistName?: string;
  albumName?: string;
  duration?: number;
  instrumental?: boolean;
  plainLyrics?: string | null;
  syncedLyrics?: string | null;
}

const LRCLIB_BASE = "https://lrclib.net/api";
const LRCLIB_USER_AGENT = "Vasyan-Worker/1.0";
const REQUEST_TIMEOUT_MS = 10_000;

function normalizeText(value: string): string {
  return value.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
}

function titleKey(title: string): string {
  // Ignore video metadata without allowing a shorter song name to match a different title.
  return normalizeText(title.replace(/\s*[\[(](?:official (?:music )?(?:video|audio)|lyrics?|feat\.?\s+[^)\]]+)[\])]\s*$/iu, ""));
}

function primaryArtist(artist: string): string {
  return normalizeText(artist.split(/,\s+|\s+(?:feat\.?|ft\.?|featuring|&)\s+/iu, 1)[0]);
}

function durationDelta(record: LrclibRecord, durationMs?: number | null): number | undefined {
  if (!durationMs || durationMs <= 0 || !record.duration || record.duration <= 0) return undefined;
  return Math.abs(durationMs - Math.round(record.duration * 1000));
}

function sameRecording(record: LrclibRecord, title: string, artist: string): boolean {
  const name = record.trackName ?? "";
  const song = titleKey(name);
  const performer = primaryArtist(record.artistName ?? "");
  return !!song && !!performer && song === titleKey(title) && performer === primaryArtist(artist)
    && detectTrackVariantTags(name) === detectTrackVariantTags(title);
}

function buildQuality(
  record: LrclibRecord,
  queryTitle: string,
  queryArtist: string,
  queryDurationMs?: number | null,
): LyricsQuality {
  const hasSynced = Boolean(record.syncedLyrics?.trim());
  const recTitle = normalizeText(record.trackName ?? "");
  const qTitle = normalizeText(queryTitle);
  const recArtist = normalizeText(record.artistName ?? "");
  const qArtist = normalizeText(queryArtist);

  let match = 0.7;
  const reasons: string[] = [];
  if (recTitle && qTitle && (recTitle === qTitle || recTitle.includes(qTitle) || qTitle.includes(recTitle))) {
    match += 0.15;
    reasons.push("title_match");
  }
  if (recArtist && qArtist && (recArtist === qArtist || recArtist.includes(qArtist) || qArtist.includes(recArtist))) {
    match += 0.15;
    reasons.push("artist_match");
  }

  const diff = durationDelta(record, queryDurationMs);
  if (diff !== undefined) {
    if (diff <= 3000) {
      match = Math.min(1, match + 0.05);
      reasons.push("duration_exact");
    } else if (diff > 5_000) {
      match = Math.max(0, match - Math.min(0.8, diff / 15_000));
      reasons.push("duration_mismatch");
    }
  }

  const sync = hasSynced ? 1.0 : 0.35;
  const content = 0.95;
  const source = 0.9;
  const total = Number(
    (match * 0.4 + sync * 0.3 + content * 0.15 + source * 0.15).toFixed(3),
  );

  return {
    total,
    match: Number(match.toFixed(3)),
    content,
    sync,
    source,
    reasons,
  };
}

function toCandidate(
  record: LrclibRecord,
  queryTitle: string,
  queryArtist: string,
  queryDurationMs?: number | null,
): LyricsCandidate | null {
  if (!sameRecording(record, queryTitle, queryArtist)) return null;
  const delta = durationDelta(record, queryDurationMs) ?? 0;
  // Do not drive the playback cursor with timestamps from a different cut.
  const synced = delta <= 8_000 ? record.syncedLyrics?.trim() : undefined;
  const plain = record.plainLyrics?.trim();
  if (!synced && !plain) return null;

  const isSynced = Boolean(synced);
  const content = (synced || plain)!;
  const durationMs =
    typeof record.duration === "number" && record.duration > 0
      ? Math.round(record.duration * 1000)
      : queryDurationMs ?? undefined;

  return {
    matchedTrack: {
      title: record.trackName ?? queryTitle,
      artists: record.artistName ? [record.artistName] : [queryArtist],
      durationMs: durationMs ?? null,
    },
    lyrics: {
      format: isSynced ? "lrc" : "plain",
      content,
    },
    syncHint: isSynced ? "line_synced" : "plain",
    provider: "lrclib",
    contentKind: isSynced ? "line_synced" : "plain",
    syncLevel: isSynced ? "line_level" : "plain",
    topPriority: true,
    quality: buildQuality(record, queryTitle, queryArtist, queryDurationMs),
  };
}

async function fetchLrclibJson<T>(pathAndQuery: string): Promise<{ status: number; data: T | null }> {
  const res = await fetch(`${LRCLIB_BASE}${pathAndQuery}`, {
    headers: {
      Accept: "application/json",
      "User-Agent": LRCLIB_USER_AGENT,
    },
    signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
  });
  if (res.status === 404) {
    return { status: 404, data: null };
  }
  if (!res.ok) {
    throw new Error(`LRCLIB failed with HTTP ${res.status}`);
  }
  const data = (await res.json()) as T;
  return { status: res.status, data };
}

async function lookupLrclib(
  title: string,
  artist: string,
  durationMs?: number | null,
): Promise<{ candidate: LyricsCandidate | null; instrumental: boolean }> {
  const params = new URLSearchParams({
    track_name: title,
    artist_name: artist,
  });
  if (durationMs && durationMs > 0) {
    params.set("duration", String(Math.round(durationMs / 1000)));
  }

  let fallback: LyricsCandidate | null = null;
  try {
    const exact = await fetchLrclibJson<LrclibRecord>(`/get?${params.toString()}`);
    if (exact.data && sameRecording(exact.data, title, artist)) {
      if (exact.data.instrumental && (durationDelta(exact.data, durationMs) ?? 0) <= 5_000) {
        return { candidate: null, instrumental: true };
      }
      const candidate = toCandidate(exact.data, title, artist, durationMs);
      if (candidate?.lyrics.format === "lrc" && !candidate.quality.reasons?.includes("duration_mismatch")) {
        return { candidate, instrumental: false };
      }
      fallback = candidate;
    }
  } catch {
    // Fall through to search endpoint
  }

  const searchParams = new URLSearchParams({
    track_name: title,
    artist_name: artist,
  });
  try {
    const search = await fetchLrclibJson<LrclibRecord[]>(`/search?${searchParams.toString()}`);
    const records = Array.isArray(search.data) ? search.data : [];
    let best = fallback;
    for (const record of records) {
      const candidate = toCandidate(record, title, artist, durationMs);
      if (candidate && (!best || candidate.quality.total > best.quality.total)) best = candidate;
    }
    const instrumental = !best && records.some(rec => rec.instrumental
      && sameRecording(rec, title, artist) && (durationDelta(rec, durationMs) ?? 0) <= 5_000);
    return { candidate: best, instrumental };
  } catch (error) {
    if (fallback) return { candidate: fallback, instrumental: false };
    throw error;
  }
}

async function resolveTrackMetadata(
  trackId: string,
): Promise<{ title: string; artists: TrackArtist[]; durationMs: number } | null> {
  return fetchYouTubeTrackMeta(trackId);
}

async function handleLyricsSearch(reqCtx: RequestContext): Promise<Response> {
  const title = reqCtx.url.searchParams.get("title")?.trim() ?? "";
  const artist = reqCtx.url.searchParams.get("artist")?.trim() ?? "";
  const durationParam = reqCtx.url.searchParams.get("durationMs");
  const durationMs = durationParam ? Number.parseInt(durationParam, 10) : null;

  if (!title || !artist) {
    return errorResponse(
      400,
      "Query parameters 'title' and 'artist' are required.",
      reqCtx.requestId,
      "BAD_REQUEST",
    );
  }

  try {
    const { candidate } = await lookupLrclib(
      title,
      artist,
      Number.isFinite(durationMs) ? durationMs : null,
    );
    if (!candidate) {
      return errorResponse(
        404,
        "Lyrics not found.",
        reqCtx.requestId,
        "LYRICS_NOT_FOUND",
      );
    }

    const result: LyricsSearchResult = {
      provider: "lrclib",
      cached: false,
      candidate,
    };
    return jsonResponse(result, reqCtx.requestId);
  } catch (err) {
    const message =
      err instanceof Error ? err.message : "Failed to search lyrics.";
    return errorResponse(502, message, reqCtx.requestId, "UPSTREAM_ERROR");
  }
}

function formatSseEvent(event: LyricsStreamEvent): string {
  return `data: ${JSON.stringify(event)}\n\n`;
}

async function handleTrackLyricsStream(
  reqCtx: RequestContext,
  trackId: string,
): Promise<Response> {
  if (!trackId) {
    return errorResponse(400, "Track id is required.", reqCtx.requestId, "BAD_REQUEST");
  }

  let title = reqCtx.url.searchParams.get("title")?.trim() ?? "";
  let artist = reqCtx.url.searchParams.get("artist")?.trim() ?? "";
  const durationParam = reqCtx.url.searchParams.get("durationMs");
  let durationMs = durationParam ? Number.parseInt(durationParam, 10) : 0;
  if (!Number.isFinite(durationMs) || durationMs < 0) durationMs = 0;

  let artists: TrackArtist[] = artist ? [{ id: "unknown", name: artist }] : [];

  if (!title || !artist) {
    const resolved = await resolveTrackMetadata(trackId);
    if (resolved) {
      if (!title) title = resolved.title;
      if (!artist) {
        artists = resolved.artists;
        artist = resolved.artists[0]?.name ?? "";
      }
      if (!durationMs && resolved.durationMs > 0) {
        durationMs = resolved.durationMs;
      }
    }
  }

  const events: LyricsStreamEvent[] = [
    {
      type: "metadata",
      track: {
        id: trackId,
        title: title || trackId,
        artists,
        durationMs,
      },
    },
  ];

  const startedAt = Date.now();
  if (title && artist) {
    try {
      const { candidate, instrumental } = await lookupLrclib(
        title,
        artist,
        durationMs > 0 ? durationMs : null,
      );
      const elapsed = Date.now() - startedAt;

      if (candidate) {
        events.push({
          type: "provider",
          provider: "lrclib",
          status: "found",
          syncLevel: candidate.syncLevel,
          candidate,
          durationMs: elapsed,
        });
        events.push({
          type: "done",
          cached: false,
          best: {
            provider: "lrclib",
            quality: candidate.quality.total,
            syncLevel: candidate.syncLevel,
          },
        });
      } else {
        events.push({
          type: "provider",
          provider: "lrclib",
          status: "not_found",
          ...(instrumental ? { instrumental: true } : {}),
          durationMs: elapsed,
        });
        events.push({
          type: "done",
          cached: false,
          status: "not_found",
          ...(instrumental ? { instrumental: true } : {}),
        });
      }
    } catch (err) {
      const elapsed = Date.now() - startedAt;
      const message =
        err instanceof Error ? err.message : "LRCLIB request failed";
      events.push({
        type: "provider",
        provider: "lrclib",
        status: "error",
        message,
        durationMs: elapsed,
      });
      events.push({
        type: "done",
        cached: false,
        status: "not_found",
      });
    }
  } else {
    events.push({
      type: "provider",
      provider: "lrclib",
      status: "not_found",
      durationMs: 0,
    });
    events.push({
      type: "done",
      cached: false,
      status: "not_found",
    });
  }

  const sseBody = events.map(formatSseEvent).join("");
  const headers = baseHeaders(reqCtx.requestId, {
    "Content-Type": "text/event-stream; charset=utf-8",
    "Cache-Control": "no-cache, no-transform",
    Connection: "keep-alive",
  });
  return new Response(sseBody, { status: 200, headers });
}

export const handleLyricsRequest: SubRouterHandler = async (reqCtx) => {
  if (reqCtx.request.method.toUpperCase() !== "GET") return null;

  const { pathname } = reqCtx.url;

  if (pathname === "/v1/me/lyrics/search") {
    return handleLyricsSearch(reqCtx);
  }

  if (pathname.startsWith("/v1/tracks/") && pathname.endsWith("/lyrics")) {
    const rawId = pathname.slice(
      "/v1/tracks/".length,
      pathname.length - "/lyrics".length,
    );
    const decoded = safeDecodeURIComponent(rawId);
    if (decoded === null) {
      return errorResponse(400, "Invalid track id.", reqCtx.requestId, "BAD_REQUEST");
    }
    const trackId = decoded.trim();
    if (trackId && !trackId.includes("/")) {
      return handleTrackLyricsStream(reqCtx, trackId);
    }
  }

  return null;
};
