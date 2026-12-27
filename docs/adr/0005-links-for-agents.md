# 5. Sealed links by default, readable links by choice

Status: proposed, **needs Richard's approval**, 2026-12-27

## Problem

A link is the easiest handoff, and an encrypted link has to be decrypted by somebody. Agents differ in whether they can:

| Reader | Can it decrypt? |
|---|---|
| A person in a browser | Yes. The page does it |
| An agent that can run commands (Claude Code, Codex, Cursor) | Yes, with our command-line tool |
| A chat assistant that can only fetch a web page | **No.** Claude's web fetch tool does not run JavaScript, and tests by others found the same for OpenAI's and Cursor's |

So no link is both unreadable to our server and readable by every agent. We have to choose per link.

## Decision

**Sealed link, the default.** The bundle is encrypted on the device. The key sits after the `#`, which browsers and HTTP clients do not send to the server.

```
https://<domain>/t/<id>#<key>
```

The copied prompt works for both kinds of reader:

```
Look at this recording: run `npx lookhere open "https://<domain>/t/<id>#<key>"` and read the index.md it prints.
```

The tool downloads, decrypts into a temporary folder and prints the path. From there it is an ordinary bundle.

**Readable link, chosen each time.** For chat assistants. The app asks first: "Anyone with this link, and Lookhere's server while it answers, can read this recording. The assistant's company may keep a copy." It lasts 24 hours.

```
https://<domain>/o/<id>/<key>/index.md
```

The bundle is still stored encrypted. The key arrives in the address, the server uses it to answer that one request and does not store or log it. That protects against a leaked database. It does **not** protect against us, or anyone who controls the server, so we must never describe it as end-to-end encrypted.

## Trade-offs, plainly

- **The sealed link's page is code we serve.** A compromised server could send a page that steals the key. The command-line tool does not have this weakness.
- **Whoever has a link can read it.** Links end up in chat histories. Expiry and "delete now" limit this, but a copy already made is gone.
- **`npx` needs Node and network access.** Cloud coding agents that block unknown sites will fail on our domain. The fallback is attaching the zip.
- **Readable links may carry text only.** Claude's fetch tool lists text, HTML and PDF as supported, not images. So the readable version of `index.md` adds the on-screen text of each look image. Layout problems will come through less well. Test this with each assistant before promising it.

## For an agent on the same computer

None of this applies. The app copies a folder path, nothing is uploaded, and it remains the first choice in the app.

## Later

A hosted MCP server could give chat assistants images as well as text. It would need the same trust as a readable link, so it is the same decision, not a way around it.

Sources: [Claude web fetch](https://platform.claude.com/docs/en/agents-and-tools/tool-use/web-fetch-tool), [comparison of agent fetch tools](https://rhyannonjoy.github.io/agent-ecosystem-testing/docs/platform-comparisons/).
