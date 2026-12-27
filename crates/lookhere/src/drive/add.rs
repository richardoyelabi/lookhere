//! Add videos that another device put in Drive, such as a phone's own screen recording.

use std::path::Path;

use anyhow::Result;

use super::{Connection, Drive, Google, SavedThread};
use crate::bundle::Thread;
use crate::take::Take;

/// Let the user pick videos in the browser, turn each into a take with `make`, and save them. This
/// also connects Drive, in the same step, if it was not connected yet.
///
/// The original videos stay where they are in Drive. The copy that `make` reads is deleted after.
pub fn add_from_drive(
    google: Google,
    connection: &Path,
    open: impl FnOnce(&str),
    make: &mut dyn FnMut(&Path) -> Result<Take>,
    progress: &dyn Fn(usize, usize),
) -> Result<(Drive, SavedThread)> {
    let connected = Connection::load(connection)?.map(|known| Drive::new(google.clone(), &known));
    // Asking whose Drive it is also finds out early if the connection has ended.
    let account = connected.as_ref().map(Drive::account).transpose()?;
    let signed_in = google.pick_videos(account.as_deref(), open)?;
    let picker = Drive::just_signed_in(google, &signed_in);
    if connected.is_none() {
        Connection { refresh_token: signed_in.refresh_token.clone() }.save(connection)?;
    }

    let mut title = None;
    let mut takes = Vec::new();
    for id in &signed_in.picked {
        let copy = tempfile::tempdir()?;
        let video = picker.download(id, copy.path())?;
        title = title.or(video.file_stem().map(|stem| stem.to_string_lossy().into_owned()));
        takes.push(make(&video)?);
    }
    let bundle = Thread::join(&title.unwrap_or("Recording".into()), takes)?;

    // Keep using the Drive that is connected, even if the videos were picked in another one.
    let drive = connected.unwrap_or(picker);
    let thread = drive.save(&bundle, progress)?;
    Ok((drive, thread))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::stand_in::StandIn;
    use super::*;

    fn take(id: &str, device: &str, started_at: &str) -> Take {
        Take {
            id: id.into(),
            device: device.into(),
            started_at: started_at.parse().unwrap(),
            duration_ms: 60_000,
            narration: Vec::new(),
            moments: Vec::new(),
            left_out: 0,
        }
    }

    #[test]
    fn a_phone_video_in_drive_joins_the_laptop_recording() {
        let google = StandIn::start();
        let settings = tempfile::tempdir().unwrap();
        let connection = settings.path().join("google-drive.json");
        Connection { refresh_token: "refresh".into() }.save(&connection).unwrap();
        let laptop = take("aaaa", "laptop", "2026-12-27T09:00:00Z");
        let bundle = Thread::join("Slow orders", vec![laptop.clone()]).unwrap();
        google.connected().save(&bundle, &|_, _| ()).unwrap();

        let video = google.shared_by_another_app("Screen recording.mp4", b"video");
        let phone = take("bbbb", "Pixel 9", "2026-12-27T09:18:40Z");
        let mut copy = None;
        let mut make = |path: &Path| {
            assert_eq!(fs::read(path)?, b"video");
            copy = Some(path.to_path_buf());
            Ok(phone.clone())
        };
        let open = |page: &str| google.agree(page, &[&video]);
        let (drive, thread) =
            add_from_drive(google.google(), &connection, open, &mut make, &|_, _| ()).unwrap();
        assert_eq!(thread.title, "Slow orders");
        assert_eq!(drive.fetch(&thread).unwrap().takes, [laptop, phone]);
        assert_eq!(google.asked()["login_hint"], "me@example.com");
        assert!(!copy.unwrap().exists());
        assert_eq!(google.named("Screen recording.mp4"), 1);
    }

    #[test]
    fn picking_a_video_first_also_connects_drive() {
        let google = StandIn::start();
        let settings = tempfile::tempdir().unwrap();
        let connection = settings.path().join("google-drive.json");
        let video = google.shared_by_another_app("Screen recording.mp4", b"video");
        let mut make = |_: &Path| Ok(take("bbbb", "Pixel 9", "2026-12-27T09:18:40Z"));
        let open = |page: &str| google.agree(page, &[&video]);
        let (_, thread) =
            add_from_drive(google.google(), &connection, open, &mut make, &|_, _| ()).unwrap();
        assert_eq!(thread.title, "Screen recording");
        assert!(Connection::load(&connection).unwrap().is_some());
    }

    #[test]
    fn an_ended_connection_is_noticed_before_the_browser_opens() {
        let google = StandIn::start();
        let settings = tempfile::tempdir().unwrap();
        let connection = settings.path().join("google-drive.json");
        Connection { refresh_token: "withdrawn".into() }.save(&connection).unwrap();
        let open = |_: &str| panic!("should not open");
        let mut make = |_: &Path| panic!("should not make");
        let result = add_from_drive(google.google(), &connection, open, &mut make, &|_, _| ());
        assert!(result.err().unwrap().to_string().contains("Connect again"));
    }
}
