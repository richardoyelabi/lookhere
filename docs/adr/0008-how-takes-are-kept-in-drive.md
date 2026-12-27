# 8. How takes are kept in Drive

Status: accepted, 2026-12-27. Not yet tried with a real Google account.

## Decision

```
Lookhere/
  Slow orders/                       a thread
    2026-12-27 09.00 laptop/         a take, as a bundle of its own
      index.md  look/  screens/  thread.json
    2026-12-27 09.18 Pixel 9/
```

- **The folder a take is in is its thread.** Moving a take moves its folder, and renaming a thread renames a folder. There is no separate list that two devices could disagree about.
- **Joined bundles are made on the device that asks.** They are not kept in Drive.
- **A take counts as saved once its `thread.json` is there.** It is uploaded last, so other devices never see half a take. What a cut-off try left behind goes to Drive's trash the next time that take is saved.
- **The take's ID, times and a digest of its content are properties on `thread.json`.** Two searches are enough to list everything without opening files. Take IDs are short and can repeat over years, so a take is recognized by ID and start time together.
- **A take joins the nearest thread within 30 minutes**, before or after, because a phone video can be added late. Recordings made into one bundle stay together.
- **There are two ways to save.** `save` never replaces a take, so an old copy cannot bring back what the user deleted on another device. `update` is for right after the user edited a take. The old copy goes to Drive's trash, which Google empties after 30 days.

## Signing in and picking a phone video

Google's [picker for desktop apps](https://developers.google.com/workspace/drive/picker/guides/desktop-mobile-picker) is the sign-in page with a few extra parameters. It returns the IDs of the picked files together with the sign-in, so picking a first video also connects Drive.

The key to the user's Drive is a file only they can read, as Google's own command line tool does it. Disconnecting deletes that file. It does not ask Google to withdraw access, because that would disconnect the user's other devices too.

## To check with a real account

- The picker shows videos that another app put in Drive, and Lookhere can then download them.
- A second computer sees what the first one saved.
- A take can be read back right after it is saved. Google may take a moment to list new files.
