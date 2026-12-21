import {
  baseHeaders,
  errorResponse,
  jsonResponse,
  noContentResponse,
  readJsonObject,
  readOptionalString,
} from "./http";
import type { Cover, RequestContext, SearchResult, SubRouterHandler } from "./types";
import { normalizeSearchText } from "./recordings";

interface CachedStream {
  url: string;
  mimeType: string;
  userAgent: string;
  source: "soundcloud" | "youtube";
  recordingId: string;
  durationMs: number;
  isHls: boolean;
  expiresAtMs: number;
}

const YT_IOS_UA =
  "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
const YT_IOS_VERSION = "20.10.4";
const YT_CACHE_TTL_MS = 25 * 60_000;
const YT_STREAM_TIMEOUT_MS = 30_000;

const STREAM_CACHE = new Map<string, CachedStream>();
let cachedSoundCloudClientId: { id: string; expiresAtMs: number } | null = null;

const BROWSER_UA =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const SC_API_TIMEOUT_MS = 10_000;
const SC_STREAM_TIMEOUT_MS = 15_000;
const MAX_RECORDING_DURATION_DIFF_MS = 5_000;

function buildStreamCacheKey(query: StreamQuery): string {
  if (query.scTrackId) return `sc:${query.scTrackId}`;
  if (query.rawVideoId.trim().toLowerCase().startsWith("yt:") && query.videoId) {
    return `yt:${query.videoId}`;
  }
  return JSON.stringify([
    query.rawVideoId,
    query.title,
    query.artist,
    query.primaryArtist,
    query.durationMs,
    query.allowYoutube ? 1 : 0,
  ]);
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
    verified?: boolean;
    avatar_url?: string | null;
  };
  publisher_metadata?: { artist?: string };
  media?: { transcodings?: ScTranscoding[] };
}

function soundCloudDurationMs(item: ScSearchTrack): number {
  const duration = item.full_duration || item.duration || 0;
  return Number.isFinite(duration) && duration > 0 ? Math.round(duration) : 0;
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
  const durationMs = soundCloudDurationMs(item);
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

function splitArtistCandidates(raw: string): string[] {
  const out: string[] = [];
  const full = normalizeSearchText(raw);
  if (full) out.push(full);
  for (const part of raw.split(/\s*(?:,|;|\/|&|\bfeat\.?\b|\bft\.?\b|\bwith\b)\s*/i)) {
    const norm = normalizeSearchText(part);
    if (norm && !out.includes(norm)) out.push(norm);
  }
  return out;
}

function stripBenignTitleTags(title: string): string {
  return title
    .replace(
      /\s*(?:\(|\[)\s*(?:official\s+(?:audio|video|music\s+video|lyric\s+video|visualizer)|audio|lyrics?|lyric\s+video|visualizer|hq|explicit|clean|prod\.?\s+[^)\]]*)\s*(?:\)|\])\s*/gi,
      " ",
    )
    .replace(/\s+/g, " ")
    .trim();
}

function matchesSoundCloudTitle(
  title: string,
  expectedTitle: string,
  expectedArtists: Set<string>,
): { matched: boolean; hasExplicitArtistInTitle: boolean } {
  const stripped = stripBenignTitleTags(title);
  const candidates = [...new Set([title, stripped].map(normalizeSearchText).filter(Boolean))];
  for (const candidate of candidates) {
    if (candidate === expectedTitle) {
      return { matched: true, hasExplicitArtistInTitle: false };
    }
    for (const artist of expectedArtists) {
      if (candidate === `${artist} ${expectedTitle}` || candidate === `${expectedTitle} ${artist}`) {
        return { matched: true, hasExplicitArtistInTitle: true };
      }
    }
  }
  return { matched: false, hasExplicitArtistInTitle: false };
}

async function fetchSoundCloudSearchCollection(
  searchQuery: string,
  clientId: string,
  diag: string[],
): Promise<ScSearchTrack[]> {
  const searchUrl =
    `https://api-v2.soundcloud.com/search/tracks?q=${encodeURIComponent(searchQuery)}` +
    `&client_id=${encodeURIComponent(clientId)}&limit=25`;
  const searchRes = await fetch(searchUrl, {
    headers: { "User-Agent": BROWSER_UA, Accept: "application/json" },
    signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
  });
  if (!searchRes.ok) {
    diag.push(`sc:search-http=${searchRes.status}`);
    return [];
  }
  const data = (await searchRes.json()) as { collection?: ScSearchTrack[] };
  return data.collection ?? [];
}

