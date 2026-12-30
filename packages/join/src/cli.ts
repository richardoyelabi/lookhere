#!/usr/bin/env node
import { basename, resolve } from "node:path";
import { parseArgs } from "node:util";
import { clipyImporter } from "./clipy.js";
import { joinRecordings } from "./join.js";

const HELP = `Join screen recordings of one task, from any devices, into one file that any AI assistant can read.

  arec-join <folder>                    join every recording in a folder, in the order they were made
  arec-join laptop.mp4 phone.mp4        join these

A folder that Google Drive or another app keeps in sync works too.
Videos and AREC folders made by Clipy can be mixed.

  --output <folder>   where to write (default: a new folder here, named after the first input)
  --title <text>      what the task is about
  --keep-order        keep the order given instead of ordering by time
  --fresh             read every video again instead of using earlier results
`;

async function main(): Promise<void> {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      output: { type: "string", short: "o" },
      title: { type: "string" },
      "keep-order": { type: "boolean" },
      fresh: { type: "boolean" },
      help: { type: "boolean", short: "h" },
    },
  });
  if (values.help || positionals.length === 0) {
    process.stdout.write(HELP);
    process.exitCode = values.help ? 0 : 2;
    return;
  }
  const name = basename(resolve(positionals[0])).replace(/\.[a-z0-9]{2,4}$/i, "") || "recordings";
  const result = await joinRecordings({
    inputs: positionals,
    output: values.output ?? `${name}-joined`,
    title: values.title ?? name,
    keepOrder: values["keep-order"] ?? false,
    importer: clipyImporter({ fresh: values.fresh ?? false }),
    say: (line) => process.stderr.write(`${line}\n`),
  });
  for (const problem of result.problems) process.stderr.write(`Warning: ${problem}\n`);
  process.stdout.write(`${result.document}\n`);
}

main().catch((error: unknown) => {
  process.stderr.write(`${error instanceof Error ? error.message : String(error)}\n`);
  process.exitCode = 1;
});
