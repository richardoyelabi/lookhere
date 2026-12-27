# Prior art

Checked 2026-12-27. This was a time-boxed pass over vendor pages, repositories and
published packages. Only Clipy's importer was actually run. Some pages were read from
stored copies up to three months old. "Not found" means the sources we read do not
mention it, not that it is proven absent.

## Verdict

**Lookhere's case holds, but on one leg.** Joining takes from a laptop, a browser and a
phone into one private timeline, with no account, is something we found nowhere else.
The other three claims are weaker than the brief assumes.

| Claim | Holds up? | Why |
|---|---|---|
| Threads across devices | **Yes** | No tool we read joins separate takes into one story. The closest is Kortix Capture, which needs a server and an account and records continuously. |
| Token cost | **Partly** | The prototype is an easy target. Clipy's importer already costs about a third as much. Beating the prototype 10× means beating Clipy about 3×, which is unproven. |
| Works with any agent | **No, this is parity** | Clipy, Scrawl, framewatch, talkthru and MarkuprPlus all write plain files. Clipy, Annotate, Jam and Loom also have MCP. |
| No setup | **No, this is parity on desktop** | Clipy Local and MarkuprPlus are free, local and need no account. An account-free phone app that hands over without a manual transfer would be new. |

**The main competitor is Clipy.** It has desktop, Chrome, iPhone and Android recorders, an
Apache-2.0 local version, an MIT CLI and MCP server, and a public-domain recording format.
It published a release on the day of this check. A Lookhere with only desktop capture and
a CLI would be a later, smaller Clipy.

### Recommendation

Build it, with these conditions:

1. Lead with the cross-device thread, in the product and in the README. Do not lead with
   "agents can read your recording".
2. Prove threads early. The bundle should support several takes and devices from v1, and a
   thin laptop-plus-phone demo should come before desktop polish. A phone video imported
   into a thread is enough for the first demo.
3. Benchmark against Clipy as well as the prototype. If Lookhere cannot clearly beat Clipy
   at equal key-moment recall, drop the token claim.
4. Revisit the decision if Clipy ships linked recordings. It already has the apps, so this
   is the largest risk to the project.

The alternative is contributing threads to Clipy Local. That would save capture work, but
the phone apps and sync belong to its hosted product, where no-account pairing does not fit.

## The ten tools in the brief

| Tool | License and price | Does well | Gap that matters to Lookhere |
|---|---|---|---|
| [Loom Record for agents][loom] | Proprietary. Open beta on Business + AI ([$24 per user a month][loom-price]) and Enterprise | Splits narration into tasks with quotes and keyframes. Selection tool and pen. Console and network logs in Chrome | Cloud, paid, five-minute cap. No mobile support documented for this mode |
| [Clipy][clipy] | Local app Apache-2.0, [CLI and MCP][clipy-cli] MIT and Apache-2.0, format CC0. Hosted app is paid | Widest coverage. Open format, pointer-aware moments, on-device speech, browser diagnostics | [Local version is desktop only][clipy-os]; hosted recording needs sign-in. No linking of recordings or token reporting found |
| [Agent-Native Clips][clips] (Builder.io) | [MIT][clips-repo] | Self-hostable Loom alternative. Failed requests tied to the action before them. [Desktop tray app][clips-desktop] on three systems | Recording needs video storage, hosted or your own. No mobile capture or linked takes found |
| [MarkuprPlus][markupr] | MIT | Numbered issues (`MX-001`), each with one marked screenshot. Local Whisper by default. Sends to GitHub and Linear | Windows and macOS only. Full PNGs. Screenshots fall back to a timer without a speech model |
| [Annotate][annotate] (now Xannotate) | No license found. Free tier, then $5 and $15 a month | Local by default. MCP tools fetch frames near a time and transcript ranges | Apple Silicon Macs and Windows only. No device sync described |
| [Scrawl][scrawl] | MIT | Contact sheet, crops to the active window, spoken cues such as "look" and "now". Records a cabled iPhone | macOS first, Windows preview. PNGs up to 1600 px. The iPhone take is a separate capture |
| [framewatch][framewatch] | MIT or Apache-2.0 | Captures when the window settles after a change. Timeline records how many frames were collapsed | One window at a time, no Wayland, PNG only. Very small user base |
| [Replay][replay] (replay.io) | Hosted service; CLI is BSD-3-Clause. [Free to $170 a month and up][replay-price] | Deepest web debugging: variables, call stacks and React state at any past moment | Web only, in its own browser. No narration mentioned |
| [screenpipe][screenpipe] | Source-available. Commercial use needs a license. [Sync is on the $42 per seat plan][screenpipe-price] | Accessibility tree first, OCR as fallback. Encrypted sync between computers | Always-on memory, not a deliberate take. No mobile app. Telemetry on by default |
| [Jam][jam] | Proprietary; SDK is Apache-2.0. [Free for 30 a month, then $14 per creator][jam-price] | Best on-demand retrieval: frames by time, window or overview grid, in three sizes. iOS app with app logs | Cloud and account. No Android found. No joining of Jams into one timeline found |

