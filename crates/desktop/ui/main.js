const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const screen = document.getElementById("screen");
const notice = document.getElementById("notice");
let noticeTimer;

/** Text always goes in as text, because recorded screens can say anything. */
function make(tag, properties = {}, ...children) {
  const node = Object.assign(document.createElement(tag), properties);
  node.append(...children);
  return node;
}

function tell(text) {
  notice.textContent = text;
  notice.hidden = false;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => (notice.hidden = true), 5000);
}

async function ask(command, details, done) {
  try {
    await invoke(command, details);
    if (done) tell(done);
  } catch (problem) {
    tell(String(problem));
  }
}

function button(text, onclick, className = "") {
  return make("button", { type: "button", textContent: text, onclick, className });
}

function clock(ms) {
  const seconds = Math.floor(ms / 1000);
  const minutes = Math.floor(seconds / 60);
  return `${minutes}:${String(seconds % 60).padStart(2, "0")}`;
}

function when(time) {
  return new Date(time).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
}

function home(view) {
  const { keys } = view;
  const how = make("p", { className: "quiet" });
  if (keys.record) {
    how.append("Or press ", make("kbd", { textContent: keys.record }), " anywhere, and again to stop.");
    if (keys.highlight) {
      how.append(" Hold ", make("kbd", { textContent: keys.highlight }), " to highlight what you mean.");
    }
  } else if (view.system === "macos") {
    how.append("Another app has the keys Lookhere uses, so stop from the button in the menu bar.");
  } else {
    how.append(
      "Open Lookhere again to stop. To use a key, set one for “lookhere-desktop toggle” in your desktop’s keyboard settings.",
    );
  }
  const parts = [
    make(
      "section",
      { className: "start" },
      make("h1", { textContent: "Show it and say it" }),
      make("p", { textContent: view.drive?.connected
          ? "Record your screen while you talk. Once you have looked it over, it is saved to your Google Drive."
          : "Record your screen while you talk. Nothing leaves this computer until you share it." }),
      button("Record", () => ask("toggle"), "main record"),
      how,
    ),
  ];
  if (view.recent.length > 0) {
    const entries = view.recent.map((entry) =>
      make(
        "li",
        {},
        button(entry.title, () => ask("open", { folder: entry.folder }), "link"),
        make("span", { className: "quiet", textContent: when(entry.started_at) }),
      ),
    );
    parts.push(make("h2", { textContent: "Recent" }), make("ul", { className: "list" }, ...entries));
  }
  if (view.drive) parts.push(...drive(view.drive));
  const login = make("input", {
    type: "checkbox",
    checked: view.starts_at_login,
    onchange: () => ask("start_at_login", { wanted: login.checked }),
  });
  const settings = make(
    "section",
    { className: "settings" },
    make("label", {}, login, " Start when I log in, so the shortcut always works"),
  );
  if (view.agents.length > 0) settings.append(agentChoice(view));
  if (view.knows_screen) {
    settings.append(
      button("Choose another screen", () => ask("forget_screen", {}, "Your desktop will ask which screen next time.")),
    );
  }
  settings.append(button("Quit Lookhere", () => ask("quit")));
  parts.push(make("h2", { textContent: "Settings" }), settings);
  return parts;
}

function drive(drive) {
  const section = make("section", { className: "settings" });
  const row = make("div", { className: "row" });
  if (!drive.connected) {
    section.append(
      make("p", {
        className: "quiet",
        textContent:
          "Join recordings from your phone and other computers through your own Google Drive. Lookhere sees only files it makes and videos you pick. Google stores them and could technically read them.",
      }),
    );
  }
  if (drive.busy) section.append(make("p", { role: "status", textContent: drive.busy }));
  if (drive.problem) section.append(make("p", { role: "status", textContent: drive.problem[0].toUpperCase() + drive.problem.slice(1) }));
  if (drive.asking) {
    row.append(button("Cancel", () => ask("stop_asking")));
  } else if (drive.free) {
    if (!drive.connected) row.append(button("Connect Google Drive", () => ask("connect_drive")));
    row.append(button("Add a phone video from Drive", () => ask("add_from_drive")));
    if (drive.connected) {
      row.append(button("Show what is in Drive", () => ask("list_drive")));
      if (drive.waiting > 0 && !drive.busy) row.append(button("Save to Drive again", () => ask("upload")));
      row.append(button("Disconnect", () => ask("disconnect_drive", {}, "Disconnected. Your files stay in Drive.")));
    }
  }
  section.append(row);
  if (drive.stories) {
    const entries = drive.stories.map((story) =>
      make(
        "li",
        {},
        button(story.title, () => ask("open_story", { link: story.link }), "link"),
        make("span", {
          className: "quiet",
          textContent: `${story.recordings === 1 ? "1 recording" : `${story.recordings} recordings`}, ${when(story.started_at)}`,
        }),
      ),
    );
    section.append(
      entries.length > 0
        ? make("ul", { className: "list" }, ...entries)
        : make("p", { className: "quiet", textContent: "There are no recordings in Drive yet." }),
    );
  }
  return [make("h2", { textContent: "Google Drive" }), section];
}

