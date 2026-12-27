//! Keep takes in the user's own Google Drive, so recordings from several devices join up.
//! See docs/adr/0004-join-devices-through-google-drive.md and 0008-how-takes-are-kept-in-drive.md.

mod add;
mod api;
mod connection;
mod sign_in;
#[cfg(test)]
mod stand_in;
mod threads;

pub use add::add_from_drive;
pub use api::Drive;
pub use connection::Connection;
pub use sign_in::{Client, Google, SignedIn};
pub use threads::{SavedTake, SavedThread};
