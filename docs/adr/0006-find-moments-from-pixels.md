# 6. Find moments in videos from pixels and speech

Status: accepted, 2026-12-27

## Decision

A video file has no clicks or app names, so moments come from what can be seen and heard:

1. **The screen settles into something new.** Small gray copies are compared five times a second. When a change stops moving, the text before and after is compared, and the line says what appeared, changed or went.
2. **The pointer rests while someone talks.** The pointer is found by its movement: a small thing leaves one place as it arrives in another. The line says what text it was on, never that it clicked.
3. **Someone keeps talking and nothing changes.** The bundle shows what they were looking at.

Each moment gets a score. Lines, crops and whole screens are then bought in that order until the token budget is spent, so a bundle cannot go over it.

## What we took from Clipy

[Clipy](https://github.com/clipy-recorder/clipy/blob/main/docs/moments.md) documents its rules well, and we adopted three ideas: a pointer is resting if it stays within 28 pixels for 0.9 seconds, a rest is dropped when something stronger happens during it, and the bundle says why moments were kept and what is missing.

We copied no code. Its moment rules need live clicks and pointer positions. Its speech code downloads a prebuilt library while building, where the whisper.cpp package we already planned does not.

## Limits

- Pointer tracking can lose the pointer during a large change, or when it is the same color as what is under it. It then says nothing until it is sure again.
- The thresholds were tuned on the three benchmark recordings. Real recordings will show where they are wrong.
- Live recording will have real clicks and pointer positions, and should use them instead.