/** Any agent can be given the prompt. These are the ones Lookhere can also open. */
function agentChoice(view) {
  const choice = make("select", {
    onchange: () => ask("choose_agent", { agent: choice.value || null }),
  });
  choice.append(make("option", { value: "", textContent: "Any agent, I paste the prompt myself" }));
  for (const { id, name } of view.agents) {
    choice.append(make("option", { value: id, textContent: name, selected: id === view.agent?.id }));
  }
  const row = make("div", { className: "row" }, make("label", {}, "Send recordings to ", choice));
  if (view.agent?.takes_folder) {
    row.append(
      view.agent_folder ? `in ${view.agent_folder}` : "",
      button(view.agent_folder ? "Change project" : "Choose a project", () => ask("choose_agent_folder")),
    );
  }
  return row;
}

function recording(view) {
  const parts = [
    make("h1", { textContent: "Recording" }),
    make("p", { textContent: "Show what you mean and talk through it." }),
    button("Stop", () => ask("toggle"), "main record"),
  ];
  if (view.agent) parts.push(button(`Stop and send to ${view.agent.name}`, () => ask("stop_and_send")));
  return parts;
}

function making(view) {
  return [
    make("h1", { textContent: "Making your bundle" }),
    make("p", { className: "quiet", role: "status", textContent: view.stage.step }),
  ];
}

function failed(view) {
  const parts = [make("h1", { textContent: "That did not work" }), make("p", { textContent: view.stage.problem })];
  if (view.stage.kept) {
    parts.push(
      make("p", { className: "quiet", textContent: "Your recording is still here until you quit Lookhere." }),
      make(
        "div",
        { className: "row" },
        button("Try again", () => ask("try_again", { withSpeech: true }), "main"),
        button("Try without speech", () => ask("try_again", { withSpeech: false })),
        button("Discard recording", () => ask("discard")),
      ),
    );
  } else {
    parts.push(button("Back", () => ask("discard"), "main"));
  }
  return parts;
}

/** Asks for a second press, because it takes the whole recording away. */
function deleteAll(inDrive) {
  const node = button("Delete", () => {
    if (node.dataset.sure) {
      ask("delete_all", {}, inDrive ? "Moved to the trash. A copy already in Drive stays there." : "Moved to the trash");
    } else {
      node.dataset.sure = "yes";
      node.textContent = "Move it all to the trash?";
    }
  });
  return node;
}

function item(entry) {
  const said = "said" in entry.part;
  const text = make("div", {}, make("p", { textContent: entry.text }));
  for (const source of entry.pictures) {
    text.append(make("img", { src: source, alt: "" }));
  }
  const remove = button("Delete", () => ask("delete", { part: entry.part }));
  remove.setAttribute("aria-label", `Delete: ${entry.text}`);
  return make(
    "div",
    { className: `item ${said ? "said" : "moment"}` },
    make("time", { textContent: clock(entry.at_ms) }),
    text,
    remove,
  );
}

function review(view) {
  const { review } = view;
  const title = make("input", {
    className: "title",
    value: review.title,
    onchange: () => ask("rename", { title: title.value }),
  });
  title.setAttribute("aria-label", "Name");
  const actions = make(
    "div",
    { className: "row actions" },
    button("Copy prompt", () => ask("copy_prompt", {}, "Copied. Paste it to any agent on this computer."), "main"),
  );
  if (view.agent) {
    const { name } = view.agent;
    actions.append(button(`Send to ${name}`, () => ask("send", {}, `Opening ${name}. Look over the prompt there and send it.`)));
  }
  actions.append(
    button("Save zip for a chat", () => ask("save_zip", {}, "Saved. Attach it to any chat.")),
    button("Open folder", () => ask("open_folder")),
    deleteAll(view.drive?.connected),
  );
  const parts = [
    button("‹ Back", () => ask("close_review"), "link"),
    title,
    make("p", {
      className: "quiet",
      textContent: `About ${review.tokens.toLocaleString()} tokens to read. Card numbers and secret keys are hidden where Lookhere noticed them, but it can miss some. Check before you share.`,
    }),
    actions,
  ];
  if (review.silent) {
    parts.push(make("p", { textContent: "No speech was heard. If you talked, check your microphone in the sound settings." }));
  }
  for (const take of review.takes) {
    if (review.takes.length > 1) {
      parts.push(make("h2", { textContent: `${take.device}, ${when(take.started_at)}` }));
    }
    parts.push(...take.items.map(item));
  }
  return parts;
}

const screens = {
  idle: home,
  asking: (view) =>
    view.system === "macos"
      ? [make("h1", { textContent: "Getting ready" })]
      : [
          make("h1", { textContent: "Choose a screen" }),
          make("p", { className: "quiet", textContent: "Your desktop is asking what to share. It remembers the answer." }),
        ],
  recording,
  making,
  review,
  failed,
};

let shown = "";
let latest = 0;

async function refresh() {
  const mine = ++latest;
  const view = await invoke("view");
  // An older answer can arrive after a newer one.
  if (mine !== latest) return;
  const { name } = view.stage;
  const place = name === shown ? window.scrollY : 0;
  shown = name;
  screen.className = ["idle", "review"].includes(name) ? "" : "middle";
  screen.replaceChildren(...screens[name](view));
  window.scrollTo(0, place);
}

await listen("changed", refresh);
// Only the first screen shows Drive, and redrawing a review would interrupt typing.
await listen("drive", () => shown === "idle" && refresh());
refresh();