async function resolveSoundCloudOnEdge(query: StreamQuery, diag: string[]): Promise<CachedStream | null> {
  const expectedTitle = normalizeSearchText(query.title);
  const expectedArtists = new Set<string>();
  for (const raw of [query.primaryArtist, query.artist]) {
    for (const a of splitArtistCandidates(raw)) {
      expectedArtists.add(a);
    }
  }
  if (!expectedTitle || expectedArtists.size === 0 || !query.durationMs) {
    diag.push("sc:missing-recording-metadata");
    return null;
  }
  const clientId = await getSoundCloudClientId();
  if (!clientId) {
    diag.push("sc:no-client-id");
    return null;
  }

  try {
    const primaryQuery = [query.artist || query.primaryArtist, query.title].join(" ").trim();
    const collection = await fetchSoundCloudSearchCollection(primaryQuery, clientId, diag);
    const seenIds = new Set<number>();
    const allTracks: ScSearchTrack[] = [];
    for (const item of collection) {
      if (typeof item.id === "number" && !seenIds.has(item.id)) {
        seenIds.add(item.id);
        allTracks.push(item);
      }
    }

    const rankMatches = (items: ScSearchTrack[]) =>
      items.flatMap((item) => {
        const titleMatch = matchesSoundCloudTitle(item.title ?? "", expectedTitle, expectedArtists);
        if (!titleMatch.matched) return [];
        const duration = soundCloudDurationMs(item);
        const diff = Math.abs(duration - query.durationMs);
        if (!duration || diff > MAX_RECORDING_DURATION_DIFF_MS) return [];
        const uploader = expectedArtists.has(normalizeSearchText(item.user?.username ?? ""));
        const publisher = expectedArtists.has(normalizeSearchText(item.publisher_metadata?.artist ?? ""));
        // Allow mirror/fan uploads ONLY when the title explicitly pairs both artist and track title.
        const explicitPair = titleMatch.hasExplicitArtistInTitle;
        if (!uploader && !publisher && !explicitPair) return [];
        // Priority: publisher metadata / verified artist > matching uploader > explicit "Artist - Title" mirror.
        const provenance = (uploader || publisher)
          ? 1 + Number(uploader && !!item.user?.verified) + Number(publisher)
          : 0;
        return [{ item, diff, provenance }];
      }).sort((a, b) => b.provenance - a.provenance || a.diff - b.diff);

    let matches = rankMatches(allTracks);

    // For featured tracks ("A, B, C Title"), retry once with just the primary artist if nothing matched.
    const leadArtist = query.primaryArtist || splitArtistCandidates(query.artist)[1] || "";
    const simplifiedQuery = [leadArtist, query.title].join(" ").trim();
    if (matches.length === 0 && leadArtist && simplifiedQuery.toLowerCase() !== primaryQuery.toLowerCase()) {
      const extra = await fetchSoundCloudSearchCollection(simplifiedQuery, clientId, diag);
      for (const item of extra) {
        if (typeof item.id === "number" && !seenIds.has(item.id)) {
          seenIds.add(item.id);
          allTracks.push(item);
        }
      }
      matches = rankMatches(allTracks);
    }

    for (const { item } of matches) {
      if (!isSoundCloudTrackPlayable(item)) continue;
      const resolved = await resolvePlayableTranscodings(item, clientId).catch(() => null);
      if (resolved) return resolved;
    }
    diag.push(matches.length ? "sc:matching-recording-unavailable" : "sc:no-matching-recording");
  } catch (e) {
    diag.push(`sc:err=${e instanceof Error ? e.message : String(e)}`);
    return null;
  }
  return null;
}

async function resolvePlayableTranscodings(
  item: ScSearchTrack,
  clientId: string,
): Promise<CachedStream | null> {
  if (typeof item.id !== "number" || !Number.isSafeInteger(item.id) || item.id <= 0) return null;
  const candidates = (item.media?.transcodings ?? [])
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
      recordingId: `sc:${item.id}`,
      durationMs: soundCloudDurationMs(item),
      isHls,
      expiresAtMs: Date.now() + 15 * 60 * 1000,
    };
  }
  return null;
}

type StreamQuery = ReturnType<typeof parseStreamQueryParams>;

