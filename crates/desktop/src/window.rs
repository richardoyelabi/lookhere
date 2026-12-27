//! The window and the tray button.

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent, Wry};

use crate::app::{App, Stage};
use crate::platform;

const WINDOW: &str = "main";
const TRAY: &str = "tray";

struct TrayItems {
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
    let items = TrayItems {
        record: item("record", "Record")?,
        send: item("send", "Stop and send to Claude Code")?,
    };
    let menu = Menu::with_items(
        handle,
        &[&items.record, &items.send, &item("open", "Open Lookhere")?, &item("quit", "Quit")?],
    )?;
    handle.manage(items);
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
    update_tray(handle, &Stage::Idle);
    Ok(())
}

pub fn update_tray(handle: &AppHandle, stage: &Stage) {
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
    let _ = items.send.set_enabled(recording && platform::has_claude_code());
}
