# 3. On desktop, the raw recording stays in memory

Status: accepted, 2026-12-27

The brief says to redact before anything is written to disk. So the desktop app keeps the compressed recording in memory, makes the bundle from it, and then lets it go. This replaces an earlier idea of an encrypted temporary file.

- Screen recordings compress well. At 2 megabits a second, five minutes is about 75 MB and an hour about 900 MB.
- The app stops at 1 GB, which is hours at five pictures a second, and makes the bundle from what it has.
- A crash loses the recording.
- The operating system may move memory to disk when it runs short. We accept that.

"Keep the original video" can be a later option, off by default. Phones have less memory and need their own answer when we get there.
