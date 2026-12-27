# 4. Sync through each person's own cloud, starting with Google Drive

Status: proposed, 2026-12-27. Direction set by Richard; details for review.

## Decision

Lookhere runs no storage or relay. Devices exchange takes through a cloud account the user already has. **Google Drive is in the first release.** Dropbox, OneDrive and iCloud can follow behind the same small interface: put, get, list, delete.

- **Optional.** Recording and handing over on one device needs no sign-in. The app offers "Connect Google Drive" when someone first wants a second device.
- **Encrypted before upload.** Google sees file sizes, times and random names. It does not see content.
- **The key never goes to Google.** The first device makes a key and shows it as a QR code; the next device scans it. Signing in to the same Google account is not enough to read takes, so a stolen Google password does not expose them.
- **Temporary.** A take is deleted from Drive once every connected device has it, or after 30 days. Drive is a mailbox, not a library.
- **Same account.** In version 1 all devices use one Google account. Sharing between people means attaching a file.

If every device is lost, so is the key. Takes still on Drive cannot be recovered. The app says so when connecting.

## Access we ask for

One permission, `drive.file`: files Lookhere itself creates, or that the user picks for it. It cannot list or read anything else in the person's Drive.

It also cannot see a video the user saves to a "Lookhere" folder with the Drive app, because Lookhere did not create that file. The phone handoff below is designed around this.

Google also offers a hidden app folder (`drive.appdata`). We prefer a visible "Lookhere" folder, so people can see and delete what is there.

Each surface has its own client ID in one Google project. Google describes a grant as trust in the whole application, across the project's clients. **We still need to test that a file made by the phone page is visible to the desktop app**, because the whole design depends on it. This is the first thing to try.

## Adding a phone recording without an app

1. The laptop shows a QR code. It holds a web address and, after the `#`, a one-time key.
2. The phone's browser opens a page and asks the user to sign in to Google, unless they already are.
3. The user picks the screen recording. The page encrypts it and uploads it to their own Drive.
4. The laptop finds it, downloads it and deletes it from Drive.

The page is a static file with no server behind it, so ordinary free web hosting is enough. The video goes from the phone to Google and never to us.

Trade-offs:

- The phone must use the same Google account, and needs Drive space for the video while it is in transit. A free account's space is shared with Gmail and Photos.
- The page must stay open until the upload ends. Phone browsers may stop it if the screen locks.
- The page is code we publish. If the site were taken over, it could steal a key.
- Without Google, the user can move the video by AirDrop, Quick Share or cable and import it. A same-Wi-Fi page served by the laptop is possible, but browsers do not treat it as secure, so it is not in the first release.

## What Google requires

| Requirement | Detail |
|---|---|
| Review level | `drive.file` is non-sensitive, so it needs only basic checks and no paid security assessment |
| Home page and privacy policy | Public, on a **domain Richard owns**, verified in Google Search Console |
| Brand check | Needed to show Lookhere's name and logo at sign-in. Usually minutes, otherwise 2 to 3 business days |
| Separate projects | One for testing and one for production |
| Client credentials | Google forbids committing them to a public repository, so release builds add them. People building their own copy create their own |

**Before launch**, a project in testing mode allows 100 named testers, shows a warning, and signs them out every 7 days. That is enough for development and a small beta.

**What Richard must set up**, when we reach it: a Google Cloud project, the domain, the two pages (we write them), and pressing "Publish". Claude cannot do these without the account.

Work and school accounts may block outside apps. Those users keep local handoff and import.

## Cost and limits

- **Hosting for Richard: nothing**, beyond the domain. Google says projects on the Standard tier never incur charges. A paid tier starts on 1 April 2027 and we would not join it.
- **There is a shared speed limit** of 1,000,000 units a minute across all users. Listing files costs 100 units and checking one known file costs 5. So devices check one small "what's new" file, only while a thread is active. At one check every 10 seconds, that allows about 33,000 devices at the same moment. Listing instead would allow about 1,600.

## Alternatives

- **A service we host**, proposed in the previous draft. It would remove the Google sign-in and give working links, for an estimated $5 to $80 a month up to 100,000 users. It also makes Richard responsible for abuse reports and outages. Richard prefers people's own cloud.
- **Same Wi-Fi only.** No account at all, but fails across networks. It comes in M4 as a faster path, not the only one.
- **Puter, remoteStorage or Solid.** Close to the vision, but most people would need a new account.

If this works well, the storage interface and its connect flow could become a separate open-source library: one "connect your cloud" button for any app. Keep it separable, and do not build it until Lookhere needs a second provider.

## Sources

[Drive permissions](https://developers.google.com/workspace/drive/api/guides/api-specific-auth), [app folder](https://developers.google.com/workspace/drive/api/guides/appdata), [Drive limits and tiers](https://developers.google.com/workspace/drive/api/guides/limits), [brand check](https://developers.google.com/identity/protocols/oauth2/production-readiness/brand-verification), [testing mode](https://support.google.com/cloud/answer/15549945), [OAuth policies](https://developers.google.com/identity/protocols/oauth2/policies), [cross-client identity](https://developers.google.com/identity/protocols/oauth2/cross-client-identity).
