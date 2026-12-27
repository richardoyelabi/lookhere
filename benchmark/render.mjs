// Film a fixture: screenshot every scripted step, then hold each still for its duration.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const { chromium } = createRequire(import.meta.url)("playwright");
const [fixtureArg, outArg] = process.argv.slice(2);
if (!outArg) throw new Error("usage: node render.mjs <fixture dir> <output dir>");
const fixture = resolve(fixtureArg);
const out = resolve(outArg);
const scenario = JSON.parse(readFileSync(join(fixture, "scenario.json"), "utf8"));
mkdirSync(join(out, "stills"), { recursive: true });

const browser = await chromium.launch();
const [width, height] = scenario.viewport;
const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: scenario.scale });
await page.goto(pathToFileURL(join(fixture, "app.html")).href);
const lines = [];
for (const [index, step] of scenario.steps.entries()) {
  await page.evaluate(([state, cursor]) => window.apply(state, cursor), [step.state, step.cursor]);
  const still = `stills/${String(index).padStart(3, "0")}.png`;
  await page.screenshot({ path: join(out, still) });
  const end = scenario.steps[index + 1]?.at ?? scenario.duration;
  lines.push(`file '${still}'`, `duration ${(end - step.at).toFixed(3)}`);
}
await browser.close();
// The concat demuxer ignores the last duration unless the final file is repeated.
lines.push(lines.at(-2));
writeFileSync(join(out, "stills.txt"), lines.join("\n") + "\n");

execFileSync("ffmpeg", ["-y", "-v", "error", "-f", "concat", "-i", join(out, "stills.txt"),
  "-f", "lavfi", "-i", "anullsrc=r=16000:cl=mono", "-vf", "fps=10,format=yuv420p", "-t", String(scenario.duration),
  "-c:v", "libx264", "-preset", "ultrafast", "-crf", "16", "-c:a", "aac",
  "-metadata", `creation_time=${scenario.started_at}`, join(out, "recording.mp4")], { stdio: "inherit" });
console.log(join(out, "recording.mp4"));
