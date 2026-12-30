import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { findRecordings, withoutCopies } from "../src/files.js";

let folder: string;
beforeEach(() => (folder = mkdtempSync(join(tmpdir(), "arec-join-"))));
afterEach(() => rmSync(folder, { recursive: true, force: true }));

function put(path: string, content = path): string {
  mkdirSync(dirname(join(folder, path)), { recursive: true });
  writeFileSync(join(folder, path), content);
  return join(folder, path);
}

const names = (found: { path: string }[]) => found.map(({ path }) => path.slice(folder.length + 1).replaceAll("\\", "/"));

describe("findRecordings", () => {
  it("finds videos and AREC folders, also inside a folder per device", () => {
    put("phone/clip.MOV");
    put("take/recording.arec");
    put("take/recording.mp4");
    put("laptop.webm");
    put("notes.txt");
    put(".hidden/old.mp4");
    expect(names(findRecordings([folder]).found)).toEqual(["laptop.webm", "phone/clip.MOV", "take/recording.arec"]);
  });

  it("says what is still arriving instead of leaving it out silently", () => {
    put("phone.mp4.crdownload");
    put("empty.mp4", "");
    const { found, skipped } = findRecordings([folder]);
    expect(found).toEqual([]);
    expect(skipped).toEqual(["empty.mp4 is empty, perhaps still syncing", "phone.mp4.crdownload is still being downloaded"]);
  });

  it("never joins an earlier result", () => {
    put("joined/joined.json");
    put("joined/recording.arec");
    expect(findRecordings([folder]).found).toEqual([]);
  });

  it("picks up captions kept beside a video", () => {
    put("a.mp4");
    const captions = put("a.srt");
    expect(findRecordings([folder]).found[0].captions).toBe(captions);
  });

  it("refuses a file it cannot use", () => {
    expect(() => findRecordings([put("notes.txt")])).toThrow("not a video");
    expect(() => findRecordings([join(folder, "none")])).toThrow("no file or folder");
  });
});

describe("withoutCopies", () => {
  it("keeps the first of two equal videos, by name, with either one's captions", async () => {
    put("clip (1).mp4", "same");
    const captions = put("clip (1).srt");
    put("clip.mp4", "same");
    put("else.mp4", "diff");
    const { kept, copies } = await withoutCopies(findRecordings([folder]).found);
    expect(names(kept)).toEqual(["clip.mp4", "else.mp4"]);
    expect(kept[0].captions).toBe(captions);
    expect(copies).toEqual(["clip (1).mp4"]);
  });

  it("uses an AREC in place of the video it was made from", async () => {
    const video = put("a.mp4", "same");
    put("take/recording.arec");
    put("take/recording.mp4", "same");
    const { kept, copies } = await withoutCopies(findRecordings([folder]).found);
    expect(kept.map((one) => [basename(one.path), one.original])).toEqual([["recording.arec", video]]);
    expect(copies).toEqual([]);
  });
});
