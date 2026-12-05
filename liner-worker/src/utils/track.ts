import type { Track } from "../types";

export function fallbackTrack(trackId: string): Track {
  return {
    id: trackId,
    title: trackId,
    artists: [],
    durationMs: 0,
  };
}

export function normalizeTrack(candidate: Track, trackId: string): Track {
  return {
    ...candidate,
    id: candidate.id || trackId,
    artists: Array.isArray(candidate.artists) ? candidate.artists : [],
    durationMs: typeof candidate.durationMs === "number" ? candidate.durationMs : 0,
  };
}

export function parseTrackSnapshot(
  raw: string | null | undefined,
  trackId: string,
): Track {
  if (!raw) return fallbackTrack(trackId);
  try {
    const parsed = JSON.parse(raw) as Track;
    if (!parsed || typeof parsed !== "object") return fallbackTrack(trackId);
    return normalizeTrack(parsed, trackId);
  } catch {
    return fallbackTrack(trackId);
  }
}

export function extractTrackFromBody(
  body: { track?: Track | null; trackSnapshot?: Track | null } | null,
  trackId: string,
): Track {
  const candidate = body?.trackSnapshot ?? body?.track;
  if (!candidate) return fallbackTrack(trackId);
  return normalizeTrack(candidate, trackId);
}

export function clampLimit(
  raw: string | null | undefined,
  fallback: number,
  min: number,
  max: number,
): number {
  const parsed = Number.parseInt(raw ?? "", 10);
  if (!Number.isFinite(parsed)) return fallback;
  return Math.max(min, Math.min(max, parsed));
}