function parseStreamQueryParams(url: URL) {
  const rawVideoId = url.searchParams.get("videoId") ?? "";
  const title = url.searchParams.get("title") ?? "";
  const artist = url.searchParams.get("artist") ?? "";
  const primaryArtist = url.searchParams.get("primaryArtist") ?? "";
  const duration = Number(url.searchParams.get("durationMs"));
  const durationMs = Number.isSafeInteger(duration) && duration > 0 ? duration : 0;
  const scTrackId = normalizeSoundCloudTrackId(rawVideoId);
  const videoId = normalizeVideoId(rawVideoId);
  const allowYoutube = url.searchParams.get("allowYoutube") === "1";
  return { rawVideoId, title, artist, primaryArtist, durationMs, scTrackId, videoId, allowYoutube };
}

async function resolveYouTubeStreamOnServer(
  videoId: string,
  diag: string[],
): Promise<CachedStream | null> {
  try {
    const res = await fetch(
      "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "User-Agent": YT_IOS_UA,
          "X-YouTube-Client-Name": "5",
          "X-YouTube-Client-Version": YT_IOS_VERSION,
        },
        body: JSON.stringify({
          context: {
            client: {
              clientName: "IOS",
              clientVersion: YT_IOS_VERSION,
              osName: "iPhone",
              osVersion: "18.3.2.22D82",
              deviceMake: "Apple",
              deviceModel: "iPhone16,2",
              hl: "en",
              gl: "US",
            },
          },
          videoId,
          contentCheckOk: true,
          racyCheckOk: true,
        }),
        signal: AbortSignal.timeout(SC_API_TIMEOUT_MS),
      },
    );
    if (!res.ok) {
      diag.push(`yt:http-${res.status}`);
      return null;
    }
    const payload = (await res.json()) as {
      playabilityStatus?: { status?: string; reason?: string };
      videoDetails?: { lengthSeconds?: string };
      streamingData?: {
        adaptiveFormats?: Array<{
          url?: string;
          mimeType?: string;
          bitrate?: number;
          approxDurationMs?: string;
        }>;
      };
    };
    const status = payload.playabilityStatus?.status;
    if (status !== "OK") {
      diag.push(`yt:${(status || "unplayable").toLowerCase()}`);
      return null;
    }
    const formats = (payload.streamingData?.adaptiveFormats ?? []).filter(
      (f) => typeof f.url === "string" && f.url.startsWith("https://") && f.mimeType?.startsWith("audio/"),
    );
    const mp4 = formats
      .filter((f) => f.mimeType?.startsWith("audio/mp4"))
      .sort((a, b) => (b.bitrate ?? 0) - (a.bitrate ?? 0));
    const chosen = mp4[0] ?? formats.sort((a, b) => (b.bitrate ?? 0) - (a.bitrate ?? 0))[0];
    if (!chosen?.url) {
      diag.push("yt:no-audio-format");
      return null;
    }
    const approxMs = Number(chosen.approxDurationMs);
    const detailSec = Number(payload.videoDetails?.lengthSeconds);
    const durationMs =
      Number.isFinite(approxMs) && approxMs > 0
        ? Math.round(approxMs)
        : Number.isFinite(detailSec) && detailSec > 0
          ? Math.round(detailSec * 1000)
          : 0;
    const rawMime = (chosen.mimeType || "audio/mp4").split(";")[0].trim() || "audio/mp4";
    return {
      url: chosen.url,
      mimeType: rawMime,
      userAgent: YT_IOS_UA,
      source: "youtube",
      recordingId: `yt:${videoId}`,
      durationMs,
      isHls: false,
      expiresAtMs: Date.now() + YT_CACHE_TTL_MS,
    };
  } catch {
    diag.push("yt:fetch-failed");
    return null;
  }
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
    const item = (await res.json()) as ScSearchTrack;
    if (String(item.id) === scTrackId && isSoundCloudTrackPlayable(item)) {
      const resolved = await resolvePlayableTranscodings(item, clientId);
      if (resolved) return resolved;
    }
    diag.push("sc:id-no-playable");
  } catch (e) {
    diag.push(`sc:id-err=${e instanceof Error ? e.message : String(e)}`);
  }
  return null;
}

