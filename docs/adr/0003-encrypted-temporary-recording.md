# 3. The raw recording is held encrypted and then discarded

Status: proposed, **needs Richard's approval**, 2026-12-27

## Problem

The brief says to redact before anything is written to disk. Speech recognition, OCR and frame selection work after or behind the live recording, and a long recording does not fit in memory, especially on a phone. Something has to be stored before it is redacted.

## Decision

- While recording, raw audio and video go to a temporary file encrypted with a random key that exists only in memory. If the app stops, the file cannot be read.
- When the bundle is ready, the key and the file are deleted.
- Everything readable on disk has been through redaction.
- Keeping the original video is a separate setting, off by default, with a warning that it is not redacted.
- Imported videos are the user's own files and are left alone.

On iOS the recorder and the app are separate processes, so the key is shared through the system keychain and deleted afterwards.

## Cost

A crash during recording loses that recording. The alternative, a key that survives a restart, would allow recovery but leaves readable unredacted video on disk in practice.
