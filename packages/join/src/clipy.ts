/** Let Clipy's command line turn one video into an AREC, on this computer. */
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import { basename, join } from "node:path";
import { readArec } from "./arec.js";
import { digest } from "./files.js";
import type { Recording } from "./types.js";

export class ClipyMissing extends Error {
  constructor(command: string) {
    super(
      `${command} was not found. It turns speech into text on this computer. Install it with: npm install -g @clipy/cli\n` +
        "Or put captions beside each video, and give videos without sound: neither needs it.",
    );
  }
}

export type Importer = (video: string, captions?: string) => Promise<Recording>;

export function cacheFolder(): string {
  if (process.env.AREC_JOIN_CACHE) return process.env.AREC_JOIN_CACHE;
  if (process.platform === "win32") return join(process.env.LOCALAPPDATA ?? homedir(), "arec-join", "cache");
  if (process.platform === "darwin") return join(homedir(), "Library", "Caches", "arec-join");
  return join(process.env.XDG_CACHE_HOME ?? join(homedir(), ".cache"), "arec-join");
}

function runClipy(command: string, args: string[]): Promise<void> {
  // npm installs a .cmd file on Windows, which only a shell can start. File names there cannot hold quotes.
  const shell = process.platform === "win32";
  const child = shell
    ? spawn(`"${command}"`, args.map((arg) => `"${arg}"`), { shell, stdio: ["inherit", "pipe", "inherit"] })
    : spawn(command, args, { stdio: ["inherit", "pipe", "inherit"] });
  child.stdout.resume();
  return new Promise((done, fail) => {
    child.on("error", (error: NodeJS.ErrnoException) => fail(error.code === "ENOENT" ? new ClipyMissing(command) : error));
    child.on("close", (code) => {
      if (code === 0) done();
      else fail(new Error(`Clipy could not import it (code ${code})`));
    });
  });
}

function finished(folder: string): boolean {
  try {
    const { stage } = JSON.parse(readFileSync(join(folder, "status.json"), "utf8")) as { stage?: string };
    return stage === "ready" && readArec(join(folder, "recording.arec")).complete;
  } catch {
    return false;
  }
}

/**
 * Speech recognition is slow, so each finished import is kept and used again
 * when another recording is added later. `fresh` does the work again.
 */
export function clipyImporter(options: { command?: string; cache?: string; fresh?: boolean } = {}): Importer {
  const command = options.command ?? process.env.AREC_JOIN_CLIPY ?? "clipy";
  const cache = options.cache ?? cacheFolder();
  return async (video, captions) => {
    const parts = [await digest(video), ...(captions ? [await digest(captions)] : [])];
    const folder = join(cache, parts.map((part) => part.slice(0, 24)).join("-"));
    if (options.fresh || !finished(folder)) {
      rmSync(folder, { recursive: true, force: true });
      mkdirSync(cache, { recursive: true, mode: 0o700 });
      const args = ["context", "import", video, "--local", "--json", "--output", folder];
      await runClipy(command, [...args, "--title", basename(video), ...(captions ? ["--transcript", captions] : [])]);
      if (!existsSync(join(folder, "recording.arec"))) throw new Error("Clipy did not write a recording.arec");
      // Clipy copies the video. The original is all we need.
      rmSync(join(folder, "recording.mp4"), { force: true });
    }
    return readArec(join(folder, "recording.arec"));
  };
}
