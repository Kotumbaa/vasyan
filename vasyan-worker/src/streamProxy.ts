import {
  baseHeaders,
  errorResponse,
  jsonResponse,
  noContentResponse,
  readJsonObject,
  readOptionalString,
} from "./http";
import type { Cover, RequestContext, SearchResult, SubRouterHandler } from "./types";

interface CachedStream {
  url: string;
  mimeType: string;
  userAgent: string;
  source: "youtube" | "soundcloud";
  isHls: boolean;
  expiresAtMs: number;
}

const STREAM_CACHE = new Map<string, CachedStream>();
let cachedSoundCloudClientId: { id: string; expiresAtMs: number } | null = null;

const BROWSER_UA =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const SC_API_TIMEOUT_MS = 10_000;
const SC_STREAM_TIMEOUT_MS = 15_000;

function buildStreamCacheKey(
  scTrackId: string | null,
  videoId: string | null,
  artist: string,
  title: string,
): string {
  return `${scTrackId ? `sc:${scTrackId}` : (videoId ?? "")}|${artist}|${title}`.toLowerCase();
}

function normalizeVideoId(raw: string): string | null {
  const clean = raw.trim().replace(/^yt:/, "");
  return /^[a-zA-Z0-9_-]{11}$/.test(clean) ? clean : null;
}

function normalizeSoundCloudTrackId(raw: string): string | null {
  const match = raw.trim().match(/^sc:(\d+)$/i);
  return match?.[1] ?? null;
}

async function getSoundCloudClientId(): Promise<string | null> {
  if (cachedSoundCloudClientId && cachedSoundCloudClientId.expiresAtMs > Date.now()) {
    return cachedSoundCloudClientId.id;
  }
  try {
    const htmlRes = await fetch("https://soundcloud.com/", {
      headers: {
        "User-Agent": BROWSER_UA,
        Accept: "text/html,application/xhtml+xml",
      },
      signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
    });
    if (!htmlRes.ok) return null;
    const html = await htmlRes.text();
    const scriptMatches = Array.from(
      html.matchAll(/src="((?:https:)?\/\/a-v2\.sndcdn\.com\/assets\/[^"]+\.js)"/g),
    ).map((m) => (m[1].startsWith("//") ? `https:${m[1]}` : m[1]));

    for (const scriptUrl of scriptMatches.reverse()) {
      const jsRes = await fetch(scriptUrl, {
        headers: { "User-Agent": BROWSER_UA },
        signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
      });
      if (!jsRes.ok) continue;
      const js = await jsRes.text();
      const match = js.match(/client_id\s*[:=]\s*["']([a-zA-Z0-9]{20,40})["']/);
      if (match?.[1]) {
        cachedSoundCloudClientId = {
          id: match[1],
          expiresAtMs: Date.now() + 6 * 60 * 60 * 1000,
        };
        return match[1];
      }
    }
  } catch {
    return null;
  }
  return null;
}

interface ScTranscoding {
  url?: string;
  snipped?: boolean;
  preset?: string;
  format?: { protocol?: string; mime_type?: string };
}

function rankTranscoding(t: ScTranscoding): number {
  const proto = t.format?.protocol ?? "";
  const mime = t.format?.mime_type ?? "";
  const isMpeg = mime.startsWith("audio/mpeg");
  if (proto === "progressive") return isMpeg ? 0 : 1;
  if (proto === "hls") {
    if (isMpeg) return 2;
    if (mime.includes("mp4") || mime.includes("aac")) return 3;
    if (mime.includes("ogg") || mime.includes("opus")) return 4;
    return 5;
  }
  return 99;
}

function isPlayableTranscoding(t: ScTranscoding): boolean {
  if (!t.url || t.snipped) return false;
  const proto = t.format?.protocol ?? "";
  const mime = t.format?.mime_type ?? "";
  if (proto === "progressive") return true;
  // Skip encrypted / FairPlay HLS
  if (proto === "hls" && !mime.includes("encrypted") && !mime.includes("mpegurl")) {
    return true;
  }
  return false;
}

const UNWANTED_VARIANT_TOKENS = [
  "slowed",
  "reverb",
  "nightcore",
  "sped up",
  "speed up",
  "remix",
  "cover",
  "karaoke",
  "8d",
  "mashup",
  "instrumental",
  "live",
  "bass boosted",
  "bootleg",
  "pitched",
];

function matchesVariantToken(text: string, token: string): boolean {
  const norm = text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s]+/gu, " ")
    .replace(/\s+/g, " ")
    .trim();
  const normToken = token
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s]+/gu, " ")
    .replace(/\s+/g, " ")
    .trim();
  return normToken.length > 0 && ` ${norm} `.includes(` ${normToken} `);
}

