//! Lookhere for the desktop: press a shortcut, talk, stop, and hand over what you showed.

mod app;
mod commands;
mod drive;
mod handoff;
mod library;
mod linux;
mod pointer;
mod recorder;
mod review;
mod settings;
mod window;

use anyhow::Result;
use tauri::{AppHandle, Manager};

use app::{App, Stage};
use linux::{desktop_file, portal};
use settings::Settings;

pub const APP_ID: &str = "io.github.richardoyelabi.Lookhere";

const HELP: &str = "\
Record your screen and voice, and hand them to any AI agent.

Usage: lookhere-desktop [toggle | send | --hidden]

  (nothing)  Open Lookhere, or stop if it is recording
  toggle     Start or stop recording. Set a key for this in your desktop's
             settings if it does not support app shortcuts
  send       Stop recording and open Claude Code with it
  --hidden   Start without a window, ready for the shortcut";

/// What this computer is called in a bundle.
pub fn device_name() -> String {
    let pretty = std::fs::read_to_string("/etc/machine-info").ok().and_then(|text| {
        let name = text.lines().find_map(|line| line.strip_prefix("PRETTY_HOSTNAME="))?;
        Some(name.trim_matches('"').to_owned())
    });
    let plain = || rustix::system::uname().nodename().to_string_lossy().into_owned();
    pretty.filter(|name| !name.is_empty()).unwrap_or_else(plain)
}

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
        if let Err(error) = desktop_file::start_at_login(&program, true) {
            eprintln!("Lookhere will not start at login: {error:#}");
        }
        Settings::default()
    });
    settings.save(&settings_path)?;
    desktop_file::ensure(&program)?;
    // This has to come before anything else is asked of the portal.
    tauri::async_runtime::block_on(portal::introduce(APP_ID));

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
    tauri::Builder::default()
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
            commands::send_to_claude,
            commands::choose_claude_folder,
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
        .run(tauri::generate_context!())
        .expect("the window system works");
}