async function resolveStreamForRelay(
  query: StreamQuery,
  diag: string[],
): Promise<CachedStream | null> {
  const cacheKey = buildStreamCacheKey(query);
  const cached = STREAM_CACHE.get(cacheKey);
  if (cached && cached.expiresAtMs > Date.now()) {
    return cached;
  }

  const isPinnedYt =
    query.rawVideoId.trim().toLowerCase().startsWith("yt:") && Boolean(query.videoId);
  let resolved: CachedStream | null = null;
  if (query.scTrackId) {
    resolved = await resolveSoundCloudTrackById(query.scTrackId, diag);
  } else if (isPinnedYt && query.videoId) {
    resolved = await resolveYouTubeStreamOnServer(query.videoId, diag);
  } else if (query.allowYoutube && query.videoId) {
    resolved = await resolveYouTubeStreamOnServer(query.videoId, diag);
    if (!resolved) {
      resolved = await resolveSoundCloudOnEdge(query, diag);
    }
  } else {
    resolved = await resolveSoundCloudOnEdge(query, diag);
  }

  if (resolved) {
    // Both the resolver and the pinned playback URL can reuse the same upstream stream.
    STREAM_CACHE.set(cacheKey, resolved);
    STREAM_CACHE.set(resolved.recordingId, resolved);
    while (STREAM_CACHE.size > 250) {
      const firstKey = STREAM_CACHE.keys().next().value;
      if (firstKey) STREAM_CACHE.delete(firstKey);
    }
  }
  return resolved;
}

