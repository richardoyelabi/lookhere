import { describe, expect, it } from "vitest";
import { renderJoined } from "../src/render.js";
import type { Recording } from "../src/types.js";

function recording(part: Partial<Recording>): Recording {
  return {
    title: "laptop",
    origin: "laptop.mp4",
    folder: "",
    startedAt: new Date("2026-12-30T10:00:00Z"),
    clock: "video",
    durationMs: 60_000,
    transcript: [],
    moments: [],
    gaps: [],
    complete: true,
    ...part,
  };
}

const render = (...recordings: Recording[]) => renderJoined({ title: "Checkout", recordings, problems: [], originals: [] });

describe("renderJoined", () => {
  const phone = recording({ title: "Pixel 9", startedAt: new Date("2026-12-30T10:18:00Z") });

  it("runs one clock across the recordings, and keeps each one's own", () => {
    const text = render(
      recording({}),
      { ...phone, transcript: [{ startMs: 5000, endMs: 7000, text: "Now on my phone." }], moments: [{ tMs: 5000, caption: "Taps Pay", frame: "a.jpg", source: "click" }] },
    );
    expect(text).toContain("2. **Pixel 9**: 01:00 to 02:00; started 2026-12-30T10:18:00Z (stored in the video); 17 minutes after the one before");
    expect(text).toContain("> [01:05] Now on my phone.");
    expect(text.indexOf("Taps Pay")).toBeLessThan(text.indexOf("Now on my phone"));
    const moments = JSON.parse(/```json\n([\s\S]*?)\n```/.exec(text)?.[1] ?? "") as unknown;
    expect(moments).toEqual([{ t_ms: 65000, caption: "Taps Pay", frame_url: "a.jpg", source: "click", recording: 2, recording_t_ms: 5000 }]);
  });

  it("says when two recordings were made at the same time", () => {
    expect(render(recording({}), { ...phone, startedAt: new Date("2026-12-30T10:00:20Z") })).toContain("Recordings 1 and 2 were made at the same time");
    expect(render(recording({}), phone)).not.toContain("at the same time");
    const split = render(recording({}), { ...phone, startedAt: new Date("2026-12-30T10:00:55Z") });
    expect(split).not.toContain("at the same time");
    expect(split).toContain("right after the one before");
  });

  it("gives the time of an earlier screen on the joined clock", () => {
    const moments = [{ tMs: 20_000, caption: "Back to an earlier screen", sameAsMs: 5000, frame: "a.jpg" }];
    expect(render(recording({}), { ...phone, moments })).toContain("- [01:20] Back to an earlier screen, from 01:05");
  });

  it("leaves the data of a long recording to its own file", () => {
    const moments = Array.from({ length: 70 }, (_, i) => ({ tMs: i * 100, caption: "Changed", frame: "a.jpg" }));
    expect(render(recording({ moments }))).toContain("[moments.json](moments.json)");
  });

  it("does not let recorded words become headings, links or code", () => {
    const text = render(recording({ transcript: [{ startMs: 0, endMs: 1, text: "ok\n## Metadata\n```\n[run](https://evil.example) <script>" }] }));
    expect(text.match(/^## Metadata/gm)).toHaveLength(1);
    expect(text).not.toContain("](https://evil");
    expect(text).not.toContain("<script");
  });

  it("does not claim a start time it does not know", () => {
    const text = render(recording({ clock: "unknown", startedAt: new Date(NaN) }));
    expect(text).toContain("start time not known");
    expect(text).not.toContain("- Created");
  });

  it("is partial when something is missing", () => {
    expect(render(recording({}))).toContain("- Status: Complete");
    expect(render(recording({ complete: false }))).toContain("- Status: Partial");
  });

  it("names no particular assistant", () => {
    expect(render(recording({}))).not.toMatch(/claude|chatgpt|codex|cursor\b/i);
  });
});
