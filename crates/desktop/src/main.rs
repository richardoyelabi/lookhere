//! Lookhere for the desktop: press a shortcut, talk, stop, and hand over what you showed.

// Otherwise Windows opens a terminal beside the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod commands;
mod drive;
mod handoff;
mod keys;
mod library;
#[cfg(not(target_os = "linux"))]
mod microphone;
#[cfg(not(target_os = "linux"))]
mod native;
#[cfg_attr(target_os = "linux", path = "linux/mod.rs")]
#[cfg_attr(target_os = "macos", path = "macos/mod.rs")]
#[cfg_attr(windows, path = "windows/mod.rs")]
mod platform;
mod pointer;
mod recorder;
mod review;
mod settings;
mod window;

use anyhow::Result;
use tauri::{AppHandle, Manager};

use app::{App, Stage};
use settings::Settings;

pub const APP_ID: &str = "io.github.richardoyelabi.Lookhere";

const HELP: &str = "\
Record your screen and voice, and hand them to any AI agent.

Usage: lookhere-desktop [toggle | send | --hidden]

  (nothing)  Open Lookhere, or stop if it is recording
  toggle     Start or stop recording. Set a key for this in your desktop's
             settings if it does not support app shortcuts
  send       Stop recording and open the agent chosen under Settings with it
  --hidden   Start without a window, ready for the shortcut";

/// Act on how Lookhere was opened, whether or not it was already running.
fn obey(handle: &AppHandle, argument: Option<&str>) {
    let app = handle.state::<App>();
    match argument {
        Some("toggle") => app.toggle(),
        Some("send") => app.stop_and_send(),
        Some("--hidden") => (),
        _ if app.stage() == Stage::Recording => app.toggle(),
        _ => window::show(handle),
    }
}

fn set_up(handle: &AppHandle, argument: Option<&str>) -> Result<()> {
    let program = std::env::current_exe()?;
    let settings_path = settings::path()?;
    let settings = Settings::load(&settings_path).unwrap_or_else(|| {
        // The shortcut only works while Lookhere runs. The window has a switch for this.
        if let Err(error) = platform::start_at_login(&program, true) {
            eprintln!("Lookhere will not start at login: {error:#}");
        }
        Settings::default()
    });
    settings.save(&settings_path)?;
    platform::introduce(&program)?;

    handle.manage(App::new(handle.clone(), settings));
    let visible = !matches!(argument, Some("--hidden" | "toggle"));
    window::create(handle, visible)?;
    if let Err(error) = window::create_tray(handle) {
        eprintln!("No tray button: {error}");
    }
    handle.state::<App>().listen_for_shortcuts();
    handle.state::<App>().upload();
    app::fetch_models();
    if argument == Some("toggle") {
        obey(handle, argument);
    }
    Ok(())
}

fn main() {
    let argument = std::env::args().nth(1);
    match argument.as_deref() {
        None | Some("toggle" | "send" | "--hidden") => (),
        Some("--version") => return println!("lookhere-desktop {}", env!("CARGO_PKG_VERSION")),
        Some(_) => return println!("{HELP}"),
    }
    let builder = tauri::Builder::default();
    #[cfg(not(target_os = "linux"))]
    let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());
    builder
        .plugin(tauri_plugin_single_instance::init(|handle, arguments, _| {
            obey(handle, arguments.get(1).map(String::as_str));
        }))
        .setup(move |tauri| Ok(set_up(tauri.handle(), argument.as_deref())?))
        .invoke_handler(tauri::generate_handler![
            commands::view,
            commands::toggle,
            commands::stop_and_send,
            commands::try_again,
            commands::discard,
            commands::open,
            commands::close_review,
            commands::rename,
            commands::delete,
            commands::delete_all,
            commands::copy_prompt,
            commands::open_folder,
            commands::save_zip,
            commands::send,
            commands::choose_agent,
            commands::choose_agent_folder,
            commands::forget_screen,
            commands::start_at_login,
            commands::quit,
            commands::connect_drive,
            commands::stop_asking,
            commands::disconnect_drive,
            commands::add_from_drive,
            commands::list_drive,
            commands::open_story,
            commands::upload,
        ])
        .build(tauri::generate_context!())
        .expect("the window system works")
        .run(|_handle, _event| {
            // Clicking the icon in the Dock.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                obey(_handle, None);
            }
        });
}
