import type { Clock } from "./types.js";

export interface TimeHints {
  fileName: string;
  /** The creation time stored in the video. */
  creationTime?: Date;
  modified: Date;
  durationMs: number;
}

/** Some recorders write 1904 or 1970 when they do not know the time. */
const EARLIEST = Date.UTC(2005, 0, 1);
const SLACK_MS = 5 * 60_000;

/**
 * Phones and computers name screen recordings by the local time they started:
 * `Screen_Recording_20261230_101500_Chrome.mp4`, `screen-20261230-101500.mp4`,
 * `Screen Recording 2026-12-30 at 10.15.00 AM.mov`.
 */
export function timeInName(name: string): Date | undefined {
  const match =
    /(?<!\d)(20\d\d)[-_.]?(\d\d)[-_.]?(\d\d)(?:[-_ T]|\s+at\s+)+(\d{1,2})[-_.:]?(\d\d)[-_.:]?(\d\d)(?!\d)(?:\s*([AP])M)?/iu.exec(name);
  if (!match) return undefined;
  const [year, month, day, hour, minute, second] = match.slice(1, 7).map(Number);
  let hours = hour;
  if (match[7]) hours = (hour % 12) + (match[7].toUpperCase() === "P" ? 12 : 0);
  if (month < 1 || month > 12 || day < 1 || day > 31 || hours > 23 || minute > 59 || second > 59) return undefined;
  return new Date(year, month - 1, day, hours, minute, second);
}

/**
 * The name is preferred to the time stored in the video, because many Android
 * phones store when recording stopped. A name far from the stored time was
 * written in another time zone or copied from elsewhere, so it is not used.
 */
export function startOf(hints: TimeHints): { startedAt: Date; clock: Clock } {
  const named = timeInName(hints.fileName);
  const stored = hints.creationTime && hints.creationTime.getTime() > EARLIEST ? hints.creationTime : undefined;
  if (named && (!stored || Math.abs(stored.getTime() - named.getTime()) <= hints.durationMs + SLACK_MS)) {
    return { startedAt: named, clock: "name" };
  }
  if (stored) return { startedAt: stored, clock: "video" };
  // A file is last changed when recording stops.
  return { startedAt: new Date(hints.modified.getTime() - hints.durationMs), clock: "file" };
}
