//! What Lookhere asks the desktop for: a screen to record, and two shortcuts.

use std::collections::HashSet;
use std::os::fd::OwnedFd;

use anyhow::{Context, Result};
use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use ashpd::desktop::screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType};
use ashpd::desktop::{PersistMode, ResponseError, Session};
use futures_util::StreamExt;

const RECORD: &str = "record";
const HIGHLIGHT: &str = "highlight";

/// Tell the portal which app this is. Older desktops lack this call and work it out themselves, as
/// do newer ones when the app was opened from their menu.
pub async fn introduce(app_id: &str) {
    if let Ok(app_id) = app_id.parse()
        && let Err(error) = ashpd::register_host_app(app_id).await
    {
        eprintln!("The desktop did not take our name: {error}");
    }
}

/// Permission to record one screen, until dropped or closed.
pub struct Share {
    portal: Screencast,
    session: Session<Screencast>,
    pub node: u32,
    /// Gives the same screen next time without asking.
    pub token: Option<String>,
}

fn cancelled(error: &ashpd::Error) -> bool {
    matches!(error, ashpd::Error::Response(ResponseError::Cancelled))
}

impl Share {
    /// `None` if the person closed the question.
    pub async fn ask(token: Option<&str>) -> Result<Option<Self>> {
        let portal = Screencast::new().await.context("This desktop cannot share its screen.")?;
        let session = portal.create_session(Default::default()).await?;
        let modes = portal.available_cursor_modes().await.unwrap_or(CursorMode::EMBEDDED);
        let options = SelectSourcesOptions::default()
            .set_sources(SourceType::MONITOR)
            .set_multiple(false)
            .set_persist_mode(PersistMode::ExplicitlyRevoked)
            .set_cursor_mode(if modes.contains(CursorMode::METADATA) {
                CursorMode::METADATA
            } else {
                // The pointer is still in the picture, but highlights cannot say where it was.
                CursorMode::EMBEDDED
            })
            .set_restore_token(token);
        portal.select_sources(&session, options).await?;
        let answer = portal.start(&session, None, Default::default()).await;
        let streams = match answer.and_then(|answer| answer.response()) {
            Ok(streams) => streams,
            Err(error) => {
                let _ = session.close().await;
                return if cancelled(&error) { Ok(None) } else { Err(error.into()) };
            }
        };
        let node =
            streams.streams().first().context("The desktop shared no screen.")?.pipe_wire_node_id();
        let token = streams.restore_token().map(str::to_owned);
        Ok(Some(Self { portal, session, node, token }))
    }

    pub async fn remote(&self) -> Result<OwnedFd> {
        Ok(self.portal.open_pipe_wire_remote(&self.session, Default::default()).await?)
    }

    /// Wait for the desktop to end it, such as from its own stop button.
    pub async fn closed(&self) {
        let ended = match self.session.receive_closed().await {
            Ok(ended) => std::pin::pin!(ended).next().await.is_some(),
            Err(_) => false,
        };
        if !ended {
            std::future::pending().await
        }
    }

