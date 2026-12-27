//! Turns screen recordings into a small bundle any AI agent can read.
//!
//! Make a take from each video with [`maker::Maker`], then join takes from any number of devices
//! with [`bundle::Thread::join`] and save them. A saved bundle can be joined with more later.

pub mod bundle;
pub mod changes;
pub mod choose;
pub mod drive;
pub mod geometry;
pub mod maker;
pub mod models;
pub mod moments;
pub mod redact;
pub mod screen_text;
pub mod speech;
pub mod take;
pub mod tokens;
pub mod video;