function normalizeForCompare(text: string): string {
  return text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s]+/gu, " ")
    .replace(/\s+/g, " ")
    .trim();
}

function tokenizeNormalized(text: string): string[] {
  const norm = normalizeForCompare(text);
  return norm ? norm.split(" ") : [];
}

interface ScSearchTrack {
  id?: number;
  kind?: string;
  title?: string;
  duration?: number;
  full_duration?: number;
  artwork_url?: string | null;
  policy?: string;
  streamable?: boolean;
  user?: {
    id?: number;
    username?: string;
    avatar_url?: string | null;
  };
  media?: { transcodings?: ScTranscoding[] };
}

function upgradeSoundCloudArtwork(url: string | null | undefined): Cover | null {
  if (!url || typeof url !== "string") return null;
  const highRes = url.replace(/-large(\.[a-z0-9]+)(\?.*)?$/i, "-t500x500$1$2");
  return {
    url: highRes,
    fallbackUrl: url,
    width: 500,
    height: 500,
  };
}

function isSoundCloudTrackPlayable(item: ScSearchTrack): boolean {
  if (item.policy === "BLOCK" || item.policy === "SNIP") return false;
  if (item.streamable === false) return false;
  if (
    item.duration &&
    item.full_duration &&
    item.duration < item.full_duration - 5_000
  ) {
    return false;
  }
  const transcodings = item.media?.transcodings ?? [];
  return transcodings.some(isPlayableTranscoding);
}

function mapSoundCloudTrackToSearchResult(item: ScSearchTrack): SearchResult | null {
  if (typeof item.id !== "number" || !Number.isFinite(item.id)) return null;
  const title = (item.title ?? "").trim();
  if (!title) return null;
  const artistName = (item.user?.username ?? "").trim() || "Unknown Artist";
  const artistId =
    typeof item.user?.id === "number" && Number.isFinite(item.user.id)
      ? `sc:user:${item.user.id}`
      : "unknown";
  const durationMs = Math.max(0, Math.round(item.full_duration ?? item.duration ?? 0));
  const cover =
    upgradeSoundCloudArtwork(item.artwork_url) ??
    upgradeSoundCloudArtwork(item.user?.avatar_url);

  return {
    type: "track",
    id: `sc:${item.id}`,
    title,
    artists: [{ id: artistId, name: artistName }],
    album: null,
    durationMs,
    cover,
    explicit: null,
    audioVariant: "soundcloud",
  };
}

export async function searchSoundCloudCatalog(
  query: string,
  limit = 12,
): Promise<SearchResult[]> {
  const cleanQuery = query.trim();
  if (!cleanQuery) return [];
  const clientId = await getSoundCloudClientId();
  if (!clientId) return [];

  try {
    const clampedLimit = Math.max(1, Math.min(limit, 25));
    const searchUrl =
      `https://api-v2.soundcloud.com/search/tracks?q=${encodeURIComponent(cleanQuery)}` +
      `&client_id=${encodeURIComponent(clientId)}&limit=${clampedLimit}`;
    const res = await fetch(searchUrl, {
      headers: { "User-Agent": BROWSER_UA, Accept: "application/json" },
      signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
    });
    if (!res.ok) return [];
    const data = (await res.json()) as { collection?: ScSearchTrack[] };
    const results: SearchResult[] = [];
    for (const item of data.collection ?? []) {
      if (!isSoundCloudTrackPlayable(item)) continue;
      const mapped = mapSoundCloudTrackToSearchResult(item);
      if (mapped) results.push(mapped);
    }
    return results;
  } catch {
    return [];
  }
}

