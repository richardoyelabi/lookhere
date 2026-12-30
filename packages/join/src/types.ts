export interface Said {
  startMs: number;
  endMs: number;
  text: string;
}

export interface Moment {
  /** On the clock of its own recording. */
  tMs: number;
  caption: string;
  /** A path relative to the recording's folder, or an https address. */
  frame?: string;
  /** The part of the frame that matters, when that is small. */
  crop?: string;
  /** Clipy's evidence kind: click, flare, deixis and so on. */
  source?: string;
  /** The screen looks as it did at this earlier time, on the same clock. */
  sameAsMs?: number;
  /** An evenly spaced sample, not a chosen moment. */
  overview?: boolean;
  x?: number;
  y?: number;
}

/** How the start time is known, best first. */
export type Clock = "name" | "video" | "recorder" | "file" | "unknown";

/** One recording made on one device. */
export interface Recording {
  title: string;
  /** What the user will recognize: a file or folder name. */
  origin: string;
  /** Where its pictures are read from. */
  folder: string;
  arecPath?: string;
  videoPath?: string;
  startedAt: Date;
  clock: Clock;
  durationMs: number;
  transcript: Said[];
  moments: Moment[];
  /** What was not captured. */
  gaps: string[];
  complete: boolean;
}
