import { describe, expect, it } from "vitest";
import { Watcher } from "../src/changes.js";
import type { Gray } from "../src/media.js";
import { closeUp, limit, needsPictures, place } from "../src/pictures.js";

type Box = [left: number, top: number, width: number, height: number];

function screen(...boxes: Box[]): Gray {
  const [width, height] = [320, 200];
  const pixels = new Uint8Array(width * height).fill(240);
  for (const [left, top, wide, high] of boxes) {
    for (let y = top; y < top + high; y++) pixels.fill(90, y * width + left, y * width + left + wide);
  }
  return { width, height, pixels };
}

function watch(...parts: [Gray, times: number][]) {
  const watcher = new Watcher();
  for (const [frame, times] of parts) for (let i = 0; i < times; i++) watcher.see(frame);
  return watcher.changes;
}

describe("Watcher", () => {
  it("finds a small message in a corner that soon goes away", () => {
    const changes = watch([screen(), 10], [screen([240, 180, 60, 12]), 10], [screen(), 10]);
    expect(changes).toHaveLength(3);
    expect(changes[1]).toMatchObject({ at: 10, area: { left: 240, top: 180, width: 60, height: 12 } });
    expect(changes[2].sameAs).toBe(0);
  });

  it("ignores a moving pointer and a blinking caret", () => {
    const pointer = Array.from({ length: 20 }, (_, i): [Gray, number] => [screen([i * 12, 50, 8, 12], [200, 100, 2, i % 2 ? 12 : 1]), 1]);
    expect(watch(...pointer)).toHaveLength(1);
  });

  it("waits for a movement to settle", () => {
    const sliding = Array.from({ length: 8 }, (_, i): [Gray, number] => [screen([i * 20, 40, 100, 60]), 1]);
    const changes = watch([screen(), 5], ...sliding, [screen([160, 40, 100, 60]), 10]);
    expect(changes.map((change) => change.at)).toEqual([0, 13]);
  });

  it("still looks now and then while a video plays", () => {
    const playing = Array.from({ length: 100 }, (_, i): [Gray, number] => [screen([(i * 37) % 200, 40, 100, 60]), 1]);
    expect(watch(...playing).length).toBeGreaterThanOrEqual(3);
  });
});

describe("pictures", () => {
  const change = (at: number, sameAs?: number) => ({ at, shot: at, area: { left: 0, top: 0, width: 1, height: 1 }, ...(sameAs === undefined ? {} : { sameAs }) });

  it("keeps everything when there is room", () => {
    expect(limit([change(0), change(5)], 60_000)).toHaveLength(2);
  });

  it("drops the briefest and repeated screens first, never the opening", () => {
    const changes = [change(0), change(1), change(20, 0), ...Array.from({ length: 8 }, (_, i) => change(40 + i * 20))];
    const kept = limit(changes, 60_000);
    expect(kept.map((one) => one.at)).toEqual([0, 1, 40, 60, 80, 100, 120, 140]);
  });

  it("says where on the screen something changed", () => {
    const size = { width: 300, height: 300 };
    expect(place({ left: 210, top: 210, width: 80, height: 80 }, size)).toBe("bottom right");
    expect(place({ left: 110, top: 110, width: 80, height: 80 }, size)).toBe("middle");
  });

  it("cuts a close-up that stays on the screen", () => {
    const area = closeUp({ left: 600, top: 0, width: 40, height: 20 }, { width: 640, height: 400 }, { width: 2560, height: 1600 });
    expect(area).toEqual({ left: 1920, top: 0, width: 640, height: 256 });
  });

  it("only adds pictures where none were chosen", () => {
    expect(needsPictures([{ tMs: 0, caption: "", frame: "a.jpg", overview: true }])).toBe(true);
    expect(needsPictures([{ tMs: 0, caption: "", frame: "a.jpg", source: "click" }])).toBe(false);
  });
});