export interface DirectUrlResolveResult {
  items: SearchResult[];
  unavailableReason?: string;
}

export async function resolveSoundCloudDirectUrl(
  rawUrl: string,
): Promise<DirectUrlResolveResult> {
  let targetUrl = rawUrl.trim();
  if (!/^https?:\/\//i.test(targetUrl)) {
    targetUrl = `https://${targetUrl}`;
  }

  // Expand on.soundcloud.com short links before calling /resolve.
  try {
    const parsed = new URL(targetUrl);
    if (parsed.hostname.toLowerCase() === "on.soundcloud.com") {
      const redirectRes = await fetch(targetUrl, {
        method: "GET",
        redirect: "follow",
        headers: { "User-Agent": BROWSER_UA },
        signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
      });
      if (redirectRes.url && redirectRes.url.includes("soundcloud.com")) {
        targetUrl = redirectRes.url.split("?")[0] ?? redirectRes.url;
      }
    }
  } catch {
    // Continue with original URL
  }

  const clientId = await getSoundCloudClientId();
  if (!clientId) {
    return {
      items: [],
      unavailableReason: "SoundCloud временно недоступен (не удалось получить client_id).",
    };
  }

  try {
    const resolveUrl =
      `https://api-v2.soundcloud.com/resolve?url=${encodeURIComponent(targetUrl)}` +
      `&client_id=${encodeURIComponent(clientId)}`;
    const res = await fetch(resolveUrl, {
      headers: { "User-Agent": BROWSER_UA, Accept: "application/json" },
      signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
    });
    if (res.status === 404) {
      return {
        items: [],
        unavailableReason: "Запись по этой ссылке на SoundCloud не найдена или скрыта автором.",
      };
    }
    if (!res.ok) {
      return {
        items: [],
        unavailableReason: `SoundCloud вернул ошибку HTTP ${res.status}.`,
      };
    }
    const entity = (await res.json()) as ScSearchTrack & { tracks?: ScSearchTrack[] };
    if (entity.kind === "track") {
      if (!isSoundCloudTrackPlayable(entity)) {
        return {
          items: [],
          unavailableReason:
            "Эта запись на SoundCloud недоступна для воспроизведения (ограничена автором, регионом или подпиской Go+).",
        };
      }
      const mapped = mapSoundCloudTrackToSearchResult(entity);
      return mapped
        ? { items: [mapped] }
        : { items: [], unavailableReason: "Не удалось прочитать метаданные записи SoundCloud." };
    }
    if (entity.kind === "playlist" && Array.isArray(entity.tracks)) {
      const items: SearchResult[] = [];
      for (const t of entity.tracks) {
        if (!isSoundCloudTrackPlayable(t)) continue;
        const mapped = mapSoundCloudTrackToSearchResult(t);
        if (mapped) items.push(mapped);
      }
      if (items.length === 0) {
        return {
          items: [],
          unavailableReason: "В этом плейлисте SoundCloud нет доступных для воспроизведения треков.",
        };
      }
      return { items };
    }
    return {
      items: [],
      unavailableReason: "Ссылка SoundCloud не указывает на трек или плейлист.",
    };
  } catch {
    return {
      items: [],
      unavailableReason: "Не удалось открыть ссылку SoundCloud (таймаут или ошибка сети).",
    };
  }
}

