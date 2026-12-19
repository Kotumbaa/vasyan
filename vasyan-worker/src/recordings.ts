import type { SearchResult } from "./types";

const VARIANT_MARKERS = [
  "slowed",
  "reverb",
  "nightcore",
  "sped up",
  "speed up",
  "speedup",
  "remix",
  "cover",
  "karaoke",
  "instrumental",
  "live",
  "acoustic",
  "8d",
  "mashup",
  "bootleg",
  "pitched",
  "edit",
  "flip",
];

function normalizeSearchText(text: string): string {
  return text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s]+/gu, " ")
    .replace(/\s+/g, " ")
    .trim();
}

export function detectTrackVariantTags(title: string, artists = ""): string {
  const combined = normalizeSearchText(`${title} ${artists}`);
  const padded = ` ${combined} `;
  const matched: string[] = [];
  for (const marker of VARIANT_MARKERS) {
    if (padded.includes(` ${marker} `)) {
      matched.push(marker);
    }
  }
  return matched.sort().join("|");
}

function trackDedupeKey(item: Extract<SearchResult, { type: "track" }>): string {
  const normTitle = normalizeSearchText(item.title);
  const normArtist = normalizeSearchText(item.artists.map((a) => a.name).join(" "));
  const variants = detectTrackVariantTags(item.title, normArtist);
  return `${normTitle}||${normArtist}||${variants}`;
}

export function dedupeResults(items: SearchResult[]): SearchResult[] {
  const seenIds = new Set<string>();
  const seenTracks = new Map<string, number[]>();
  const undated = new Map<string, number>();
  const out: SearchResult[] = [];
  for (const item of items) {
    const idKey = `${item.type}:${item.id}`;
    if (seenIds.has(idKey)) continue;

    if (item.type === "track") {
      const tKey = trackDedupeKey(item);
      const durations = seenTracks.get(tKey);
      const dur = item.durationMs || 0;
      // An unknown duration must not hide every later version of this recording.
      if (dur <= 0) {
        if (durations || undated.has(tKey)) continue;
        undated.set(tKey, out.length);
      } else {
        if (durations?.some((d) => Math.abs(d - dur) <= 12_000)) continue;
        if (durations) durations.push(dur);
        else seenTracks.set(tKey, [dur]);
        const slot = undated.get(tKey);
        if (slot !== undefined) {
          out[slot] = item;
          undated.delete(tKey);
          seenIds.add(idKey);
          continue;
        }
      }
    }

    seenIds.add(idKey);
    out.push(item);
  }
  return out;
}

function tokenizeQuery(text: string): string[] {
  return normalizeSearchText(text)
    .split(" ")
    .filter((t) => t.length >= 2 || /^\d+$/.test(t));
}

function scoreSearchItem(item: SearchResult, query: string): number {
  const normQ = normalizeSearchText(query);
  const qTokens = tokenizeQuery(query);
  if (item.type !== "track") {
    const label = normalizeSearchText(item.type === "artist" ? item.name : item.title);
    let score = 0;
    if (label === normQ) score += 60;
    else if (label.includes(normQ)) score += 30;
    return score;
  }

  const title = item.title;
  const artists = item.artists.map((a) => a.name).join(" ");
  const normTitle = normalizeSearchText(title);
  const normArtists = normalizeSearchText(artists);
  const combined = `${normTitle} ${normArtists}`;
  const paddedQ = ` ${normQ} `;
  const paddedTitle = ` ${normTitle} `;
  let score = 0;

  // Prefer matches containing all query tokens (artist + title).
  if (qTokens.length > 0) {
    let matched = 0;
    for (const token of qTokens) {
      if (combined.includes(token)) {
        matched++;
      }
    }
    score += Math.round((matched / qTokens.length) * 60);
    if (matched === qTokens.length) score += 20;
    if (matched === 0) score -= 30;
  }

  if (normTitle === normQ) score += 30;
  else if (normTitle && normQ.includes(normTitle)) score += 12;

  if (normArtists && normQ.includes(normArtists)) score += 18;

  // Penalize unwanted variants (cover/remix/slowed/live/etc.) unless asked for as standalone words.
  for (const marker of VARIANT_MARKERS) {
    const inTrack = paddedTitle.includes(` ${marker} `);
    const inQuery = paddedQ.includes(` ${marker} `);
    if (inTrack && inQuery) score += 15;
    if (inTrack && !inQuery) {
      score -= 45;
    }
  }

  // Slight preference for native YouTube Music/Spotify catalog entries on exact ties.
  if (item.id.startsWith("sc:")) score -= 2;
  return score;
}

export function rankMergedResults(items: SearchResult[], query: string): SearchResult[] {
  const nonTracks: SearchResult[] = [];
  const tracks: { item: SearchResult; score: number; idx: number }[] = [];
  items.forEach((item, idx) => {
    if (item.type === "track") {
      tracks.push({ item, score: scoreSearchItem(item, query), idx });
    } else {
      nonTracks.push(item);
    }
  });
  tracks.sort((a, b) => (b.score !== a.score ? b.score - a.score : a.idx - b.idx));
  return [...nonTracks, ...tracks.map((t) => t.item)];
}
