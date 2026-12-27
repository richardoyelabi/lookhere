use std::cell::Cell;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Subcommand;
use lookhere::bundle::Thread;
use lookhere::drive::{Client, Connection, Drive, Google, SavedTake, SavedThread, add_from_drive};
use lookhere::maker::Maker;

use crate::{finish, say};

#[derive(Subcommand)]
pub enum DriveCommand {
    /// Connect your Google Drive. After this, `lookhere make` also saves there
    Connect,
    /// Stop using Google Drive on this computer. Other devices stay connected
    Disconnect,
    /// Pick a video in Drive, such as one shared from your phone, and join it to your recordings
    Add(Output),
    /// Save bundles that are not in Drive yet
    Save {
        #[arg(required = true)]
        bundles: Vec<PathBuf>,
    },
    /// List what is in Drive, latest first
    List,
    /// Write one bundle with every recording of a story
    Get {
        /// The ID of a recording in it, or its title. Defaults to the latest
        story: Option<String>,
        #[command(flatten)]
        output: Output,
    },
    /// Move a recording to another story, or out into its own
    Move {
        /// The ID of the recording
        recording: String,
        /// The ID of a recording in the other story, or its title
        #[arg(long, required_unless_present = "new")]
        to: Option<String>,
        /// Start a story with this title instead
        #[arg(long, value_name = "TITLE", conflicts_with = "to")]
        new: Option<String>,
    },
}

#[derive(clap::Args)]
pub struct Output {
    /// Where to put the bundle. Defaults to a new folder here, named after the title
    #[arg(long)]
    out: Option<PathBuf>,
    /// Also write a zip to attach to a chat
    #[arg(long)]
    zip: bool,
}

fn show_page(address: &str) {
    say(&format!("Opening your browser. If nothing happens, open this page yourself:\n{address}"));
    // The address is on screen, so a computer without a browser is not a failure.
    let _ = open::that_detached(address);
}

fn progress() -> impl Fn(usize, usize) {
    let last = Cell::new(0);
    move |done, total| {
        let quarter = done * 4 / total;
        if quarter > last.replace(quarter) {
            say(&format!("Saving to Google Drive: {}%", quarter * 25));
        }
    }
}

fn connected() -> Result<Option<Drive>> {
    let Some(connection) = Connection::load(&Connection::file()?)? else { return Ok(None) };
    Ok(Some(Drive::new(Google::new(Client::find()?), &connection)))
}

fn drive() -> Result<Drive> {
    connected()?.context("Google Drive is not connected. Run: lookhere drive connect")
}

fn explain() {
    say("Lookhere will see only files it makes and videos you pick, not the rest of your Drive.\n\
         Google stores the files and could technically read them.\n");
}

fn find<'a>(threads: &'a [SavedThread], name: &str) -> Result<&'a SavedThread> {
    let by_take = threads.iter().find(|thread| thread.takes.iter().any(|take| take.id == name));
    by_take
        .or_else(|| {
            threads.iter().find(|thread| thread.title.to_lowercase() == name.to_lowercase())
        })
        .with_context(|| format!("nothing in Drive is called \"{name}\". See: lookhere drive list"))
}

fn find_take<'a>(threads: &'a [SavedThread], id: &str) -> Result<&'a SavedTake> {
    threads.iter().flat_map(|thread| &thread.takes).find(|take| take.id == id).with_context(|| {
        format!("no recording in Drive has the ID \"{id}\". See: lookhere drive list")
    })
}

fn describe(thread: &SavedThread) -> String {
    let mut text = format!("{}\n", thread.title);
    for take in &thread.takes {
        let seconds = take.ended_at.duration_since(take.started_at).as_secs();
        text +=
            &format!("  {}  {}, {}:{:02} long\n", take.id, take.name, seconds / 60, seconds % 60);
    }
    text
}

/// After `lookhere make`. The bundle is already on this computer, so trouble here is only a warning.
pub fn save_if_connected(bundle: &Thread) {
    let saved = connected()
        .and_then(|drive| drive.map(|drive| drive.save(bundle, &progress())).transpose());
    match saved {
        Ok(None) => {}
        Ok(Some(thread)) if thread.takes.len() > bundle.takes.len() => say(&format!(
            "In Google Drive, this is part of \"{}\", with {} recordings. For all of them in one bundle: lookhere drive get {}",
            thread.title,
            thread.takes.len(),
            bundle.takes[0].id
        )),
        Ok(Some(thread)) => say(&format!("Saved to Google Drive: {}", thread.link())),
        Err(error) => say(&format!("Not saved to Google Drive: {error:#}")),
    }
}

pub fn run(command: DriveCommand) -> Result<()> {
    match command {
        DriveCommand::Connect => {
            let google = Google::new(Client::find()?);
            explain();
            let signed_in = google.connect(show_page)?;
            let account = Drive::just_signed_in(google, &signed_in).account()?;
            Connection { refresh_token: signed_in.refresh_token }.save(&Connection::file()?)?;
            say(&format!("Connected to the Google Drive of {account}."));
        }
        DriveCommand::Disconnect => {
            let text = if Connection::forget(&Connection::file()?)? {
                "Disconnected this computer. Your files stay in Drive. To withdraw access for every device, remove Lookhere at https://myaccount.google.com/connections"
            } else {
                "Google Drive was not connected."
            };
            say(text);
        }
        DriveCommand::Add(output) => {
            let file = Connection::file()?;
            if Connection::load(&file)?.is_none() {
                explain();
            }
            let mut maker = Maker::new(&say);
            let mut make = |video: &std::path::Path| maker.take(video, None);
            let google = Google::new(Client::find()?);
            let (drive, thread) = add_from_drive(google, &file, show_page, &mut make, &progress())?;
            finish(&drive.fetch(&thread)?, output.out, output.zip)?;
        }
        DriveCommand::Save { bundles } => {
            let drive = drive()?;
            for bundle in bundles {
                let thread = drive.save(&Thread::open(&bundle)?, &progress())?;
                say(&format!("{} is in \"{}\": {}", bundle.display(), thread.title, thread.link()));
            }
        }
        DriveCommand::List => {
            let threads = drive()?.threads()?;
            if threads.is_empty() {
                say("There are no recordings in Drive yet.");
            }
            for thread in &threads {
                println!("{}", describe(thread));
            }
        }
        DriveCommand::Get { story, output } => {
            let drive = drive()?;
            let threads = drive.threads()?;
            let thread = match story {
                Some(name) => find(&threads, &name)?,
                None => threads.first().context("there are no recordings in Drive yet")?,
            };
            finish(&drive.fetch(thread)?, output.out, output.zip)?;
        }
        DriveCommand::Move { recording, to, new } => {
            let drive = drive()?;
            let threads = drive.threads()?;
            let take = find_take(&threads, &recording)?;
            let title = match (to, new) {
                (Some(name), _) => {
                    let thread = find(&threads, &name)?;
                    drive.move_take(take, thread)?;
                    thread.title.clone()
                }
                (None, new) => {
                    let title = new.unwrap_or_else(|| take.name.clone());
                    drive.split_take(take, &title)?;
                    title
                }
            };
            say(&format!("Moved {} to \"{title}\".", take.name));
        }
    }
    Ok(())
}