function scoreSoundCloudCandidate(
  item: ScSearchTrack,
  expectedTitle: string,
  expectedArtist: string,
  expectedDurationMs: number,
): number {
  const scTitle = (item.title ?? "").toLowerCase();
  const scAuthor = (item.user?.username ?? "").toLowerCase();
  const normScTitle = normalizeForCompare(scTitle);
  const normScAuthor = normalizeForCompare(scAuthor);
  const normExpectedTitle = normalizeForCompare(expectedTitle);
  const normExpectedArtist = normalizeForCompare(expectedArtist);
  const expectedCombined = `${expectedTitle} ${expectedArtist}`.toLowerCase();
  let score = 0;

  for (const variant of UNWANTED_VARIANT_TOKENS) {
    if (matchesVariantToken(scTitle, variant) && !matchesVariantToken(expectedCombined, variant)) {
      score -= 100;
    }
  }

  // Strong bonus for exact title match (prevents "Track 1" / "Track 6" beating "Track 7 n").
  if (normExpectedTitle && normScTitle === normExpectedTitle) {
    score += 45;
  } else if (normExpectedTitle && normScTitle === `${normExpectedArtist} ${normExpectedTitle}`.trim()) {
    score += 40;
  }

  const titleTokens = tokenizeNormalized(expectedTitle);
  const scTitleTokens = new Set(tokenizeNormalized(scTitle));
  const scCombinedTokens = new Set(tokenizeNormalized(`${scTitle} ${scAuthor}`));
  if (titleTokens.length > 0) {
    let matched = 0;
    let missingDistinguisher = 0;
    for (const token of titleTokens) {
      if (scTitleTokens.has(token)) {
        matched++;
      } else if (token.length >= 2 && scTitle.includes(token)) {
        matched += 0.5;
      } else if (token.length === 1 || /^\d+$/.test(token)) {
        missingDistinguisher++;
      }
    }
    score += Math.round((matched / titleTokens.length) * 35);
    score -= missingDistinguisher * 22;
    if (matched === 0) score -= 30;
  }

  if (normExpectedArtist && normScAuthor === normExpectedArtist) {
    score += 20;
  }
  const artistTokens = tokenizeNormalized(expectedArtist);
  if (artistTokens.length > 0) {
    let matched = 0;
    for (const token of artistTokens) {
      if (scCombinedTokens.has(token) || (token.length >= 2 && `${scTitle} ${scAuthor}`.includes(token))) {
        matched++;
      }
    }
    score += Math.round((matched / artistTokens.length) * 20);
    if (matched === 0) score -= 15;
  }

  const scDuration = item.full_duration ?? item.duration ?? 0;
  if (expectedDurationMs > 0 && scDuration > 0) {
    const diff = Math.abs(scDuration - expectedDurationMs);
    if (diff <= 3_000) {
      score += 35;
    } else if (diff <= 8_000) {
      score += 25;
    } else if (diff <= 15_000) {
      score += 15;
    } else if (diff <= 30_000) {
      score += 5;
    } else if (diff > 45_000) {
      score -= 45;
    }
  }

  return score;
}

async function resolveSoundCloudOnEdge(
  query: string,
  diag: string[],
  expectedTitle = "",
  expectedArtist = "",
  expectedDurationMs = 0,
): Promise<CachedStream | null> {
  const cleanQuery = query.trim();
  if (!cleanQuery) {
    diag.push("sc:empty-query");
    return null;
  }
  const clientId = await getSoundCloudClientId();
  if (!clientId) {
    diag.push("sc:no-client-id");
    return null;
  }

  try {
    const searchUrl =
      `https://api-v2.soundcloud.com/search/tracks?q=${encodeURIComponent(cleanQuery)}` +
      `&client_id=${encodeURIComponent(clientId)}&limit=25`;
    const searchRes = await fetch(searchUrl, {
      headers: { "User-Agent": BROWSER_UA, Accept: "application/json" },
      signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
    });
    if (!searchRes.ok) {
      diag.push(`sc:search-http=${searchRes.status}`);
      return null;
    }

    const data = (await searchRes.json()) as {
      collection?: ScSearchTrack[];
    };

    const tracks = data.collection ?? [];
    if (tracks.length === 0) {
      diag.push("sc:0-results");
      return null;
    }

    const playableTracks = tracks
      .filter((item) => {
        if (item.policy === "BLOCK" || item.policy === "SNIP") return false;
        if (item.streamable === false) return false;
        if (
          item.duration &&
          item.full_duration &&
          item.duration < item.full_duration - 5_000
        ) {
          return false;
        }
        return true;
      })
      .map((item, idx) => ({
        item,
        score: scoreSoundCloudCandidate(
          item,
          expectedTitle || cleanQuery,
          expectedArtist,
          expectedDurationMs,
        ),
        idx,
      }))
      .sort((a, b) => (b.score !== a.score ? b.score - a.score : a.idx - b.idx))
      .map((entry) => entry.item);

    for (const item of playableTracks) {
      const resolved = await resolvePlayableTranscodings(item.media?.transcodings, clientId);
      if (resolved) return resolved;
    }
    diag.push(`sc:no-playable-in-${tracks.length}`);
  } catch (e) {
    diag.push(`sc:err=${e instanceof Error ? e.message : String(e)}`);
    return null;
  }
  return null;
}