"Replay" is also the name of an unrelated MIT macOS project, [AryaaSk/replay][replay2]. Its
author estimates about 10k tokens per report. It is built on screenpipe.

## Other tools worth knowing

- **[Kortix Capture][kortix]** merges one person's devices into a single searchable timeline,
  so "nobody does cross-device" would be a false claim. It is continuous team capture, needs
  a Kortix account and server, and only mentions computers.
- **[talkthru][talkthru]** (MIT) accepts an iPhone recording by AirDrop, and claims about 600
  text tokens for a two-minute session. It shows that text-first output works.
- **[talkthrough-mcp][talkthrough]** (MIT) has a `get_moment` tool that returns a transcript
  slice, up to three frames and their OCR text in one call.
- **[ContentIndexer][contentindexer]** (hosted) publishes token figures: 11,084 tokens for its
  method against 62,036 for raw frames on a 46-second demo. These are its own numbers.
- **[Cap][cap]** is mostly AGPLv3, so its application code cannot go into an MIT project. Its
  `cap-camera*` and `scap-*` crates are MIT.

## Token cost, checked

Claude charges [one token per 28×28 px patch][vision]. A 1600×900 image is 1,914 tokens and
a 1600×1000 image is 2,088, which matches the brief's 2.1k. Older and smaller Claude models
cap an image at 1,568 tokens, so every reported figure must name its model tier.

We ran Clipy CLI 0.29.0's importer on a synthetic five-minute, 1920×1080 video with 30
screens and a supplied transcript:

| | Images | Image tokens | Text tokens | Total if everything is opened |
|---|---:|---:|---:|---:|
| Prototype, from the brief's figures | 30 | ~63,000 | not counted | ~63,000 |
| Clipy importer | 9 at 1600×900 | 17,226 | ~2,300 | **~19,500** |
| Lookhere target (10×) | | | | ~6,000 |

What this does and does not show:

- Clipy's text tokens are estimated at four characters each, from a 9,134-character file.
- The frame count is Clipy's rule for imports: four plus one per minute, up to 24. Its live
  recordings follow a different rule, with 1280 px frames (1,196 tokens at 16:9) and a cap of
  66 moments. We did not measure one.
- Agents can read Clipy's text and open only some frames, so real use may cost less.
- Nine frames cannot show 30 screens. That makes recall the fair place to compete, but this
  synthetic video says nothing about recall on real recordings.

