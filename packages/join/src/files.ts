/** Find the recordings in a folder, which may be one that Google Drive or another app keeps in sync. */
import { createHash } from "node:crypto";
import { createReadStream, existsSync, readdirSync, statSync } from "node:fs";
import { basename, dirname, extname, join, resolve } from "node:path";

export interface Found {
  kind: "arec" | "video";
  path: string;
  /** Captions the user keeps beside a video. */
  captions?: string;
}

export interface Search {
  found: Found[];
  /** What was seen but cannot be used, and why. */
  skipped: string[];
}

const VIDEOS = new Set([".mp4", ".m4v", ".mov", ".webm", ".mkv", ".avi", ".3gp"]);
const CAPTIONS = [".vtt", ".srt"];
const UNFINISHED = /\.(crdownload|part|partial|download|tmp)$/i;
const DEPTH = 3;
/** Written into every joined folder, so that one is never joined into the next. */
export const RESULT_FILE = "joined.json";

function look(path: string): Search {
  const extension = extname(path).toLowerCase();
  if (UNFINISHED.test(path) && VIDEOS.has(extname(path.replace(UNFINISHED, "")).toLowerCase())) {
    return { found: [], skipped: [`${basename(path)} is still being downloaded`] };
  }
  if (extension === ".arec") return { found: [{ kind: "arec", path }], skipped: [] };
  if (!VIDEOS.has(extension)) return { found: [], skipped: [] };
  if (statSync(path).size === 0) return { found: [], skipped: [`${basename(path)} is empty, perhaps still syncing`] };
  const stem = path.slice(0, -extension.length);
  const captions = CAPTIONS.map((end) => stem + end).find((file) => existsSync(file));
  return { found: [{ kind: "video", path, ...(captions ? { captions } : {}) }], skipped: [] };
}

function lookInside(folder: string, depth: number): Search {
  if (existsSync(join(folder, RESULT_FILE))) return { found: [], skipped: [] };
  const document = join(folder, "recording.arec");
  if (existsSync(document)) return { found: [{ kind: "arec", path: document }], skipped: [] };
  const all: Search = { found: [], skipped: [] };
  const entries = readdirSync(folder, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name));
  for (const entry of entries) {
    if (entry.name.startsWith(".") || entry.name === "node_modules") continue;
    const path = join(folder, entry.name);
    let part: Search | undefined;
    if (entry.isFile()) part = look(path);
    else if (entry.isDirectory() && depth > 0) part = lookInside(path, depth - 1);
    if (!part) continue;
    all.found.push(...part.found);
    all.skipped.push(...part.skipped);
  }
  return all;
}

export function findRecordings(inputs: readonly string[]): Search {
  const all: Search = { found: [], skipped: [] };
  for (const input of inputs) {
    const path = resolve(input);
    if (!existsSync(path)) throw new Error(`There is no file or folder at ${input}`);
    const part = statSync(path).isDirectory() ? lookInside(path, DEPTH) : look(path);
    if (statSync(path).isFile() && part.found.length + part.skipped.length === 0) {
      throw new Error(`${input} is not a video or an .arec file`);
    }
    all.found.push(...part.found);
    all.skipped.push(...part.skipped);
  }
  return all;
}

export async function digest(path: string): Promise<string> {
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(path)) hash.update(chunk as Buffer);
  return hash.digest("hex");
}

/** A folder made by Clipy keeps a copy of its video. */
function videoOf(found: Found): string | undefined {
  if (found.kind === "video") return found.path;
  const copy = join(dirname(found.path), "recording.mp4");
  return existsSync(copy) ? copy : undefined;
}

export interface Unique extends Found {
  /** The same video as a plain file, whose name and dates say more than the copy's. */
  original?: string;
}

/**
 * Sync apps leave copies such as `clip (1).mp4`, and a video can sit beside the
 * AREC made from it. Only files of equal size are read in full to compare them.
 */
export async function withoutCopies(all: readonly Found[]): Promise<{ kept: Unique[]; copies: string[] }> {
  const sizes = new Map<number, number>();
  const sized = all.map((found) => {
    const video = videoOf(found);
    const size = video ? statSync(video).size : -1;
    sizes.set(size, (sizes.get(size) ?? 0) + 1);
    return { found, video, size };
  });
  const kept: Unique[] = [];
  const copies: string[] = [];
  const byDigest = new Map<string, Unique>();
  // Documents first: they hold more than the video they were made from.
  // Among equal videos, `clip.mp4` is the original of `clip (1).mp4`.
  const order = sized.sort(
    (a, b) => a.found.kind.localeCompare(b.found.kind) || basename(a.found.path).length - basename(b.found.path).length,
  );
  for (const { found, video, size } of order) {
    const key = video && (sizes.get(size) ?? 0) > 1 ? await digest(video) : undefined;
    const same = key ? byDigest.get(key) : undefined;
    if (same) {
      if (same.kind === "arec" && found.kind === "video") same.original ??= found.path;
      else same.captions ??= found.captions;
      if (same.original !== found.path) copies.push(basename(found.kind === "arec" ? dirname(found.path) : found.path));
      continue;
    }
    const unique: Unique = { ...found };
    kept.push(unique);
    if (key) byDigest.set(key, unique);
  }
  return { kept, copies };
}
