# 4. A small free cloud service that cannot read what it carries

Status: proposed, **needs Richard's approval**, 2026-12-27

## Context

Richard wants Lookhere to be completely free and frictionless, and accepts that this needs some cloud. The brief treated a relay as a fallback to ask about later. Everything else in the brief still holds: no account, end-to-end encryption between devices, and nothing sent unless the user sends it.

## What needs the cloud

| Job | Cloud? | Why |
|---|---|---|
| Recording, speech, moment detection, redaction | No | Runs on the device. This is also what keeps the service cheap |
| Handing a bundle to an agent on the same computer | No | The agent opens the folder |
| Pairing | Yes, briefly | Two devices need somewhere to meet when they cannot see each other on the local network |
| Syncing takes between paired devices | When needed | Direct over the LAN when both are awake and reachable. Otherwise the take waits in the cloud, because phones sleep, and office and guest networks often block device-to-device traffic |
| **Phone drop**: sending a phone's own screen recording to the laptop with no app | Yes | The laptop shows a QR code, the phone's browser opens it, the user picks the video |
| A link for an agent or person elsewhere | Yes | See [ADR 5](0005-links-for-agents.md) |
| Library, backup, search, accounts | Not offered | They would need long storage and identity, which is where cost and risk grow |

## Decision

Run one shared service that stores **encrypted packages for a short time**, and nothing else.

- **What it can see:** package sizes, times, IP addresses and random IDs. It has no names or email addresses. Synced takes and phone drops are encrypted with keys it never receives.
- **Consent.** Pairing is a standing choice: the pairing screen says that takes will sync between these devices, encrypted, sometimes through the cloud, with a switch for LAN only. Links are made one at a time.
- **Expiry.** A synced take is deleted when every paired device has it, or after 7 days. A phone drop is deleted when received, or after 24 hours. A link lasts 7 days unless the user picks less.
- **Self-hosting.** The service is in this repository, and one setting points the apps at another copy. It runs on Cloudflare Workers with R2 storage, or on Node with a local disk.

It is a mailbox, with no live device-to-device tunnel. Apps check for new takes while a thread is active and when they are opened. That keeps it to one simple kind of request, and it avoids paying for idle connections.

## What it costs

Cloudflare, prices read 27 December 2026, using R2's price from 1 January 2027. **R2 does not charge for downloads**, which is why it suits this. Run `python tools/cloud_cost.py` to repeat or change the sums.

| Active users a month | Expected use | Heavy use |
|---:|---:|---:|
| 1,000 | $5 | $8 |
| 10,000 | $8 | $40 |
| 100,000 | $77 | $462 |
| 1,000,000 | $834 | $4,686 |

- *Expected* is 15 packages a month per person at 5 MB, each kept the full 7 days, plus 500 calls to the service.
- *Heavy* is 45 packages at 15 MB and 1,500 calls.
- **These usage figures are guesses.** The worked example's bundle is 0.6 MB, and real screens will be larger.
- Phone drops send raw video, so they are bigger. If each user sent two 200 MB videos a month, each kept a full day, that adds about $50 at 100,000 users.
- Until launch, Cloudflare's free tier probably covers testing.

Costs outside the cloud are larger at the start:

| Item | Cost | Needed for |
|---|---|---|
| Apple developer membership | $99 a year; individuals cannot get the waiver | Mac signing, iPhone app |
| Google Play registration | $25 once, plus a 14-day test with 12 people for new personal accounts | Android app |
| Windows signing | $0 through SignPath's open source program if accepted, or $9.99 a month from Microsoft, which accepts individuals only in the US and Canada | Installs without a warning |
| Domain name | Not priced yet | Links and downloads |

## Who pays

Richard, at first. At launch that is about **$5 a month** plus the fees above. Users never do, and there are no ads and no paid tier. Two ways to reduce it: Cloudflare's open source program gives credits to projects run on a non-profit basis, and donations are possible.

## Keeping it affordable

- **Our own daily limit.** The service counts bytes and packages for the day and refuses new ones past a budget. Cloudflare can cap spending on Workers, but R2 only offers alerts, so we cannot rely on the provider for this.
- **When the limit is reached, the app still works.** Recording, local handoff, LAN sync and saving a file carry on. The app says the free service is busy and offers those.
- **Limits per device:** 50 MB per package, 500 MB per phone drop, and a daily total. Exact numbers are set from beta use.

## The real risk is abuse

Anonymous encrypted file hosting attracts it. Mozilla shut down Firefox Send in 2020 after people used it to spread malware and phishing. We reduce the appeal:

- Links open only in Lookhere's viewer or command line, which show bundles and refuse to download arbitrary files.
- Links expire, and have a cap on opens.
- Uploads are rate limited by address.
- Each link page has a report button, and a reported link can be removed by ID without reading it.

None of this stops a determined person. **Someone has to answer reports**, and that time is likely to cost more than the hosting. If it becomes too much, links can be turned off while pairing and sync stay on.

## Alternatives

- **No cloud.** Free and private, but phones on other networks cannot join, and there are no links.
- **A rented server.** Hetzner includes 20 TB of traffic in Europe and could carry this load, but someone must patch and watch it. The self-hosted version runs there, so moving later is possible.
- **The user's own Google Drive or iCloud.** No cost to us, but needs a sign-in, and does not join an iPhone to a Windows laptop cleanly.
- **A paid tier for heavy users.** Richard has ruled it out.

## Sources

[R2 prices](https://developers.cloudflare.com/r2/pricing/), [Workers prices](https://developers.cloudflare.com/workers/platform/pricing/), [spending limits](https://developers.cloudflare.com/billing/manage/spend-management/), [Cloudflare open source program](https://www.cloudflare.com/lp/project-alexandria), [Apple fees and waivers](https://developer.apple.com/help/account/membership/fee-waivers/), [Google Play fee](https://support.google.com/googleplay/android-developer/answer/6112435) and [testing rule](https://support.google.com/googleplay/android-developer/answer/14151465), [SignPath terms](https://signpath.org/terms), [Microsoft signing summary](https://klarseal.com/compare/azure-artifact-signing-vs-ev-code-signing/), [Hetzner traffic](https://egresscost.com/hetzner/), [Firefox Send](https://support.mozilla.org/kb/what-happened-firefox-send).