function invalidateStream(stream: CachedStream): void {
  for (const [key, value] of STREAM_CACHE) {
    if (value.recordingId === stream.recordingId) STREAM_CACHE.delete(key);
  }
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

const ALLOWED_COVER_HOSTS = new Set([
  "yt3.googleusercontent.com",
  "lh3.googleusercontent.com",
  "yt3.ggpht.com",
  "i.ytimg.com",
  "i1.sndcdn.com",
  "i2.sndcdn.com",
  "i3.sndcdn.com",
  "i4.sndcdn.com",
  "a1.sndcdn.com",
  "i.scdn.co",
  "mosaic.scdn.co",
  "lineup-images.scdn.co",
  "image-cdn-ak.spotifycdn.com",
  "image-cdn-fa.spotifycdn.com",
  "pickasso.spotifycdn.com",
  "seed-mix-image.spotifycdn.com",
  "thisis-images.spotifycdn.com",
]);
const COVER_MAX_BYTES = 10 * 1024 * 1024;
const COVER_TIMEOUT_MS = 10_000;

function isAllowedCoverUrl(rawUrl: string): boolean {
  try {
    const parsed = new URL(rawUrl);
    if (parsed.protocol !== "https:") return false;
    const host = parsed.hostname.toLowerCase();
    return (
      ALLOWED_COVER_HOSTS.has(host) ||
      /^(?:yt|lh)\d+\.googleusercontent\.com$/.test(host) ||
      /^(?:i\d*|a\d+)\.sndcdn\.com$/.test(host)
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

  // 0. Allowlisted cover/image proxy for server-only client mode (avoids blocked CDNs)
  if ((method === "GET" || method === "HEAD") && path === "/v1/cover") {
    let targetUrl = ctx.url.searchParams.get("u") ?? "";
    if (!isAllowedCoverUrl(targetUrl)) {
      return errorResponse(400, "Invalid cover URL.", ctx.requestId, "BAD_REQUEST");
    }

    let imgRes: Response | null = null;
    for (let hop = 0; hop < 3; hop++) {
      try {
        imgRes = await fetch(targetUrl, {
          method,
          redirect: "manual",
          headers: {
            "User-Agent": BROWSER_UA,
            Accept: "image/*,*/*;q=0.8",
          },
          signal: AbortSignal.timeout(COVER_TIMEOUT_MS),
        });
      } catch {
        return errorResponse(502, "Upstream cover fetch failed.", ctx.requestId, "UPSTREAM_ERROR");
      }

      if (imgRes.status >= 300 && imgRes.status < 400) {
        const loc = imgRes.headers.get("location");
        if (!loc) {
          return errorResponse(502, "Invalid cover redirect.", ctx.requestId, "UPSTREAM_ERROR");
        }
        let nextUrl: string;
        try {
          nextUrl = new URL(loc, targetUrl).toString();
        } catch {
          return errorResponse(400, "Invalid cover redirect URL.", ctx.requestId, "BAD_REQUEST");
        }
        if (!isAllowedCoverUrl(nextUrl)) {
          return errorResponse(400, "Cover redirect host not allowed.", ctx.requestId, "BAD_REQUEST");
        }
        targetUrl = nextUrl;
        imgRes = null;
        continue;
      }
      break;
    }

    if (!imgRes || !imgRes.ok) {
      const status = imgRes?.status ?? 502;
      return errorResponse(502, `Cover HTTP ${status}`, ctx.requestId, "UPSTREAM_ERROR");
    }

    const contentType = (imgRes.headers.get("content-type") || "").toLowerCase();
    if (!contentType.startsWith("image/")) {
      return errorResponse(502, "Upstream did not return an image.", ctx.requestId, "UPSTREAM_ERROR");
    }
    const clRaw = imgRes.headers.get("content-length");
    if (clRaw) {
      const cl = Number.parseInt(clRaw, 10);
      if (Number.isFinite(cl) && cl > COVER_MAX_BYTES) {
        return errorResponse(413, "Cover image too large.", ctx.requestId, "PAYLOAD_TOO_LARGE");
      }
    }

    const headers = baseHeaders(ctx.requestId);
    headers.set("Content-Type", contentType);
    headers.set("Cache-Control", "public, max-age=604800");
    if (clRaw) headers.set("Content-Length", clRaw);
    const etag = imgRes.headers.get("etag");
    if (etag) headers.set("ETag", etag);
    return new Response(method === "HEAD" ? null : imgRes.body, {
      status: 200,
      headers,
    });
  }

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
    const query = parseStreamQueryParams(ctx.url);
    const { rawVideoId, title, scTrackId, videoId } = query;

    if (!videoId && !scTrackId && !title.trim()) {
      return errorResponse(400, "Missing videoId or title.", ctx.requestId, "BAD_REQUEST");
    }

    const diag: string[] = [];
    const loudnessKey = scTrackId ? `sc:${scTrackId}` : (videoId ?? rawVideoId.trim());
    const [stream, loudnessRow] = await Promise.all([
      resolveStreamForRelay(query, diag),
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
    const params = new URLSearchParams({ videoId: stream.recordingId });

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
        recordingId: stream.recordingId,
        durationMs: stream.durationMs,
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
    const query = parseStreamQueryParams(ctx.url);
    const { title, scTrackId, videoId } = query;

    if (!videoId && !scTrackId && !title.trim()) {
      return errorResponse(400, "Missing videoId or title.", ctx.requestId, "BAD_REQUEST");
    }

    const diag: string[] = [];
    const stream = await resolveStreamForRelay(query, diag);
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
        invalidateStream(stream);
        return errorResponse(502, "Upstream HLS playlist fetch failed.", ctx.requestId, "UPSTREAM_ERROR");
      }
      if (!m3u8Res.ok) {
        invalidateStream(stream);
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

    const upstreamTimeout =
      stream.source === "youtube" ? YT_STREAM_TIMEOUT_MS : SC_STREAM_TIMEOUT_MS;
    const rangeHeader = ctx.request.headers.get("range");
    const fetchUpstream = (target: CachedStream) => {
      const hdrs = new Headers({ "User-Agent": target.userAgent });
      if (rangeHeader) hdrs.set("Range", rangeHeader);
      return fetch(target.url, {
        method,
        headers: hdrs,
        signal: AbortSignal.timeout(upstreamTimeout),
      });
    };

    let activeStream = stream;
    let upstreamRes: Response;
    try {
      upstreamRes = await fetchUpstream(activeStream);
    } catch {
      invalidateStream(activeStream);
      return errorResponse(502, "Upstream audio fetch failed.", ctx.requestId, "UPSTREAM_ERROR");
    }
    if ((upstreamRes.status === 403 || upstreamRes.status === 410) && activeStream.source === "youtube") {
      invalidateStream(activeStream);
      const retryDiag: string[] = [];
      const fresh = await resolveStreamForRelay(query, retryDiag);
      if (fresh) {
        activeStream = fresh;
        try {
          upstreamRes = await fetchUpstream(activeStream);
        } catch {
          invalidateStream(activeStream);
          return errorResponse(502, "Upstream audio fetch failed.", ctx.requestId, "UPSTREAM_ERROR");
        }
      }
    }
    if (!upstreamRes.ok && upstreamRes.status !== 206) {
      invalidateStream(activeStream);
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
      upstreamRes.headers.get("content-type") || activeStream.mimeType,
    );
    headers.set("Accept-Ranges", "bytes");
    headers.set("X-Stream-Source", activeStream.source);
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
