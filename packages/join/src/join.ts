import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, realpathSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, extname, isAbsolute, join, relative, resolve } from "node:path";
import { readArec } from "./arec.js";
import { ClipyMissing, type Importer } from "./clipy.js";
import { findRecordings, RESULT_FILE, withoutCopies, type Unique } from "./files.js";
import { openVideo, type Video } from "./media.js";
import { needsPictures, pictureChanges, type Pictured } from "./pictures.js";
import { momentsJson, offsets, renderJoined } from "./render.js";
import { count } from "./text.js";
import type { Recording } from "./types.js";
import { startOf } from "./when.js";

export interface JoinOptions {
  /** Folders to look in, videos, or `.arec` files. */
  inputs: string[];
  output: string;
  title: string;
  importer: Importer;
  /** Keep the order of `inputs` instead of ordering by time. */
  keepOrder?: boolean;
  say?: (line: string) => void;
}

export interface JoinResult {
  document: string;
  recordings: Recording[];
  problems: string[];
}

const reason = (error: unknown) => (error instanceof Error ? error.message : String(error));

function timed(video: Video): Pick<Recording, "startedAt" | "clock"> {
  return startOf({
    fileName: basename(video.path),
    modified: video.modified,
    durationMs: video.durationMs,
    ...(video.creationTime ? { creationTime: video.creationTime } : {}),
  });
}

async function fromVideo(found: Unique, importer: Importer): Promise<{ recording: Recording; video: Video }> {
  const size = statSync(found.path).size;
  const video = await openVideo(found.path);
  const name = basename(found.path);
  let heard: Recording | undefined;
  let gaps = ["It has no sound, so there is no transcript."];
  if (video.hasSound || found.captions) {
    try {
      heard = await importer(found.path, found.captions);
      gaps = heard.gaps;
    } catch (error) {
      if (error instanceof ClipyMissing) throw error;
      // Pictures alone are still worth having.
      gaps = [`Its speech could not be turned into text (${reason(error)}). That does not mean nothing was said. Join again to retry.`];
    }
  }
  if (statSync(found.path).size !== size) throw new Error("it changed while it was being read");
  const recording: Recording = {
    title: video.device ?? name.slice(0, -extname(name).length),
    origin: name,
    folder: heard?.folder ?? dirname(found.path),
    videoPath: found.path,
    ...timed(video),
    durationMs: video.durationMs,
    transcript: heard?.transcript ?? [],
    moments: heard?.moments ?? [],
    gaps,
    complete: heard ? heard.complete : !video.hasSound && !found.captions,
  };
  return { recording, video };
}

async function fromArec(found: Unique): Promise<{ recording: Recording; video?: Video }> {
  const recording = readArec(found.path);
  const path = found.original ?? recording.videoPath;
  if (!path) return { recording };
  try {
    const video = await openVideo(path);
    // The original's own name and dates beat the date it was imported.
    const better = found.original || (recording.clock === "unknown" && video.creationTime);
    return { recording: better ? { ...recording, ...timed(video) } : recording, video };
  } catch {
    return { recording };
  }
}

/** Copy what the document refers to into the result, and point it there. */
function bring(recording: Recording, folder: string, prefix: string): { recording: Recording; original?: string } {
  const copy = (path: string | undefined): string | undefined => {
    if (!path || /^https:/i.test(path)) return path;
    const target = join(folder, path);
    if (!existsSync(target)) {
      mkdirSync(dirname(target), { recursive: true });
      copyFileSync(join(recording.folder, path), target);
    }
    return `${prefix}/${path}`.split("/").map(encodeURIComponent).join("/");
  };
  const moments = recording.moments.map(({ frame, crop, ...rest }) => {
    const [whole, close] = [copy(frame), copy(crop)];
    return { ...rest, ...(whole ? { frame: whole } : {}), ...(close ? { crop: close } : {}) };
  });
  if (!recording.arecPath) return { recording: { ...recording, moments } };
  copyFileSync(recording.arecPath, join(folder, "recording.arec"));
  for (const beside of ["transcript.json", "metadata.json", "manifest.json", "recording.cursor.json"]) {
    const path = join(recording.folder, beside);
    if (existsSync(path)) copyFileSync(path, join(folder, beside));
  }
  return { recording: { ...recording, moments }, original: `${prefix}/recording.arec` };
}

const RESULT = new Set(["recording.arec", "recording.md", "transcript.json", "moments.json", "recordings", RESULT_FILE]);

/** An earlier result is replaced, so be certain that it is one and holds nothing of the user's. */
function checkOutput(output: string, inputs: readonly string[]): void {
  const holds = (folder: string, path: string) => !relative(folder, path).startsWith("..") && !isAbsolute(relative(folder, path));
  if (inputs.some((input) => holds(real(output), real(resolve(input))))) {
    throw new Error(`The result cannot go to ${output}, because the recordings are there. Choose another place with --output.`);
  }
  if (!existsSync(output)) return;
  const entries = statSync(output).isDirectory() ? readdirSync(output) : undefined;
  if (entries?.length === 0) return;
  if (!entries?.includes(RESULT_FILE)) {
    throw new Error(`${output} already exists and was not made by arec-join. Choose another place with --output.`);
  }
  const extra = entries.filter((entry) => !RESULT.has(entry) && entry !== ".DS_Store" && entry !== "desktop.ini");
  if (extra.length) throw new Error(`${output} also holds ${extra.join(", ")}, which would be lost. Move it, or choose another place with --output.`);
}