async function resolvePlayableTranscodings(
  transcodings: ScTranscoding[] | undefined,
  clientId: string,
): Promise<CachedStream | null> {
  const candidates = (transcodings ?? [])
    .filter(isPlayableTranscoding)
    .sort((a, b) => rankTranscoding(a) - rankTranscoding(b));

  for (const transcoding of candidates) {
    if (!transcoding.url) continue;
    const sep = transcoding.url.includes("?") ? "&" : "?";
    const resolveRes = await fetch(
      `${transcoding.url}${sep}client_id=${encodeURIComponent(clientId)}`,
      {
        headers: { "User-Agent": BROWSER_UA, Accept: "application/json" },
        signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
      },
    );
    if (!resolveRes.ok) continue;
    const resolved = (await resolveRes.json()) as { url?: string };
    if (!resolved.url) continue;

    const isHls = transcoding.format?.protocol === "hls";
    const mimeType = isHls
      ? "application/vnd.apple.mpegurl"
      : transcoding.format?.mime_type?.split(";")[0]?.trim() || "audio/mpeg";

    return {
      url: resolved.url,
      mimeType,
      userAgent: BROWSER_UA,
      source: "soundcloud",
      isHls,
      expiresAtMs: Date.now() + 15 * 60 * 1000,
    };
  }
  return null;
}

function parseStreamQueryParams(url: URL) {
  const rawVideoId = url.searchParams.get("videoId") ?? "";
  const title = url.searchParams.get("title") ?? "";
  const artist = url.searchParams.get("artist") ?? "";
  const durationMs = Math.max(0, Number(url.searchParams.get("durationMs") ?? "0") || 0);
  const scTrackId = normalizeSoundCloudTrackId(rawVideoId);
  const videoId = normalizeVideoId(rawVideoId);
  return { rawVideoId, title, artist, durationMs, scTrackId, videoId };
}

async function resolveSoundCloudTrackById(
  scTrackId: string,
  diag: string[],
): Promise<CachedStream | null> {
  const clientId = await getSoundCloudClientId();
  if (!clientId) {
    diag.push("sc:no-client-id");
    return null;
  }
  try {
    const res = await fetch(
      `https://api-v2.soundcloud.com/tracks/${encodeURIComponent(scTrackId)}?client_id=${encodeURIComponent(clientId)}`,
      {
        headers: { "User-Agent": BROWSER_UA, Accept: "application/json" },
        signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
      },
    );
    if (!res.ok) {
      diag.push(`sc:track-http=${res.status}`);
      return null;
    }
    const item = (await res.json()) as {
      policy?: string;
      streamable?: boolean;
      media?: { transcodings?: ScTranscoding[] };
    };
    const resolved = await resolvePlayableTranscodings(item.media?.transcodings, clientId);
    if (resolved) return resolved;
    diag.push("sc:id-no-playable");
  } catch (e) {
    diag.push(`sc:id-err=${e instanceof Error ? e.message : String(e)}`);
  }
  return null;
}

