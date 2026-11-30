import { getAuthSession, getValidAccessToken } from "@/shared/api/auth-session";
import { getApiBaseUrl } from "@/shared/api/baseUrl";

const TARGET_LUFS = -14.0;
const RANGE_CHUNK_BYTES = 96 * 1024;
const FALLBACK_HEAD_BYTES = 256 * 1024;

let sharedDecodeCtx: AudioContext | null = null;

function getDecodeContext(): AudioContext | null {
  if (typeof window === "undefined") return null;
  if (!sharedDecodeCtx) {
    const AudioCtx = window.AudioContext || (window as any).webkitAudioContext;
    if (!AudioCtx) return null;
    sharedDecodeCtx = new AudioCtx();
  }
  return sharedDecodeCtx;
}

function measureBufferLoudnessDb(buffer: AudioBuffer): number | undefined {
  const channels = buffer.numberOfChannels;
  const length = buffer.length;
  if (channels <= 0 || length < buffer.sampleRate * 0.4) return undefined;

  const blockFrames = Math.max(1, Math.floor(buffer.sampleRate * 0.4));
  const stepFrames = Math.max(1, Math.floor(blockFrames / 4));
  const channelData = Array.from({ length: channels }, (_, i) => buffer.getChannelData(i));
  const blockEnergies: number[] = [];

  for (let start = 0; start + blockFrames <= length; start += stepFrames) {
    let sumSq = 0;
    for (let ch = 0; ch < channels; ch++) {
      const data = channelData[ch]!;
      for (let i = start; i < start + blockFrames; i++) {
        const s = data[i]!;
        sumSq += s * s;
      }
    }
    blockEnergies.push(sumSq / blockFrames);
  }

  if (blockEnergies.length === 0) return undefined;
  const absGate = Math.pow(10, (-70 + 0.691) / 10);
  const absBlocks = blockEnergies.filter((e) => e > absGate);
  if (absBlocks.length === 0) return undefined;

  const ungatedMean = absBlocks.reduce((a, b) => a + b, 0) / absBlocks.length;
  const ungatedLufs = -0.691 + 10 * Math.log10(ungatedMean);
  const relGate = Math.pow(10, (ungatedLufs - 10 + 0.691) / 10);
  const relBlocks = absBlocks.filter((e) => e > relGate);
  if (relBlocks.length === 0) return undefined;

  const relMean = relBlocks.reduce((a, b) => a + b, 0) / relBlocks.length;
  const lufs = -0.691 + 10 * Math.log10(relMean);
  if (!Number.isFinite(lufs)) return undefined;
  return Math.max(-24, Math.min(18, lufs - TARGET_LUFS));
}

async function decodeSliceLoudness(ctx: AudioContext, buf: ArrayBuffer): Promise<number | undefined> {
  try {
    const audioBuf = await ctx.decodeAudioData(buf.slice(0));
    return measureBufferLoudnessDb(audioBuf);
  } catch {
    return undefined;
  }
}

export async function sampleTrackLoudnessDb(
  url: string,
  blob?: Blob,
  signal?: AbortSignal,
): Promise<number | undefined> {
  const ctx = getDecodeContext();
  if (!ctx) return undefined;

  if (blob) {
    if (blob.size > 20 * 1024 * 1024) return undefined;
    const ab = await blob.arrayBuffer();
    if (signal?.aborted) return undefined;
    return decodeSliceLoudness(ctx, ab);
  }

  if (!url.startsWith("http")) return undefined;

  try {
    const head = await fetch(url, { method: "HEAD", signal });
    const total = Number(head.headers.get("content-length") || "0");
    const acceptRanges = head.headers.get("accept-ranges") || "";
    const supportsRange = acceptRanges.toLowerCase().includes("bytes");

    const results: number[] = [];
    if (supportsRange && Number.isFinite(total) && total > 320_000) {
      const offsets = [Math.floor(total * 0.28), Math.floor(total * 0.52), Math.floor(total * 0.76)];
      await Promise.all(
        offsets.map(async (offset) => {
          const end = Math.min(total - 1, offset + RANGE_CHUNK_BYTES - 1);
          const res = await fetch(url, { headers: { Range: `bytes=${offset}-${end}` }, signal });
          if (!res.ok) return;
          const db = await decodeSliceLoudness(ctx, await res.arrayBuffer());
          if (db !== undefined) results.push(db);
        }),
      );
    }

    if (results.length === 0) {
      const headers = supportsRange ? { Range: `bytes=0-${FALLBACK_HEAD_BYTES - 1}` } : undefined;
      const res = await fetch(url, { headers, signal });
      if (!res.ok) return undefined;
      const db = await decodeSliceLoudness(ctx, await res.arrayBuffer());
      if (db !== undefined) results.push(db);
    }

    if (results.length === 0) return undefined;
    return results.reduce((a, b) => a + b, 0) / results.length;
  } catch {
    return undefined;
  }
}

export async function reportTrackLoudness(trackId: string, loudnessDb: number): Promise<void> {
  if (!trackId || trackId.startsWith("local:") || !Number.isFinite(loudnessDb)) return;
  if (!getAuthSession()?.accessToken) return;
  try {
    const token = await getValidAccessToken();
    if (!token) return;
    await fetch(`${getApiBaseUrl()}/v1/stream/loudness`, {
      method: "POST",
      headers: {
        authorization: `Bearer ${token}`,
        "content-type": "application/json",
      },
      body: JSON.stringify({ trackId, loudnessDb }),
    });
  } catch {
    // non-critical cache write
  }
}
