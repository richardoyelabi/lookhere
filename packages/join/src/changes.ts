/**
 * Find when the screen settles into something new, from small gray copies.
 *
 * Clipy scores a whole picture at once, so a message in one corner scores no
 * higher than noise and is missed. Comparing small cells finds it.
 */
import type { Area, Gray } from "./media.js";

export const SAMPLES_PER_SECOND = 5;
export const WATCH_SIDE = 640;

/** Pixels per side of a cell. */
const CELL = 4;
/** Mean difference in brightness, out of 255, that counts as a changed cell. */
const CHANGED = 6;
/** The largest a pointer, or one typed letter, can be, in cells. */
const SMALL = 4;
/** More small changes than this at once are content, not a pointer. */
const FEW = 3;
/** Samples without change before a new screen counts as settled. */
const SETTLED = 2;
/** During endless motion, such as a playing video, look this often anyway. */
const RESTLESS = 5 * SAMPLES_PER_SECOND;

/** How many earlier screens a new one is compared with. */
const REMEMBERED = 60;

export interface Change {
  /** The sample where the new screen first held still. */
  at: number;
  /** The sample to take the picture from. */
  shot: number;
  /** What changed, in pixels of the gray copy. */
  area: Area;
  /** An earlier change that left the screen looking the same. */
  sameAs?: number;
}

/** Boxes around touching changed cells, in pixels. */
export function changedAreas(before: Gray, after: Gray): Area[] {
  const { width, height } = after;
  if (Buffer.compare(before.pixels, after.pixels) === 0) return [];
  const columns = Math.ceil(width / CELL);
  const rows = Math.ceil(height / CELL);
  const difference = new Uint32Array(columns * rows);
  for (let y = 0, at = 0; y < height; y++) {
    const row = Math.floor(y / CELL) * columns;
    for (let x = 0; x < width; x++, at++) {
      difference[row + ((x / CELL) | 0)] += Math.abs(before.pixels[at] - after.pixels[at]);
    }
  }
  const changed = Uint8Array.from(difference, (total) => (total >= CHANGED * CELL * CELL ? 1 : 0));
  const areas: Area[] = [];
  for (let start = 0; start < changed.length; start++) {
    if (!changed[start]) continue;
    changed[start] = 0;
    let [left, top, right, bottom] = [columns, rows, 0, 0];
    const queue = [start];
    for (let cell = queue.pop(); cell !== undefined; cell = queue.pop()) {
      const [x, y] = [cell % columns, Math.floor(cell / columns)];
      [left, top, right, bottom] = [Math.min(left, x), Math.min(top, y), Math.max(right, x + 1), Math.max(bottom, y + 1)];
      for (let ny = Math.max(0, y - 1); ny < Math.min(rows, y + 2); ny++) {
        for (let nx = Math.max(0, x - 1); nx < Math.min(columns, x + 2); nx++) {
          const next = ny * columns + nx;
          if (!changed[next]) continue;
          changed[next] = 0;
          queue.push(next);
        }
      }
    }
    areas.push({
      left: left * CELL,
      top: top * CELL,
      width: Math.min(right * CELL, width) - left * CELL,
      height: Math.min(bottom * CELL, height) - top * CELL,
    });
  }
  return areas;
}

/** Leaves out a moving pointer, a blinking caret and single letters. */
function content(areas: Area[]): Area[] {
  const large = areas.filter((area) => Math.max(area.width, area.height) > SMALL * CELL);
  return areas.length - large.length > FEW ? areas : large;
}

export function around(areas: readonly Area[]): Area {
  const left = Math.min(...areas.map((area) => area.left));
  const top = Math.min(...areas.map((area) => area.top));
  return {
    left,
    top,
    width: Math.max(...areas.map((area) => area.left + area.width)) - left,
    height: Math.max(...areas.map((area) => area.top + area.height)) - top,
  };
}

export class Watcher {
  readonly changes: Change[] = [];
  private samples = 0;
  private previous?: Gray;
  /** The latest screens, with their place in `changes`. All of them would fill the memory in a long recording. */
  private readonly screens: { index: number; frame: Gray }[] = [];
  private still = 0;
  private movingSince?: number;

  readonly see = (frame: Gray): void => {
    const now = this.samples++;
    const previous = this.previous;
    this.previous = frame;
    if (!previous) {
      this.keep({ at: 0, shot: 0, area: { left: 0, top: 0, width: frame.width, height: frame.height } }, frame);
      return;
    }
    if (content(changedAreas(previous, frame)).length > 0) {
      this.still = 0;
      this.movingSince ??= now;
    } else {
      this.still += 1;
    }
    const settled = this.still >= SETTLED;
    const restless = this.movingSince !== undefined && now - this.movingSince >= RESTLESS;
    if (settled) this.movingSince = undefined;
    if (!settled && !restless) return;
    const changed = content(changedAreas(this.screens[this.screens.length - 1].frame, frame));
    if (changed.length === 0) return;
    if (restless && !settled) this.movingSince = now;
    const same = this.screens.find((screen) => content(changedAreas(screen.frame, frame)).length === 0);
    const change = { at: settled ? now - this.still : now, shot: now, area: around(changed) };
    this.keep(same ? { ...change, sameAs: same.index } : change, frame);
  };

  private keep(change: Change, frame: Gray): void {
    this.screens.push({ index: this.changes.push(change) - 1, frame });
    if (this.screens.length > REMEMBERED) this.screens.shift();
  }
}
