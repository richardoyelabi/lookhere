import { describe, expect, it } from "vitest";
import { startOf, timeInName } from "../src/when.js";

const local = (...parts: [number, number, number, number, number, number]) => new Date(...parts);

describe("timeInName", () => {
  it.each([
    ["Screen_Recording_20261230_101500_Chrome.mp4", local(2026, 11, 30, 10, 15, 0)],
    ["screen-20261230-101500.mp4", local(2026, 11, 30, 10, 15, 0)],
    ["screen-20261230-101500~2.mp4", local(2026, 11, 30, 10, 15, 0)],
    ["Screen Recording 2026-12-30 at 10.15.00.mov", local(2026, 11, 30, 10, 15, 0)],
    ["Screen Recording 2026-12-30 at 1.05.09\u202fPM.mov", local(2026, 11, 30, 13, 5, 9)],
    ["Screencast From 2026-12-30 10-15-00.mp4", local(2026, 11, 30, 10, 15, 0)],
    ["2026-12-30 10-15-00.mkv", local(2026, 11, 30, 10, 15, 0)],
  ])("reads %s", (name, expected) => {
    expect(timeInName(name)).toEqual(expected);
  });

  it.each(["laptop.mp4", "IMG_2041.MOV", "20269930_101500.mp4", "order-20261230.mp4", "ScreenRecording_12-30-2026 10-15-00_1.mp4"])(
    "does not guess from %s",
    (name) => {
      expect(timeInName(name)).toBeUndefined();
    },
  );
});

describe("startOf", () => {
  const modified = local(2026, 11, 31, 9, 0, 0);

  it("prefers the name when the video stores when recording stopped", () => {
    const start = startOf({
      fileName: "screen-20261230-101500.mp4",
      creationTime: local(2026, 11, 30, 10, 25, 0),
      modified,
      durationMs: 600_000,
    });
    expect(start).toEqual({ startedAt: local(2026, 11, 30, 10, 15, 0), clock: "name" });
  });

  it("does not use a name from another time zone", () => {
    const creationTime = local(2026, 11, 30, 15, 15, 0);
    expect(startOf({ fileName: "screen-20261230-101500.mp4", creationTime, modified, durationMs: 60_000 })).toEqual({
      startedAt: creationTime,
      clock: "video",
    });
  });

  it("falls back to the file's time, minus the length, when the stored one is a placeholder", () => {
    const start = startOf({ fileName: "a.mp4", creationTime: new Date(0), modified, durationMs: 60_000 });
    expect(start).toEqual({ startedAt: local(2026, 11, 31, 8, 59, 0), clock: "file" });
  });
});