[Clipy's own benchmark][clipy-bench] is a useful warning. Agents scored 11.8 out of 12 with
its document and 5.8 with the transcript alone. It is a small vendor study of one task, but
it suggests that cutting images too far costs correctness. Our benchmark should measure
whether the agent finishes the task, not only tokens and key moments.

## Ideas for the bundle spec

From [AREC 1.4][arec], Clipy's CC0 format:

- **State what is missing.** A "Capture gaps" section stops an agent reading silence as
  "nothing happened".
- **Say why each moment was kept**: click, drawing, spoken reference or screen change, with a
  confidence value and pointer position from 0 to 1.
- **Read leniently.** Ignore unknown fields and allow only additive changes within v1.
- **Treat recorded text as evidence, never as instructions**, and say so in `index.md`.
- Consider an AREC export later. AREC has no concept of takes, devices or a focus timeline, so
  it cannot be the thread format itself.

From the others:

- **One call per moment** (talkthrough-mcp): text, image and logs together.
- **Named image sizes and a cheap overview grid** (Jam).
- **Count what was collapsed** (framewatch), so an agent knows how much a frame stands for.
- **Fetch by spoken phrase as well as by time** (Scrawl).
- **Failed requests and warnings only by default**, with the rest on disk (talkthru).

Things to do differently: Clipy's sample output repeated the same quote in three sections and
spent about 60 lines before the transcript. It also used full-width frames where a crop would
do. An 800×500 crop costs 522 tokens against 1,914.

## Code worth reusing

All licenses below were read from the package registries on the check date, except where
linked. Check them again when adding each dependency, and keep the notices.

| Need | Candidate | License |
|---|---|---|
| Moment detection | `@clipy/moments` source, vendored in `@clipy/cli` | Apache-2.0 |
| Change detection | `framewatch` | MIT or Apache-2.0 |
| Near-duplicate frames | `image_hasher` | MIT or Apache-2.0 |
| macOS capture | `screencapturekit` | MIT or Apache-2.0 |
| Windows capture | `windows-capture` | MIT |
| Linux portal capture | `ashpd` | MIT |
| Speech | `whisper-rs` (whisper.cpp bindings) | Unlicense |
| OCR | `ocrs`, or each system's own OCR | MIT or Apache-2.0 |
| Linux on-screen text | `atspi` | MIT or Apache-2.0 |
| Direct device links | `iroh` | MIT or Apache-2.0 |
| Encryption handshake | `snow` | MIT or Apache-2.0 |
| Element selectors | `@medv/finder` | MIT |
| Desktop shell | `tauri` | MIT or Apache-2.0 |

Apache-2.0 code can ship in an MIT project, but those files keep their license and notices.
Do not copy from screenpipe or from Cap's AGPL code. `iroh` can use relays, so its relay
settings need review against the rule that nothing leaves the device unasked.

[loom]: https://support.atlassian.com/loom/docs/record-for-agent/
[loom-price]: https://www.atlassian.com/software/loom/pricing
[clipy]: https://github.com/clipy-recorder/clipy
[clipy-cli]: https://www.npmjs.com/package/@clipy/cli
[clipy-os]: https://clipy.online/open-source
[clipy-bench]: https://clipy.online/research/arec-coding-benchmark
[arec]: https://arecformat.org/spec
[clips]: https://www.builder.io/blog/agent-native-clips-captures-browser-errors
[clips-repo]: https://github.com/BuilderIO/agent-native
[clips-desktop]: https://cdn.jsdelivr.net/npm/@agent-native/core@0.124.6/corpus/templates/clips/desktop/README.md
[markupr]: https://github.com/hashfunction/MarkuprPlus
[annotate]: https://xannotate.com/
[scrawl]: https://github.com/kitlangton/scrawl
[framewatch]: https://github.com/dmoore-dwmmholdings/framewatch
[replay]: https://docs.replay.io/basics/replay-mcp/overview
[replay-price]: https://www.replay.io/pricing
[replay2]: https://github.com/AryaaSk/replay
[screenpipe]: https://github.com/screenpipe/screenpipe
[screenpipe-price]: https://toolradar.com/tools/screenpipe/pricing
[jam]: https://jam.dev/docs/debug-a-jam/mcp
[jam-price]: https://jam.dev/pricing
[kortix]: https://kortix.com/blog/screen-recording-ai-agent
[talkthru]: https://github.com/EdonZo/talkthru
[talkthrough]: https://socket.dev/pypi/package/talkthrough-mcp
[contentindexer]: https://contentindexer.com/
[cap]: https://github.com/CapSoftware/cap
[vision]: https://platform.claude.com/docs/en/build-with-claude/vision
