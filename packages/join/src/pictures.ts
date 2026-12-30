/** Choose and save pictures for a recording that has only evenly spaced ones, such as a phone video. */
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { SAMPLES_PER_SECOND, WATCH_SIDE, Watcher, type Change } from "./changes.js";
import { savePicture, watch, type Area, type Gray, type Video } from "./media.js";
import { clockTime, count } from "./text.js";
import type { Moment } from "./types.js";

/** Enough to read ordinary text: about one pixel of picture per pixel of the interface. */
const LONGEST_SIDE = { wide: 1280, tall: 960 };
const CLOSE_UP_SIDE = 640;
/** How many copies of ffmpeg cut pictures at once. */
const AT_ONCE = 4;
/** A change that covers less of the screen than this also gets a close-up. */
const CLOSE_UP_SHARE = 0.4;
const MOST_PER_MINUTE = 5;
const LEAST_ALLOWED = 8;
/** A screen shown this long has been seen; longer does not make it matter more. */
const SEEN_SAMPLES = 3 * SAMPLES_PER_SECOND;

/** Drop the briefest screens when there are too many, as in a recording of a playing video. */
export function limit(changes: readonly Change[], durationMs: number): Change[] {
  const most = Math.max(LEAST_ALLOWED, Math.ceil((durationMs / 60_000) * MOST_PER_MINUTE));
  if (changes.length <= most) return [...changes];
  const end = (durationMs / 1000) * SAMPLES_PER_SECOND;
  const shown = changes.map((change, index) => Math.min(SEEN_SAMPLES, (changes[index + 1]?.at ?? end) - change.at));
  const worth = (index: number) => (index === 0 ? Infinity : shown[index] - (changes[index].sameAs === undefined ? 0 : SEEN_SAMPLES));
  const kept = new Set([...changes.keys()].sort((a, b) => worth(b) - worth(a) || a - b).slice(0, most));
  return changes.filter((_, index) => kept.has(index));
}

export function place(area: Area, screen: { width: number; height: number }): string {
  const third = (middle: number, names: [string, string, string]) => names[Math.min(2, Math.floor(middle * 3))];
  const across = third((area.left + area.width / 2) / screen.width, ["left", "", "right"]);
  const down = third((area.top + area.height / 2) / screen.height, ["top", "", "bottom"]);
  return [down, across].filter(Boolean).join(" ") || "middle";
}

const share = (area: Area, screen: { width: number; height: number }) =>
  (area.width * area.height) / (screen.width * screen.height);

/** The changed part with room around it, in pixels of the video. */
export function closeUp(area: Area, small: { width: number; height: number }, video: { width: number; height: number }): Area {
  const factor = video.width / small.width;
  const longest = Math.max(video.width, video.height);
  const side = (from: number, length: number, least: number, whole: number) => {
    const size = Math.min(whole, Math.max(length * factor + longest * 0.05, longest * least));
    const start = Math.min(whole - size, Math.max(0, (from + length / 2) * factor - size / 2));
    return [Math.floor(start), Math.floor(size)];
  };
  const [left, width] = side(area.left, area.width, 0.25, video.width);
  const [top, height] = side(area.top, area.height, 0.1, video.height);
  return { left, top, width, height };
}

export interface Pictured {
  moments: Moment[];
  gaps: string[];
}

/** Pictures go to `folder/frames`. */
export async function pictureChanges(video: Video, folder: string): Promise<Pictured> {
  const watcher = new Watcher();
  let small: Gray | undefined;
  await watch(video, SAMPLES_PER_SECOND, WATCH_SIDE, (frame) => {
    small ??= frame;
    watcher.see(frame);
  });
  if (!small) return { moments: [], gaps: ["No picture could be read from the video."] };
  const screen = small;
  mkdirSync(join(folder, "frames"), { recursive: true });
  const ms = (samples: number) => Math.min(Math.round((samples * 1000) / SAMPLES_PER_SECOND), video.durationMs);
  const chosen = limit(watcher.changes, video.durationMs);
  const files = new Map<Change, string>();
  const moments: Moment[] = [];
  const cuts: (() => Promise<void>)[] = [];
  const longest = video.width >= video.height ? LONGEST_SIDE.wide : LONGEST_SIDE.tall;
  for (const change of chosen) {
    const tMs = ms(change.at);
    const earlier = change.sameAs === undefined ? undefined : watcher.changes[change.sameAs];
    const again = earlier && files.get(earlier);
    if (earlier && again) {
      files.set(change, again);
      moments.push({ tMs, caption: `Back to the screen shown at ${clockTime(ms(earlier.at))}`, frame: again });
      continue;
    }
    const name = `frames/${String(tMs).padStart(9, "0")}`;
    const frame = `${name}.jpg`;
    cuts.push(() => savePicture(video, ms(change.shot), join(folder, frame), longest));
    files.set(change, frame);
    const moment: Moment = { tMs, caption: "Most of the screen changed", frame };
    if (change === watcher.changes[0]) moment.caption = "How the recording starts";
    else if (share(change.area, screen) < CLOSE_UP_SHARE) {
      moment.caption = `Something changed on screen (${place(change.area, screen)})`;
      const crop = `${name}-close.jpg`;
      moment.crop = crop;
      cuts.push(() => savePicture(video, ms(change.shot), join(folder, crop), CLOSE_UP_SIDE, closeUp(change.area, screen, video)));
    }
    moments.push(moment);
  }
  await Promise.all(
    Array.from({ length: AT_ONCE }, async () => {
      for (let cut = cuts.shift(); cut; cut = cuts.shift()) await cut();
    }),
  );
  const left = watcher.changes.length - chosen.length;
  return { moments, gaps: left ? [`${count(left, "more screen change")} had no room for a picture.`] : [] };
}

/**
 * Clipy's importer keeps three evenly spaced pictures unless the user has
 * pointed or set up a model. Those miss most of what a phone video shows.
 */
export function needsPictures(moments: readonly Moment[]): boolean {
  return !moments.some((moment) => moment.frame && !moment.overview);
}

