/** The few things asked of ffmpeg. It is run as a separate program. */
import { spawn } from "node:child_process";
import { statSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import type { Readable } from "node:stream";

const FFMPEG = process.env.CLIPY_FFMPEG ?? "ffmpeg";
const FFPROBE = process.env.CLIPY_FFMPEG
  ? join(dirname(process.env.CLIPY_FFMPEG), basename(process.env.CLIPY_FFMPEG).replace("ffmpeg", "ffprobe"))
  : "ffprobe";

async function run(program: string, args: string[], read?: (out: Readable) => Promise<void>): Promise<string> {
  const child = spawn(program, args, { stdio: ["ignore", "pipe", "pipe"] });
  let errors = "";
  child.stderr.setEncoding("utf8").on("data", (chunk: string) => (errors = (errors + chunk).slice(-4000)));
  const ended = new Promise<number | null>((done, fail) => {
    child.on("error", (error: NodeJS.ErrnoException) =>
      fail(error.code === "ENOENT" ? new Error(`${program} was not found. Install ffmpeg and try again.`) : error),
    );
    child.on("close", done);
  });
  let output = "";
  const reading = read
    ? read(child.stdout)
    : (async () => {
        for await (const chunk of child.stdout.setEncoding("utf8")) output += chunk;
      })();
  const [code] = await Promise.all([ended, reading]);
  if (code !== 0) throw new Error(errors.trim().split("\n").pop() || `${program} stopped with code ${code}`);
  return output;
}

export interface Video {
  path: string;
  durationMs: number;
  /** As shown, after any rotation. */
  width: number;
  height: number;
  hasSound: boolean;
  creationTime?: Date;
  /** The phone's model, when it says. */
  device?: string;
  modified: Date;
}

interface Probe {
  format?: { duration?: string; tags?: Record<string, string> };
  streams?: {
    codec_type?: string;
    width?: number;
    height?: number;
    side_data_list?: { rotation?: number }[];
    disposition?: { attached_pic?: number };
  }[];
}

export async function openVideo(path: string): Promise<Video> {
  const probe = JSON.parse(
    await run(FFPROBE, ["-v", "error", "-of", "json", "-show_format", "-show_streams", path]),
  ) as Probe;
  const picture = probe.streams?.find((stream) => stream.codec_type === "video" && !stream.disposition?.attached_pic);
  if (!picture?.width || !picture.height) throw new Error("it has no picture");
  let seconds = Number(probe.format?.duration);
  if (!Number.isFinite(seconds)) seconds = await lastTime(path);
  const turn = picture.side_data_list?.find((data) => data.rotation !== undefined)?.rotation ?? 0;
  const sideways = Math.round(Math.abs(turn) / 90) % 2 === 1;
  const tags = probe.format?.tags ?? {};
  const created = new Date(tags["com.apple.quicktime.creationdate"]?.replace(/([+-]\d\d)(\d\d)$/, "$1:$2") ?? tags.creation_time ?? NaN);
  const device = tags["com.apple.quicktime.model"] ?? tags["com.android.model"];
  return {
    path,
    durationMs: Math.round(seconds * 1000),
    width: sideways ? picture.height : picture.width,
    height: sideways ? picture.width : picture.height,
    hasSound: probe.streams?.some((stream) => stream.codec_type === "audio") ?? false,
    ...(Number.isNaN(created.getTime()) ? {} : { creationTime: created }),
    ...(device ? { device } : {}),
    modified: statSync(path).mtime,
  };
}

/** Browser recordings do not store their length. */
async function lastTime(path: string): Promise<number> {
  const times = await run(FFPROBE, ["-v", "error", "-select_streams", "v:0", "-show_entries", "packet=pts_time", "-of", "csv=p=0", path]);
  const last = Math.max(0, ...times.trim().split("\n").slice(-50).map(Number.parseFloat).filter(Number.isFinite));
  if (last === 0) throw new Error("it does not say how long it is");
  return last;
}

export interface Gray {
  width: number;
  height: number;
  pixels: Uint8Array;
}

/** Hand over small gray copies of the screen, `perSecond` times a second. */
export async function watch(video: Video, perSecond: number, longestSide: number, see: (frame: Gray) => void): Promise<void> {
  const shrink = Math.min(1, longestSide / Math.max(video.width, video.height));
  const width = Math.max(16, Math.round(video.width * shrink));
  const height = Math.max(16, Math.round(video.height * shrink));
  const size = width * height;
  let waiting = Buffer.alloc(size);
  let filled = 0;
  const args = ["-v", "error", "-i", video.path, "-map", "0:v:0", "-vf"];
  args.push(`fps=${perSecond}:start_time=0,scale=${width}:${height}:flags=area,format=gray`, "-f", "rawvideo", "-");
  await run(FFMPEG, args, async (out) => {
    for await (const chunk of out as AsyncIterable<Buffer>) {
      for (let at = 0; at < chunk.length; ) {
        const taken = chunk.copy(waiting, filled, at);
        filled += taken;
        at += taken;
        if (filled < size) continue;
        see({ width, height, pixels: waiting });
        waiting = Buffer.alloc(size);
        filled = 0;
      }
    }
  });
}

export interface Area {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Save one picture, or part of one, no larger than `longestSide`. */
export async function savePicture(video: Video, atMs: number, target: string, longestSide: number, area?: Area): Promise<void> {
  const cut = area ? `crop=${area.width}:${area.height}:${area.left}:${area.top},` : "";
  const fit = `scale='if(gte(iw,ih),min(${longestSide},iw),-2)':'if(gte(iw,ih),-2,min(${longestSide},ih))'`;
  // The last picture comes a little before the end of the file.
  for (const back of [0, 200, 1000]) {
    const at = Math.max(0, atMs - back) / 1000;
    await run(FFMPEG, ["-v", "error", "-y", "-ss", at.toFixed(3), "-i", video.path, "-map", "0:v:0", "-frames:v", "1", "-vf", cut + fit, "-q:v", "3", target]);
    if (statSync(target, { throwIfNoEntry: false })?.size) return;
  }
  throw new Error(`no picture at ${atMs} ms`);
}
