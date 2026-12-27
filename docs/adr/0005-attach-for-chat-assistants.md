# 5. Chat assistants get an attachment, not a link

Status: proposed, 2026-12-27. Direction set by Richard; **the file format is open until tested**.

## Decision

- **An agent on the same computer** gets the bundle's path, as before.
- **A chat assistant** gets one file to attach, with the summary first and detail available when a question needs it. On a phone this is the Share button; on a laptop, drag or copy.
- **No links in the first release.** They need hosting that everyone can reach, and an assistant that only downloads a page cannot unlock an encrypted one.

## What we know and do not know

An earlier draft assumed chat assistants only read everything at once. **That was not established, and is probably wrong for some of them.** Assistants that run code can open a zip, read the index and fetch one image when asked.

| Assistant | What we found | Confidence |
|---|---|---|
| Claude | Its apps can run code, on all plans. Reports disagree on whether chats accept a zip | Test |
| Gemini | Help page: accepts a zip of up to 10 files and 100 MB | Documented; not tested by us |
| ChatGPT | One third-party guide says it does not unpack zips; others describe it doing so | Conflicting; test |

So the format is decided by trying it. A sample from the benchmark recording comes in three forms: a zip of 10 files, the full bundle as a zip, and one PDF. The test asks for a fact found only in a small image, a fact found only in a whole screen, and a fact that is missing, to see whether the assistant looks, digs or guesses.

## The working proposal

A zip of at most 10 files:

```
index.md          the same index, with paths for this file
look/<id>.png     every look image, up to 6
screens/<id>.png  whole screens for up to 3 moments
```

- **It must stay affordable even if everything is opened.** The sample costs about 2,070 tokens for the index and look images, and about 6,070 for all of it, within the 6,400 target.
- It says which moments have no whole screen, and how to ask for one. "Add more detail" in the app then makes a second file for that moment.
- PNG rather than WebP, because PNG is the safer choice for tools we do not control.
- If an assistant cannot open zips, the app offers the PDF instead.

## Trade-offs

- An attachment is a snapshot, and more recording means attaching again.
- It cannot be withdrawn. It stays with the assistant's company under that company's rules.
- The user attaches by hand each time.

Sources: [Claude file creation](https://support.claude.com/en/articles/12111783-create-and-edit-files-with-claude.md), [Gemini uploads](https://support.google.com/gemini/answer/14903178), [a ChatGPT file guide](https://fileuploadgpt.com/blog/chatgpt-file-types-supported.html).
