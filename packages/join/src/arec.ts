/**
 * Read a recording that is already an AREC: made by Clipy's command line, its
 * desktop app, its importer or any other tool that follows the format.
 * Reading is lenient, as the format asks. Whatever is missing is left out.
 */
import { existsSync, readFileSync, realpathSync } from "node:fs";
import { basename, dirname, isAbsolute, join, relative, sep } from "node:path";
import { timeInName } from "./when.js";
import type { Moment, Recording, Said } from "./types.js";

type Json = Record<string, unknown>;

const isObject = (value: unknown): value is Json => typeof value === "object" && value !== null && !Array.isArray(value);
const finite = (value: unknown): number | undefined =>
  typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : undefined;
const text = (value: unknown): string | undefined => (typeof value === "string" && value.trim() ? value.trim() : undefined);

function readJson(path: string): unknown {
  try {
    return JSON.parse(readFileSync(path, "utf8"));
  } catch {
    return undefined;
  }
}

/**
 * A synced folder can hold files other people made, so a picture path that
 * leads out of the recording's own folder is refused.
 */
export function insideFolder(folder: string, path: string): boolean {
  if (isAbsolute(path) || !existsSync(join(folder, path))) return false;
  const inner = relative(realpathSync(folder), realpathSync(join(folder, path)));
  return inner !== "" && inner !== ".." && !inner.startsWith(`..${sep}`) && !isAbsolute(inner);
}

