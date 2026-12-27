# 4. Join devices through the user's own Google Drive

Status: accepted, 2026-12-27

## Decision

There is no Lookhere server and no Lookhere account. Someone who wants recordings from two devices joined connects their own Google Drive. Each device saves its takes in a **Lookhere** folder there and picks up the others. Recording on one device needs no sign-in.

**Phones, before there is a phone app:** record the screen with the phone's own recorder and share the video to Drive. On the laptop, choose **Add from Drive** and pick it. Any other way of getting the file to the laptop works too.

That needs one permission, `drive.file`. It covers files Lookhere made and files the user picks, and nothing else in their Drive. It is also why the user has to pick the phone's video: Lookhere cannot see files other apps put there. Google provides the picker for desktop apps.

## Files in Drive are plain

Richard chose this on 27 December 2026. It replaces the brief's end-to-end encrypted sync.

| | Plain files in Drive | Encrypted by Lookhere |
|---|---|---|
| Who can read them | The user, and technically Google | Only the user's connected devices |
| Opening or sharing from Drive | Works | Does not work |
| Adding a device | Sign in to Google | Sign in, then also copy a key by scanning a code |
| Losing every device | Files are still there | Files cannot be recovered |
| Phone video shared to Drive by hand | Same as the rest | Still not encrypted |
| The brief | Departs from "end-to-end encrypted" | Matches it |

Plain files are simpler to use and to build. The app must say, when connecting Drive, that Google stores the files and could technically read them. Encryption could be added later for new takes, as a step before upload.

## What Google asks for

- **To build and try it:** a free Google Cloud project in testing mode. Up to 100 named people can use it, and they sign in again every 7 days.
- **To release it:** a home page and privacy policy on a domain Richard owns, a separate project, and a basic check that usually takes minutes to 3 days. No paid security review.
- Client credentials cannot be in the public repository, so release builds add them.

How takes are laid out there is in [8](0008-how-takes-are-kept-in-drive.md).

To test first: that a file made by one Lookhere app is visible to another in the same Google project. Google's documentation suggests so.

Other clouds, same-Wi-Fi transfer and share links are left out until someone needs them.

Sources: [permissions](https://developers.google.com/workspace/drive/api/guides/api-specific-auth), [picker for desktop apps](https://developers.google.com/workspace/drive/picker/guides/desktop-mobile-picker), [testing mode](https://support.google.com/cloud/answer/15549945), [brand check](https://developers.google.com/identity/protocols/oauth2/production-readiness/brand-verification), [policies](https://developers.google.com/identity/protocols/oauth2/policies), [one project, several apps](https://developers.google.com/identity/protocols/oauth2/cross-client-identity).
