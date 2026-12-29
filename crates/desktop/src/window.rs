//! The window and the tray button.

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent, Wry};

use crate::app::{App, Stage};
use crate::handoff::Agent;

const WINDOW: &str = "main";
const TRAY: &str = "tray";

struct TrayItems {
    menu: Menu<Wry>,
    record: MenuItem<Wry>,
    send: MenuItem<Wry>,
}

pub fn create(handle: &AppHandle, visible: bool) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(handle, WINDOW, WebviewUrl::default())
        .title("Lookhere")
        .inner_size(760.0, 640.0)
        .min_inner_size(420.0, 420.0)
        .visible(visible)
        .build()?;
    let closing = window.clone();
    window.on_window_event(move |event| {
        // Lookhere stays ready for its shortcut.
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = closing.hide();
            closing.state::<App>().close_review();
        }
    });
    Ok(())
}

pub fn show(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(WINDOW) {
        #[cfg(target_os = "macos")]
        let _ = handle.show();
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Whether there was anything to hide.
pub fn hide(handle: &AppHandle) -> bool {
    let window = handle.get_webview_window(WINDOW);
    let hidden =
        window.is_some_and(|window| window.is_visible().unwrap_or(true) && window.hide().is_ok());
    // Otherwise the app being shown would not be in front.
    #[cfg(target_os = "macos")]
    let _ = handle.hide();
    hidden
}

pub fn create_tray(handle: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(handle, id, text, true, None::<&str>);
    let record = item("record", "Record")?;
    let menu = Menu::with_items(
        handle,
        &[&record, &item("open", "Open Lookhere")?, &item("quit", "Quit")?],
    )?;
    handle.manage(TrayItems { menu: menu.clone(), record, send: item("send", "Stop and send")? });
    TrayIconBuilder::with_id(TRAY)
        .menu(&menu)
        .tooltip("Lookhere")
        .on_menu_event(|handle, event| {
            let app = handle.state::<App>();
            match event.id().as_ref() {
                "record" => app.toggle(),
                "send" => app.stop_and_send(),
                "open" => show(handle),
                "quit" => app.quit(),
                _ => (),
            }
        })
        .build(handle)?;
    let app = handle.state::<App>();
    update_tray(handle, &app.stage(), app.agent());
    Ok(())
}

pub fn update_tray(handle: &AppHandle, stage: &Stage, agent: Option<Agent>) {
    let (Some(tray), Some(items)) = (handle.tray_by_id(TRAY), handle.try_state::<TrayItems>())
    else {
        return;
    };
    let recording = *stage == Stage::Recording;
    let picture: &[u8] = if recording {
        include_bytes!("../icons/recording.png")
    } else {
        include_bytes!("../icons/128x128.png")
    };
    let _ = tray.set_icon(Image::from_bytes(picture).ok());
    let _ = items.record.set_text(if recording { "Stop" } else { "Record" });
    let _ = items.record.set_enabled(!matches!(stage, Stage::Asking | Stage::Making { .. }));
    // There is only something to send to once an agent is chosen.
    let listed = items.menu.get("send").is_some();
    if let Some(agent) = agent {
        let _ = items.send.set_text(format!("Stop and send to {}", agent.name()));
        let _ = items.send.set_enabled(recording);
        if !listed {
            let _ = items.menu.insert(&items.send, 1);
        }
    } else if listed {
        let _ = items.menu.remove(&items.send);
    }
}