/** The document's level-two sections, by heading in lower case. */
export function sections(document: string): Map<string, string> {
  const found = new Map<string, string>();
  let heading: string | undefined;
  let fenced = false;
  for (const line of document.replace(/\r\n?/g, "\n").split("\n")) {
    if (/^\s*```/.test(line)) fenced = !fenced;
    const start = fenced ? null : /^##\s+(.*?)\s*#*\s*$/.exec(line);
    if (start) {
      heading = start[1].toLowerCase();
      found.set(heading, "");
    } else if (heading !== undefined) {
      found.set(heading, `${found.get(heading)}${line}\n`);
    }
  }
  return found;
}

/** `00:06`, `1:02:03` or `00:00:01.250`, in milliseconds. */
function fromClock(clock: string): number {
  return Math.round(clock.split(":").reduce((total, part) => total * 60 + Number(part), 0) * 1000);
}

const CLOCK = String.raw`\d+(?::\d{2}){1,2}(?:\.\d+)?`;

/** Transcript lines as Clipy and the format's examples write them. */
export function saidInText(section: string): Said[] {
  const line = new RegExp(String.raw`^(?:>\s*)?\[(${CLOCK})\]\s*(?:\((\d+) to (\d+) ms\)\s*)?(.+)$`);
  const said: Said[] = [];
  for (const raw of section.split("\n")) {
    const match = line.exec(raw.trim());
    if (!match) continue;
    const startMs = match[2] ? Number(match[2]) : fromClock(match[1]);
    said.push({ startMs, endMs: match[3] ? Number(match[3]) : startMs, text: match[4] });
  }
  return said;
}

function readSaid(folder: string, section: string): Said[] {
  const file = readJson(join(folder, "transcript.json"));
  const segments = isObject(file) ? file.segments : file;
  if (!Array.isArray(segments)) return saidInText(section);
  return segments.filter(isObject).flatMap((segment) => {
    const startMs = finite(segment.startMs ?? segment.start_ms);
    const words = text(segment.text);
    if (startMs === undefined || !words) return [];
    return [{ startMs, endMs: Math.max(startMs, finite(segment.endMs ?? segment.end_ms) ?? startMs), text: words }];
  });
}

function readMoments(folder: string, section: string, manifest: unknown): Moment[] {
  const usable = (value: unknown, prefix = ""): string | undefined => {
    const path = text(value);
    if (!path) return undefined;
    if (/^https:\/\/\S+$/i.test(path)) return path;
    return insideFolder(folder, prefix + path) ? prefix + path : undefined;
  };
  const block = /```json\s*\n([\s\S]*?)\n\s*```/.exec(section);
  let listed: unknown;
  try {
    listed = block ? JSON.parse(block[1]) : undefined;
  } catch {
    listed = undefined;
  }
  if (Array.isArray(listed)) {
    return listed.filter(isObject).flatMap((entry) => {
      const tMs = finite(entry.t_ms);
      if (tMs === undefined) return [];
      const [x, y] = [finite(entry.x), finite(entry.y)];
      return [
        {
          tMs,
          caption: text(entry.caption) ?? "Moment",
          frame: usable(entry.frame_url),
          crop: usable(entry.crop_url),
          source: text(entry.source),
          overview: entry.overview === true,
          ...(x !== undefined && y !== undefined && x <= 1 && y <= 1 ? { x, y } : {}),
        },
      ];
    });
  }
  // Clipy's importer keeps its pictures in the manifest instead.
  const frames = isObject(manifest) && Array.isArray(manifest.frames) ? manifest.frames : [];
  return frames.filter(isObject).flatMap((frame) => {
    const tMs = finite(frame.timestampMs);
    const picture = usable(frame.file, "frames/");
    if (tMs === undefined || !picture) return [];
    return [{ tMs, caption: text(frame.caption) ?? "Picture", frame: picture, overview: true }];
  });
}

/** Lines that are the same in every Clipy document, and are said once for the whole joined file. */
const USUAL_GAPS = [
  /^No general visual analysis/i,
  /^Interaction sidecar absent/i,
  /^Spoken references were not selected/i,
  /^No pointer, click or browser evidence/i,
  /^Frames are samples of the video/i,
  /^No known capture gaps/i,
];

function readGaps(section: string): string[] {
  return section
    .split("\n")
    .map((line) => /^\s*[-*]\s+(.*)$/.exec(line)?.[1].trim() ?? "")
    .filter((line) => line && !USUAL_GAPS.some((usual) => usual.test(line)));
}

const PLAIN_TITLE = /^(screen recording|local recording|untitled.*|.*\.(mp4|m4v|mov|webm|mkv|avi|3gp))$/i;

/** `path` is the `.arec` file itself. */
export function readArec(path: string): Recording {
  const folder = dirname(path);
  const document = readFileSync(path, "utf8");
  const parts = sections(document);
  const section = (word: string) => [...parts].find(([heading]) => heading.includes(word))?.[1] ?? "";
  const about = section("metadata");
  const metadata = readJson(join(folder, "metadata.json"));
  const manifest = readJson(join(folder, "manifest.json"));
  const facts: Json = isObject(metadata) ? metadata : isObject(manifest) ? manifest : {};

  const transcript = readSaid(folder, section("transcript"));
  const moments = readMoments(folder, section("key moments"), manifest);
  const stated = /^- Duration:\s*(?:(\d+) ms|(\d[\d:.]*))/im.exec(about);
  const durationMs =
    finite(facts.duration_ms ?? facts.durationMs) ??
    (stated ? (stated[1] ? Number(stated[1]) : fromClock(stated[2])) : undefined) ??
    Math.max(0, ...transcript.map((said) => said.endMs), ...moments.map((moment) => moment.tMs));

  const name = basename(path) === "recording.arec" ? basename(folder) : basename(path);
  const title = /^#\s+(.+)$/m.exec(document)?.[1].trim() ?? "";
  const video = ["recording.mp4", "video.mp4", "video.webm", "video.mov", "video.mkv"].find((file) => insideFolder(folder, file));
  const status = /^- (?:Status|Processing):\s*(.+)$/im.exec(about)?.[1] ?? "Complete";
  const complete = /^(complete|ready)/i.test(status);
  return {
    title: !title || PLAIN_TITLE.test(title) ? name.replace(/\.arec$/, "") : title,
    origin: name,
    folder,
    arecPath: path,
    ...(video ? { videoPath: join(folder, video) } : {}),
    ...startedAt(facts, about, name, durationMs),
    durationMs,
    transcript,
    moments,
    gaps: [...(complete ? [] : [`This recording says it is not finished: ${status}`]), ...readGaps(section("capture gaps"))],
    complete,
  };
}

function startedAt(facts: Json, about: string, name: string, durationMs: number): Pick<Recording, "startedAt" | "clock"> {
  const written = new Date(text(facts.createdAt) ?? finite(facts.createdAtMs) ?? /^- Created:\s*(\S+)/im.exec(about)?.[1] ?? NaN);
  const origin = isObject(facts.origin) ? facts.origin.kind : undefined;
  const imported = (origin !== undefined && origin !== "capture") || facts.compiler !== undefined && isObject(facts.source);
  const named = timeInName(name) ?? undefined;
  if (named) return { startedAt: named, clock: "name" };
  if (Number.isNaN(written.getTime())) return { startedAt: new Date(NaN), clock: "unknown" };
  // An import is dated by when it was imported, which says nothing about when it was recorded.
  if (imported) return { startedAt: written, clock: "unknown" };
  // Clipy's command line writes this once recording has stopped.
  const ended = facts.edition === "clipy-cli";
  return { startedAt: new Date(written.getTime() - (ended ? durationMs : 0)), clock: "recorder" };
}