async function resolveStreamForRelay(
  rawId: string,
  title: string,
  artist: string,
  diag: string[],
  durationMs = 0,
): Promise<CachedStream | null> {
  const scTrackId = normalizeSoundCloudTrackId(rawId);
  const videoId = normalizeVideoId(rawId);
  const cacheKey = buildStreamCacheKey(scTrackId, videoId, artist, title);
  const cached = STREAM_CACHE.get(cacheKey);
  if (cached && cached.expiresAtMs > Date.now()) {
    return cached;
  }

  let resolved: CachedStream | null = null;
  if (scTrackId) {
    resolved = await resolveSoundCloudTrackById(scTrackId, diag);
    // For explicit SoundCloud track IDs (`sc:<id>`), never silently substitute a different upload.
  } else {
    const query = [artist, title].filter(Boolean).join(" ").trim();
    if (query) {
      resolved = await resolveSoundCloudOnEdge(query, diag, title, artist, durationMs);
    }
  }

  if (resolved) {
    if (STREAM_CACHE.size > 250) {
      const firstKey = STREAM_CACHE.keys().next().value;
      if (firstKey) STREAM_CACHE.delete(firstKey);
    }
    STREAM_CACHE.set(cacheKey, resolved);
  }
  return resolved;
}

function rewriteHlsPlaylist(playlistText: string, workerOrigin: string): string {
  const proxyLine = (rawUrl: string): string => {
    const trimmed = rawUrl.trim();
    if (!trimmed.startsWith("http://") && !trimmed.startsWith("https://")) {
      return trimmed;
    }
    return `${workerOrigin}/v1/stream/seg?u=${encodeURIComponent(trimmed)}`;
  };

  return playlistText
    .split(/\r?\n/)
    .map((line) => {
      const trimmed = line.trim();
      if (!trimmed) return line;
      if (trimmed.startsWith("#")) {
        // Rewrite URI="..." inside #EXT-X-MAP or #EXT-X-KEY if present
        return line.replace(/URI="([^"]+)"/g, (_m, uri: string) => {
          return `URI="${proxyLine(uri)}"`;
        });
      }
      return proxyLine(trimmed);
    })
    .join("\n");
}

function isAllowedSegmentUrl(rawUrl: string): boolean {
  try {
    const parsed = new URL(rawUrl);
    if (parsed.protocol !== "https:") return false;
    const host = parsed.hostname.toLowerCase();
    return (
      host === "sndcdn.com" ||
      host.endsWith(".sndcdn.com") ||
      host === "soundcloud.cloud" ||
      host.endsWith(".soundcloud.cloud") ||
      host === "soundcloud.com" ||
      host.endsWith(".soundcloud.com")
    );
  } catch {
    return false;
  }
}

