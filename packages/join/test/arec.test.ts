import { cpSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { insideFolder, readArec } from "../src/arec.js";

const FIXTURES = join(dirname(fileURLToPath(import.meta.url)), "fixtures");
let folder: string;
beforeEach(() => (folder = mkdtempSync(join(tmpdir(), "arec-join-"))));
afterEach(() => rmSync(folder, { recursive: true, force: true }));

function document(text: string): string {
  const path = join(folder, "recording.arec");
  writeFileSync(path, text);
  return path;
}

describe("readArec", () => {
  it("reads a recording made by Clipy's command line", () => {
    const recording = readArec(join(FIXTURES, "clipy-live", "recording.arec"));
    expect(recording).toMatchObject({ title: "clipy-live", durationMs: 30000, clock: "recorder", complete: true });
    // Clipy dates it when recording stops, so the length is taken off.
    expect(recording.startedAt.toISOString()).toBe("2026-11-29T09:28:32.411Z");
    expect(recording.moments).toEqual([
      { tMs: 12961, caption: "Clicks here (no narration at this moment)", frame: "frames/000000012961.jpg", crop: undefined, source: "click", overview: false, x: 0.1542, y: 0.4565 },
    ]);
    expect(recording.gaps).toEqual(["The recording has no audio track, so there is no spoken transcript."]);
  });

  it("reads one made by Clipy's importer, and does not trust the import date", () => {
    cpSync(join(FIXTURES, "clipy-import"), folder, { recursive: true });
    const recording = readArec(join(folder, "recording.arec"));
    expect(recording).toMatchObject({ durationMs: 110000, clock: "unknown", gaps: [] });
    expect(recording.transcript[0]).toEqual({ startMs: 1000, endMs: 4960, text: "Okay so this is the app on my phone, same account." });
    expect(recording.moments).toEqual([{ tMs: 1000, caption: "How the video opens, before the picture first changes", frame: "frames/000000.webp", overview: true }]);
  });

  it("reads a document alone, as downloaded from a share link", () => {
    const recording = readArec(
      document(`# Export is stuck

## Metadata
- Duration: 00:41
- Created: 2026-12-30T10:00:00Z

## Key moments
\`\`\`json
[{"t_ms":6000,"caption":"clicks Export","frame_url":"https://cdn.example/6.jpg"},{"t_ms":"bad"}]
\`\`\`

## Transcript
[00:06] Clicking Export now.
`),
    );
    expect(recording).toMatchObject({ title: "Export is stuck", durationMs: 41000, clock: "recorder" });
    expect(recording.moments.map((moment) => moment.frame)).toEqual(["https://cdn.example/6.jpg"]);
    expect(recording.transcript).toEqual([{ startMs: 6000, endMs: 6000, text: "Clicking Export now." }]);
  });

  it("does not take a heading inside a code block for a section", () => {
    const recording = readArec(document("# A\n\n## Transcript\n\n```\n## Metadata\n```\n[00:01] Hello.\n"));
    expect(recording.transcript).toHaveLength(1);
  });

  it("refuses pictures outside the recording's folder", () => {
    mkdirSync(join(folder, "take"));
    writeFileSync(join(folder, "secret.jpg"), "x");
    writeFileSync(join(folder, "take", "ok.jpg"), "x");
    expect(insideFolder(join(folder, "take"), "ok.jpg")).toBe(true);
    expect(insideFolder(join(folder, "take"), "../secret.jpg")).toBe(false);
    expect(insideFolder(join(folder, "take"), join(folder, "secret.jpg"))).toBe(false);
  });

  it.skipIf(process.platform === "win32")("refuses a link that leads outside", () => {
    mkdirSync(join(folder, "take"));
    writeFileSync(join(folder, "secret.jpg"), "x");
    symlinkSync(join(folder, "secret.jpg"), join(folder, "take", "link.jpg"));
    expect(insideFolder(join(folder, "take"), "link.jpg")).toBe(false);
  });
});
