import { spawnSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { clipyImporter, ClipyMissing, type Importer } from "../src/clipy.js";
import { joinRecordings } from "../src/join.js";

const FIXTURES = join(dirname(fileURLToPath(import.meta.url)), "fixtures");
const FFMPEG = process.env.CLIPY_FFMPEG ?? "ffmpeg";
const hasFfmpeg = spawnSync(FFMPEG, ["-version"]).status === 0;

/** Plain, then a message in the lower right for two seconds, then plain. */
function makeVideo(path: string, created: string, sound = false, size = "640x400"): void {
  const message = "drawbox=x=iw*0.7:y=ih*0.85:w=iw*0.25:h=ih*0.1:color=black:t=fill:enable='between(t,2,4)'";
  const args = ["-v", "error", "-y", "-f", "lavfi", "-i", `color=white:s=${size}:r=10:d=6`];
  if (sound) args.push("-f", "lavfi", "-i", "sine=d=6");
  const made = spawnSync(FFMPEG, [...args, "-vf", message, "-pix_fmt", "yuv420p", "-metadata", `creation_time=${created}`, path]);
  if (made.status !== 0) throw new Error(made.stderr.toString());
}

const never: Importer = async () => {
  throw new Error("must not be called");
};

describe.skipIf(!hasFfmpeg)("joinRecordings", () => {
  let videos: string;
  let folder: string;
  let output: string;
  beforeAll(() => {
    videos = mkdtempSync(join(tmpdir(), "arec-join-videos-"));
    makeVideo(join(videos, "laptop.mp4"), "2026-12-30T10:00:00Z");
    makeVideo(join(videos, "phone.mp4"), "2026-12-30T10:18:00Z", true, "270x600");
  });
  afterAll(() => rmSync(videos, { recursive: true, force: true }));
  beforeEach(() => {
    const work = mkdtempSync(join(videos, "work-"));
    folder = join(work, "synced");
    output = join(work, "out");
    mkdirSync(folder);
  });
  const add = (name: string, as = name) => cpSync(join(videos, name), join(folder, as));

  const heard: Importer = async (video) => ({
    title: "x",
    origin: "x",
    folder: dirname(video),
    startedAt: new Date(NaN),
    clock: "unknown",
    durationMs: 6000,
    transcript: [{ startMs: 1000, endMs: 2000, text: "The app says it failed." }],
    moments: [],
    gaps: [],
    complete: true,
  });

  it("joins a laptop and a phone recording by time, whatever they are called", async () => {
    add("phone.mp4", "a.mp4");
    add("laptop.mp4", "b.mp4");
    const { recordings, document } = await joinRecordings({ inputs: [folder], output, title: "T", importer: heard });
    expect(recordings.map((one) => one.origin)).toEqual(["b.mp4", "a.mp4"]);
    expect(recordings[0].moments.map((moment) => moment.tMs)).toEqual([0, 2000, 4200]);
    expect(recordings[0].moments[1].crop).toBe("recordings/1/frames/000002000-close.jpg");
    // The last screen looks like the first, so it is not saved twice.
    expect(recordings[0].moments[2].frame).toBe(recordings[0].moments[0].frame);
    const text = readFileSync(document, "utf8");
    expect(text).toContain("> [00:07] The app says it failed.");
    for (const [, path] of text.matchAll(/\]\((recordings[^)]*)\)/g)) expect(existsSync(join(output, decodeURIComponent(path)))).toBe(true);
    expect(readFileSync(join(output, "recording.md"), "utf8")).toBe(text);
  });

  it("does not need Clipy for a video without sound", async () => {
    add("laptop.mp4");
    const { document } = await joinRecordings({ inputs: [folder], output, title: "T", importer: never });
    expect(readFileSync(document, "utf8")).toContain("It has no sound, so there is no transcript.");
  });

  it("carries on past a file that is not all there, and says so", async () => {
    add("laptop.mp4");
    writeFileSync(join(folder, "phone.mp4"), readFileSync(join(videos, "phone.mp4")).subarray(0, 900));
    const { document, problems } = await joinRecordings({ inputs: [folder], output, title: "T", importer: never });
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/phone\.mp4 could not be read, perhaps because it is still syncing/);
    expect(problems[0]).not.toContain(folder);
    expect(readFileSync(document, "utf8")).toContain("- Status: Partial");
  });

  describe("when something goes wrong", () => {
    const digests = () => readdirSync(folder).sort().map((name) => [name, statSync(join(folder, name)).mtimeMs, readFileSync(join(folder, name)).toString("base64")]);

    it("keeps the pictures when speech cannot be read, and never touches the originals", async () => {
      add("phone.mp4");
      const before = digests();
      const broken: Importer = async () => {
        throw new Error("out of memory");
      };
      const { recordings, document } = await joinRecordings({ inputs: [folder], output, title: "T", importer: broken });
      expect(recordings[0].moments.length).toBeGreaterThan(1);
      const text = readFileSync(document, "utf8");
      expect(text).toContain("could not be turned into text (out of memory)");
      expect(text).toContain("- Status: Partial");
      expect(digests()).toEqual(before);
    });

    it("joins what is there of a recording that a crash cut off", async () => {
      const whole = join(folder, "whole.mkv");
      const made = spawnSync(FFMPEG, ["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=s=640x400:r=10:d=40", "-pix_fmt", "yuv420p", whole]);
      expect(made.status).toBe(0);
      const bytes = readFileSync(whole);
      rmSync(whole);
      writeFileSync(join(folder, "2026-12-30 10-15-00.mkv"), bytes.subarray(0, bytes.length / 2));
      const before = digests();
      const { recordings, document } = await joinRecordings({ inputs: [folder], output, title: "T", importer: never });
      expect(recordings[0].durationMs).toBeGreaterThan(5000);
      expect(recordings[0].durationMs).toBeLessThan(35_000);
      expect(readFileSync(document, "utf8")).toContain("damaged or cut off");
      expect(digests()).toEqual(before);
    });

    it("never writes over recordings, or a result the user added to", async () => {
      add("laptop.mp4");
      const options = { inputs: [folder], title: "T", importer: never };
      await expect(joinRecordings({ ...options, output: folder })).rejects.toThrow("the recordings are there");
      await expect(joinRecordings({ ...options, output: dirname(folder) })).rejects.toThrow("the recordings are there");
      await joinRecordings({ ...options, output });
      writeFileSync(join(output, "my notes.txt"), "keep");
      await expect(joinRecordings({ ...options, output })).rejects.toThrow("also holds my notes.txt");
      expect(existsSync(join(folder, "laptop.mp4"))).toBe(true);
    });
  });

  it("mixes in a recording Clipy made, with its own pictures and document", async () => {
    add("laptop.mp4");
    cpSync(join(FIXTURES, "clipy-live"), join(folder, "checkout & pay"), { recursive: true });
    const { recordings } = await joinRecordings({ inputs: [folder], output, title: "T", importer: never });
    expect(recordings.map((one) => one.title)).toEqual(["checkout & pay", "laptop"]);
    expect(recordings[0].moments[0].frame).toBe("recordings/1/frames/000000012961.jpg");
    expect(existsSync(join(output, "recordings/1/recording.arec"))).toBe(true);
  });

  it("keeps the given order when asked", async () => {
    add("phone.mp4");
    add("laptop.mp4");
    const inputs = [join(folder, "phone.mp4"), join(folder, "laptop.mp4")];
    const { recordings } = await joinRecordings({ inputs, output, title: "T", importer: heard, keepOrder: true });
    expect(recordings.map((one) => one.title)).toEqual(["phone", "laptop"]);
  });

  it("replaces its own earlier result, never anything else, and leaves nothing half made", async () => {
    add("laptop.mp4");
    const options = { inputs: [folder], output, title: "T", importer: never };
    await joinRecordings(options);
    await joinRecordings(options);
    expect(readdirSync(dirname(output)).sort()).toEqual(["out", "synced"]);
    rmSync(join(output, "joined.json"));
    await expect(joinRecordings(options)).rejects.toThrow("was not made by arec-join");
  });

  it("says when there is nothing to join", async () => {
    await expect(joinRecordings({ inputs: [folder], output, title: "T", importer: never })).rejects.toThrow("No recording could be read");
    expect(existsSync(output)).toBe(false);
  });

  it.skipIf(process.platform === "win32")("asks Clipy once for each video, and drops the video copy it makes", async () => {
    const command = join(dirname(output), "clipy");
    const log = join(dirname(output), "log");
    writeFileSync(
      command,
      `#!/bin/sh
printf '%s\\n' "$*" >> '${log}'
while [ "$1" != --output ]; do shift; done
mkdir -p "$2" && cp -R '${join(FIXTURES, "clipy-live")}/.' "$2" && touch "$2/recording.mp4"
echo '{"stage":"ready"}' > "$2/status.json"
`,
    );
    chmodSync(command, 0o755);
    const cache = join(dirname(output), "cache");
    const importer = clipyImporter({ command, cache });
    const video = join(videos, "phone.mp4");
    const first = await importer(video);
    await importer(video);
    expect(readFileSync(log, "utf8").trim().split("\n")).toHaveLength(1);
    expect(readFileSync(log, "utf8")).toContain("--local");
    expect(first.durationMs).toBe(30000);
    expect(existsSync(join(first.folder, "recording.mp4"))).toBe(false);
    await clipyImporter({ command, cache, fresh: true })(video);
    expect(readFileSync(log, "utf8").trim().split("\n")).toHaveLength(2);
  });

  it.skipIf(process.platform === "win32")("explains how to get Clipy when it is missing", async () => {
    add("phone.mp4");
    const importer = clipyImporter({ command: "no-such-clipy", cache: join(dirname(output), "cache") });
    await expect(joinRecordings({ inputs: [folder], output, title: "T", importer })).rejects.toThrow(ClipyMissing);
  });
});