export const handleStreamProxyRequest: SubRouterHandler = async (
  ctx: RequestContext,
) => {
  const method = ctx.request.method.toUpperCase();
  const path = ctx.url.pathname;

  // 1. Segment proxy for SoundCloud HLS segments
  if ((method === "GET" || method === "HEAD") && path === "/v1/stream/seg") {
    const targetUrl = ctx.url.searchParams.get("u") ?? "";
    if (!isAllowedSegmentUrl(targetUrl)) {
      return errorResponse(400, "Invalid segment URL.", ctx.requestId, "BAD_REQUEST");
    }
    const upstreamHeaders = new Headers({ "User-Agent": BROWSER_UA });
    const rangeHeader = ctx.request.headers.get("range");
    if (rangeHeader) upstreamHeaders.set("Range", rangeHeader);

    let segRes: Response;
    try {
      segRes = await fetch(targetUrl, {
        method,
        headers: upstreamHeaders,
        signal: AbortSignal.timeout(SC_STREAM_TIMEOUT_MS),
      });
    } catch {
      return errorResponse(502, "Upstream segment fetch failed.", ctx.requestId, "UPSTREAM_ERROR");
    }
    if (!segRes.ok && segRes.status !== 206) {
      return errorResponse(502, `Segment HTTP ${segRes.status}`, ctx.requestId, "UPSTREAM_ERROR");
    }
    const headers = baseHeaders(ctx.requestId);
    headers.set("Content-Type", segRes.headers.get("content-type") || "audio/mpeg");
    headers.set("Accept-Ranges", "bytes");
    headers.set("Cache-Control", "public, max-age=300");
    const cl = segRes.headers.get("content-length");
    if (cl) headers.set("Content-Length", cl);
    const cr = segRes.headers.get("content-range");
    if (cr) headers.set("Content-Range", cr);
    return new Response(method === "HEAD" ? null : segRes.body, {
      status: segRes.status,
      headers,
    });
  }

  // 2. Metadata resolution endpoint: tells Android whether relay stream is HLS or progressive
  if (method === "GET" && path === "/v1/stream/resolve") {
    const { rawVideoId, title, artist, durationMs, scTrackId, videoId } =
      parseStreamQueryParams(ctx.url);

    if (!videoId && !scTrackId && !title.trim()) {
      return errorResponse(400, "Missing videoId or title.", ctx.requestId, "BAD_REQUEST");
    }

    const diag: string[] = [];
    const loudnessKey = scTrackId ? `sc:${scTrackId}` : (videoId ?? rawVideoId.trim());
    const [stream, loudnessRow] = await Promise.all([
      resolveStreamForRelay(rawVideoId, title, artist, diag, durationMs),
      loudnessKey
        ? ctx.env.DB.prepare(
            "SELECT loudness_db FROM track_loudness WHERE track_id = ? LIMIT 1",
          )
            .bind(loudnessKey)
            .first<{ loudness_db: number }>()
            .catch(() => null)
        : Promise.resolve(null),
    ]);
    if (!stream) {
      return errorResponse(
        502,
        `Unable to resolve relay stream (${diag.join("; ")}).`,
        ctx.requestId,
        "STREAM_UNAVAILABLE",
      );
    }

    const playPath = stream.isHls ? "/v1/stream/play.m3u8" : "/v1/stream/play";
    const params = new URLSearchParams();
    if (scTrackId) params.set("videoId", `sc:${scTrackId}`);
    else if (videoId) params.set("videoId", videoId);
    if (title) params.set("title", title);
    if (artist) params.set("artist", artist);
    if (durationMs > 0) params.set("durationMs", String(Math.round(durationMs)));

    const cachedLoudness =
      loudnessRow && typeof loudnessRow.loudness_db === "number" && Number.isFinite(loudnessRow.loudness_db)
        ? loudnessRow.loudness_db
        : undefined;

    return jsonResponse(
      {
        url: `${ctx.url.origin}${playPath}?${params.toString()}`,
        mimeType: stream.mimeType,
        source: stream.source,
        isHls: stream.isHls,
        ...(cachedLoudness !== undefined ? { loudnessDb: cachedLoudness } : {}),
      },
      ctx.requestId,
    );
  }

  if (method === "POST" && path === "/v1/stream/loudness") {
    if (!ctx.userId) {
      return errorResponse(401, "Unauthorized.", ctx.requestId, "UNAUTHORIZED");
    }
    const body = await readJsonObject(ctx.request);
    if (!body) {
      return errorResponse(400, "Invalid JSON body.", ctx.requestId, "BAD_REQUEST");
    }
    const trackIdField = readOptionalString(body, "trackId");
    const trackId = trackIdField.valid ? trackIdField.value?.trim() : undefined;
    const rawLoudness = body.loudnessDb;
    if (!trackId || trackId.length > 128) {
      return errorResponse(400, "Invalid trackId.", ctx.requestId, "BAD_REQUEST");
    }
    if (typeof rawLoudness !== "number" || !Number.isFinite(rawLoudness)) {
      return errorResponse(400, "Invalid loudnessDb.", ctx.requestId, "BAD_REQUEST");
    }
    const clamped = Math.max(-24, Math.min(18, rawLoudness));
    await ctx.env.DB.prepare(
      `INSERT INTO track_loudness (track_id, loudness_db, updated_at)
       VALUES (?, ?, ?)
       ON CONFLICT(track_id) DO UPDATE SET
         loudness_db = excluded.loudness_db,
         updated_at = excluded.updated_at`,
    )
      .bind(trackId, clamped, new Date().toISOString())
      .run();
    return noContentResponse(ctx.requestId);
  }

  // 3. Audio stream playback endpoint (progressive MP3 or rewritten HLS .m3u8)
  if (
    (method === "GET" || method === "HEAD") &&
    (path === "/v1/stream/play" || path === "/v1/stream/play.m3u8")
  ) {
    const { rawVideoId, title, artist, durationMs, scTrackId, videoId } =
      parseStreamQueryParams(ctx.url);

    if (!videoId && !scTrackId && !title.trim()) {
      return errorResponse(400, "Missing videoId or title.", ctx.requestId, "BAD_REQUEST");
    }

    const diag: string[] = [];
    const stream = await resolveStreamForRelay(rawVideoId, title, artist, diag, durationMs);
    if (!stream) {
      return errorResponse(
        502,
        `Unable to resolve playable audio stream on relay (${diag.join("; ")}).`,
        ctx.requestId,
        "STREAM_UNAVAILABLE",
      );
    }

    if (stream.isHls) {
      let m3u8Res: Response;
      try {
        m3u8Res = await fetch(stream.url, {
          headers: { "User-Agent": stream.userAgent },
          signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
        });
      } catch {
        STREAM_CACHE.delete(buildStreamCacheKey(scTrackId, videoId, artist, title));
        return errorResponse(502, "Upstream HLS playlist fetch failed.", ctx.requestId, "UPSTREAM_ERROR");
      }
      if (!m3u8Res.ok) {
        STREAM_CACHE.delete(buildStreamCacheKey(scTrackId, videoId, artist, title));
        return errorResponse(502, `HLS playlist HTTP ${m3u8Res.status}`, ctx.requestId, "UPSTREAM_ERROR");
      }
      const playlistText = await m3u8Res.text();
      const rewritten = rewriteHlsPlaylist(playlistText, ctx.url.origin);
      const headers = baseHeaders(ctx.requestId);
      headers.set("Content-Type", "application/vnd.apple.mpegurl; charset=utf-8");
      headers.set("X-Stream-Source", stream.source);
      return new Response(method === "HEAD" ? null : rewritten, {
        status: 200,
        headers,
      });
    }

    const upstreamHeaders = new Headers({ "User-Agent": stream.userAgent });
    const rangeHeader = ctx.request.headers.get("range");
    if (rangeHeader) upstreamHeaders.set("Range", rangeHeader);

    let upstreamRes: Response;
    try {
      upstreamRes = await fetch(stream.url, {
        method,
        headers: upstreamHeaders,
        signal: AbortSignal.timeout(SC_STREAM_TIMEOUT_MS),
      });
    } catch {
      STREAM_CACHE.delete(buildStreamCacheKey(scTrackId, videoId, artist, title));
      return errorResponse(502, "Upstream audio fetch failed.", ctx.requestId, "UPSTREAM_ERROR");
    }
    if (!upstreamRes.ok && upstreamRes.status !== 206) {
      STREAM_CACHE.delete(buildStreamCacheKey(scTrackId, videoId, artist, title));
      return errorResponse(
        502,
        `Upstream audio returned HTTP ${upstreamRes.status}.`,
        ctx.requestId,
        "UPSTREAM_ERROR",
      );
    }

    const headers = baseHeaders(ctx.requestId);
    headers.set(
      "Content-Type",
      upstreamRes.headers.get("content-type") || stream.mimeType,
    );
    headers.set("Accept-Ranges", "bytes");
    headers.set("X-Stream-Source", stream.source);
    const cl = upstreamRes.headers.get("content-length");
    if (cl) headers.set("Content-Length", cl);
    const cr = upstreamRes.headers.get("content-range");
    if (cr) headers.set("Content-Range", cr);

    return new Response(method === "HEAD" ? null : upstreamRes.body, {
      status: upstreamRes.status,
      headers,
    });
  }

  return null;
};
