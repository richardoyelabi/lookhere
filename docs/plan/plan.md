# M0 plan

Status: **draft for Richard's review**, revised 27 December 2026. Nothing beyond the drafts in this pull request gets built until the decisions at the end are made.

## What changed in this revision

Richard wants Lookhere completely free, with syncing through each person's own cloud rather than one he hosts, and Google Drive in the first release.

- **No server of ours.** Takes are encrypted and pass through the user's own Google Drive. Hosting costs Richard nothing beyond a domain. See [ADR 4](../adr/0004-sync-through-your-own-drive.md).
- **Recording needs no account.** A Google sign-in is needed only to join a second device.
- **Phones can join without an app.** Scan a code on the laptop, sign in to Google in the phone's browser, pick the screen recording.
- **Chat assistants get an attachment.** There are no links in the first release. A sample is ready to try, and its results decide the format. See [ADR 5](../adr/0005-attach-for-chat-assistants.md).

## What M0 delivers

A contributor can clone the repository, run one command and see the token benchmark score the prototype against a fixed set of recordings, with the bundle spec and stack agreed.

| Item | State |
|---|---|
| Prior-art research | Done, in its own pull request |
| Bundle spec, schema and worked example | Drafted here |
| Stack, privacy, sync and sharing decisions | Drafted here, in [docs/adr](../adr) |
| Prototype baseline | Measured on one recording, see [benchmark](../../benchmark/README.md) |
| CI | Tests the spec, the example and the estimator |
| Five more benchmark recordings | After approval |
| Benchmark as a CI gate | After approval |
| Rust workspace that builds on Linux, macOS and Windows | After approval |

## What the baseline says

A five-minute recording costs an agent **64,008 tokens** with the prototype: 30 images at 2,088 tokens each, plus about 1,400 tokens of text. The images are 98% of it. It pictures 10 of 11 key moments.

The brief's estimate of 60k was right. The [benchmark page](../../benchmark/README.md) has the method and its limits, including that this is one synthetic recording.

## Proposed targets

For a five-minute recording on Claude's high-resolution tier, counting the index and every image it asks the reader to open:

| Measure | Target | Prototype today |
|---|---:|---:|
| Tokens to read the handoff | **at most 6,400** | 64,008 |
| Tokens for `index.md` alone | at most 2,000 | 1,368, but not usable alone |
| Key moments found | **all** | 10 of 11 |
| Growth allowed in one pull request | 5% per recording | |

- **Why 6,400.** It is the 10× asked for. The hand-assembled example comes to about 2,100, which leaves room for software choosing less well than a person. Once M1 has real numbers, lower the limit to what it achieves.
- **"Found"** means a moment inside the expected time window whose line contains the expected text, or whose look image covers the expected region.
- **On smaller Claude models** images are capped, so the prototype costs 47,868 there and the same target is a 7.5× cut.
- **Against Clipy**, the closest competitor, 6,400 is about a third of the 18,253 its importer costs on this recording, which pictured 3 of 11 moments.
- **Fewer tokens must not mean worse answers.** A second score asks a model questions about each recording and checks its answers against the script. It runs on demand rather than on every pull request, because it costs money.

## Remaining M0 work

These four can run in parallel.

1. **Recordings.** Add five fixtures: a non-developer documenting a task; a dense desktop app with small text; scrolling and video playing; a dev-mode session with noisy logs; and a laptop take followed by a phone take. One should be a real recording Richard is happy to publish.
2. **Benchmark gate.** Score any bundle against a fixture, compare with stored results, fail CI on a missed moment or a regression. Add Clipy as a second baseline.
3. **Estimator.** Move it to Rust with a pluggable interface. Calibrate text against Claude's token counter.
4. **Workspace.** Rust crates, formatting, linting and tests on three systems, contributor guide.

Done when CI runs all six fixtures on the prototype and publishes the table.

## Later milestones, and what can run in parallel

One change to the brief's order: **prove threads in M1, not M4.** Joining takes across devices is the strongest reason for Lookhere to exist, according to the prior-art research, so it should not wait behind three apps. In M1 this needs no pairing: import a laptop recording and a phone recording and get one bundle. **Drive sync is also in M1**, first in the CLI, so the riskiest assumption is tested early and every later surface gets it from the start. M4 becomes automatic joining and the faster same-Wi-Fi path.

| Milestone | Parallel tracks | Must come first | Demo |
|---|---|---|---|
| **M1** Core and CLI | (a) video, speech and OCR input; (b) moment detection and cropping; (c) bundle writer, `show`, `find` and MCP; (d) redaction; (e) Drive sync and the phone page | The event types; a check that files from one Google client are visible to another | A phone video sent through Drive joins a laptop video as one thread, under the token target |
| **M2** Desktop | (a) macOS; (b) Windows; (c) Linux; (d) tray, hotkey, review screen and first-run dev mode question; (e) Connect Google Drive, scan-to-add phone, attachment export | Capture interface from M1; attachment test results; Google production setup | Record on the laptop, scan a code to add the phone's video, hand it to an agent or a chat |
| **M3** Extension | (a) Chromium capture; (b) Firefox capture; (c) page events and web dev mode | WebAssembly build of the core | Report a web bug with its failed request |
| **M4** Automatic threads | (a) takes join the active thread by time; (b) same-Wi-Fi transfer; (c) moving takes between threads; (d) a second cloud provider if wanted | Security review of the encryption | Laptop and browser takes join on their own |
| **M5** Mobile | (a) iOS; (b) Android | M4's protocol | Start on the laptop, finish on the phone |
| **M6** Deeper dev mode | (a) desktop logs; (b) Android logs; (c) JavaScript SDK; (d) iOS logs | Log format from M3 | An app crash lined up with what was said |
| **M7** Release | (a) installers and signing; (b) store listings; (c) docs site | Accounts and certificates | A non-developer installs all three and hands over one thread |

M2 and M3 can overlap once M1's core is stable. M5's capture work can start during M4.

Not testable in CI: iOS and Android on real hardware, global hotkeys, permission prompts, and real microphones. Each release needs a short manual checklist for these.

## Decisions for Richard

Settled in discussion: people's own cloud instead of a hosted one, Google Drive in the first release, and attachments instead of links for chat assistants.

| # | Decision | Recommendation |
|---|---|---|
| 1 | Token targets | Approve 6,400 tokens with every key moment found, tightened after M1. It covers attachments too |
| 2 | Milestone order: laptop and phone in one thread, with Drive sync, in M1 | Yes. It tests the main idea and the Google setup before any app exists |
| 3 | Hold the raw recording in an encrypted temporary file while it is processed ([ADR 3](../adr/0003-encrypted-temporary-recording.md)) | Yes. "Redact before anything is written to disk" is not workable to the letter for long recordings; this keeps anything readable redacted |
| 4 | An Anthropic API key for the benchmark | Yes, with a low spending limit, stored as a repository secret. Only published test recordings are sent. Without it, text counts stay estimates and answer quality goes unmeasured |
| 5 | Buy a domain, and reserve `lookhere` on PyPI and npm | Yes. Google requires a home page and privacy policy on a domain Richard owns before a public release |

**One thing to do:** try the sample attachment in the assistants you use.

**Needed at the start of M1:** a Google Cloud project in testing mode, created by Richard. The steps will be written out then.

Not needed yet: store accounts. Apple's comes first, for signing in M2, at $99 a year.