function real(path: string): string {
  return existsSync(path) ? realpathSync(path) : path;
}

export async function joinRecordings(options: JoinOptions): Promise<JoinResult> {
  const say = options.say ?? (() => undefined);
  const output = resolve(options.output);
  checkOutput(output, options.inputs);
  const { found, skipped } = findRecordings(options.inputs);
  const { kept, copies } = await withoutCopies(found);
  for (const copy of copies) say(`Leaving out ${copy}: it is a copy of another recording`);
  const problems = skipped.map((line) => `Not included: ${line}.`);

  const read: { recording: Recording; video?: Video; at: number }[] = [];
  for (const [index, one] of kept.entries()) {
    const name = one.path.endsWith("recording.arec") ? basename(dirname(one.path)) : basename(one.path);
    say(`Reading ${name} (${index + 1} of ${kept.length})`);
    try {
      const part = one.kind === "video" ? await fromVideo(one, options.importer) : await fromArec(one);
      read.push({ ...part, at: found.findIndex((other) => other.path === one.path) });
    } catch (error) {
      if (error instanceof ClipyMissing) throw error;
      problems.push(`Not included: ${name} could not be read, perhaps because it is still syncing (${reason(error).replaceAll(one.path, name)}).`);
    }
  }
  if (read.length === 0) throw new Error(["No recording could be read.", ...problems].join("\n"));
  const time = ({ recording }: { recording: Recording }) => {
    const at = recording.startedAt.getTime();
    return Number.isNaN(at) ? Infinity : at;
  };
  read.sort((a, b) => (options.keepOrder ? 0 : Math.sign(time(a) - time(b)) || 0) || a.at - b.at);

  mkdirSync(dirname(output), { recursive: true });
  const work = mkdtempSync(`${output}.making-`);
  try {
    const recordings: Recording[] = [];
    const originals: (string | undefined)[] = [];
    for (const [index, { recording, video }] of read.entries()) {
      const prefix = `recordings/${index + 1}`;
      const folder = join(work, prefix);
      mkdirSync(folder, { recursive: true });
      let ready = recording;
      if (video && needsPictures(recording.moments)) {
        say(`Choosing pictures from ${recording.origin}`);
        const pictured: Pictured = await pictureChanges(video, folder).catch((error: unknown) => ({
          moments: recording.moments.filter((moment) => moment.overview),
          gaps: [`Pictures of what changed could not be made (${reason(error)}).`],
        }));
        // Moments without a picture, such as notes, are still worth keeping.
        const others = recording.moments.filter((moment) => !moment.overview);
        const moments = [...pictured.moments, ...others].sort((a, b) => a.tMs - b.tMs);
        ready = { ...recording, moments, gaps: [...recording.gaps, ...pictured.gaps] };
        if (pictured.readMs !== undefined) {
          // The file still claims its full length, but the rest is not there.
          const heardMs = Math.max(0, ...recording.transcript.map((said) => said.endMs));
          ready = { ...ready, durationMs: Math.max(pictured.readMs, heardMs), complete: false };
        }
      }
      const brought = bring(ready, folder, prefix);
      recordings.push(brought.recording);
      originals.push(brought.original);
    }
    const starts = offsets(recordings);
    const document = renderJoined({ title: options.title, recordings, problems, originals });
    writeFileSync(join(work, "recording.arec"), document);
    writeFileSync(join(work, "moments.json"), `${momentsJson(recordings)}\n`);
    // Some assistants take only file types they know. The format allows this copy.
    writeFileSync(join(work, "recording.md"), document);
    const segments = recordings.flatMap((recording, index) =>
      recording.transcript.map((said) => ({
        startMs: said.startMs + starts[index],
        endMs: said.endMs + starts[index],
        text: said.text,
        recording: index + 1,
      })),
    );
    writeFileSync(join(work, "transcript.json"), `${JSON.stringify({ segments }, null, 2)}\n`);
    const about = recordings.map((recording, index) => ({
      title: recording.title,
      origin: recording.origin,
      startedAt: Number.isNaN(recording.startedAt.getTime()) ? null : recording.startedAt.toISOString(),
      clock: recording.clock,
      startsAtMs: starts[index],
      durationMs: recording.durationMs,
    }));
    writeFileSync(join(work, RESULT_FILE), `${JSON.stringify({ version: 1, recordings: about, problems }, null, 2)}\n`);
    rmSync(output, { recursive: true, force: true });
    renameSync(work, output);
    say(`Joined ${count(recordings.length, "recording")}`);
    return { document: join(output, "recording.arec"), recordings, problems };
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}