    pub async fn close(&self) {
        // Already closed if the desktop ended it.
        let _ = self.session.close().await;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pressed {
    Record,
    Highlight(bool),
}

/// The keys the person agreed to, as their desktop writes them.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Keys {
    pub record: Option<String>,
    pub highlight: Option<String>,
}

/// Ask for the shortcuts, say which keys they got, then report presses for as long as the app runs.
pub async fn shortcuts(on_keys: impl Fn(Keys), on_press: impl Fn(Pressed)) -> Result<()> {
    let portal = GlobalShortcuts::new().await?;
    let mut pressed = Box::pin(portal.receive_activated().await?);
    let mut released = Box::pin(portal.receive_deactivated().await?);
    let mut changed = Box::pin(portal.receive_shortcuts_changed().await?);
    let session = portal.create_session(Default::default()).await?;
    let wanted = [
        NewShortcut::new(RECORD, "Start or stop recording").preferred_trigger("CTRL+ALT+r"),
        NewShortcut::new(HIGHLIGHT, "Hold to highlight while recording")
            .preferred_trigger("CTRL+ALT+h"),
    ];
    let bound =
        portal.bind_shortcuts(&session, &wanted, None, Default::default()).await?.response()?;
    on_keys(keys(bound.shortcuts().iter().map(|key| (key.id(), key.trigger_description()))));

    let mut held = HashSet::new();
    loop {
        tokio::select! {
            Some(event) = pressed.next() => {
                // GNOME repeats this while the keys are held.
                if held.insert(event.shortcut_id().to_owned()) {
                    match event.shortcut_id() {
                        RECORD => on_press(Pressed::Record),
                        HIGHLIGHT => on_press(Pressed::Highlight(true)),
                        _ => (),
                    }
                }
            }
            Some(event) = released.next() => {
                held.remove(event.shortcut_id());
                if event.shortcut_id() == HIGHLIGHT {
                    on_press(Pressed::Highlight(false));
                }
            }
            Some(event) = changed.next() => {
                on_keys(keys(event.shortcuts().iter().map(|key| (key.id(), key.trigger_description()))));
            }
            else => return Ok(()),
        }
    }
}

/// KDE can accept a shortcut without giving it any keys.
fn keys<'a>(bound: impl Iterator<Item = (&'a str, &'a str)>) -> Keys {
    let mut keys = Keys::default();
    for (id, trigger) in bound {
        // GNOME writes "Press <Control><Alt>r".
        let trigger = trigger.trim_start_matches("Press ").replace('<', "").replace('>', "+");
        let mut trigger = trigger.replace("Control", "Ctrl");
        if trigger.chars().rev().nth(1).is_none_or(|before| before == '+')
            && let Some(letter) = trigger.pop()
        {
            trigger.push(letter.to_ascii_uppercase());
        }
        let trigger = (!trigger.is_empty()).then_some(trigger);
        match id {
            RECORD => keys.record = trigger,
            HIGHLIGHT => keys.highlight = trigger,
            _ => (),
        }
    }
    keys
}

pub async fn choose_folder(title: &str) -> Result<Option<std::path::PathBuf>> {
    let request =
        ashpd::desktop::file_chooser::SelectedFiles::open_file().title(title).directory(true);
    let answer = request.send().await.and_then(|answer| answer.response());
    match answer {
        Ok(chosen) => {
            let path = chosen.uris().first().and_then(|uri| uri.as_str().strip_prefix("file://"));
            let path =
                path.map(|path| percent_encoding::percent_decode_str(path).decode_utf8_lossy());
            Ok(path.map(|path| path.into_owned().into()))
        }
        Err(error) if cancelled(&error) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Whether something other than our own window shows that a recording is on.
pub async fn shows_recording() -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if desktop.split(':').any(|name| ["GNOME", "KDE"].contains(&name)) {
        return true;
    }
    has_tray().await.unwrap_or(false)
}

async fn has_tray() -> Result<bool> {
    use ashpd::zbus;
    let bus = zbus::Connection::session().await?;
    let bus = zbus::fdo::DBusProxy::new(&bus).await?;
    Ok(bus.name_has_owner("org.kde.StatusNotifierWatcher".try_into()?).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_read_well_and_missing_ones_are_noticed() {
        let gnome = keys([(RECORD, "Press <Control><Alt>r"), (HIGHLIGHT, "")].into_iter());
        assert_eq!(gnome, Keys { record: Some("Ctrl+Alt+R".into()), highlight: None });
        let named = keys([(RECORD, "Press <Super>space")].into_iter());
        assert_eq!(named.record.as_deref(), Some("Super+space"));
        let kde = keys([(HIGHLIGHT, "Ctrl+Alt+H")].into_iter());
        assert_eq!(kde.highlight.as_deref(), Some("Ctrl+Alt+H"));
    }
}
