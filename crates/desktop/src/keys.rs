//! The two shortcuts.

/// The keys that work now, as the desktop writes them.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Keys {
    pub record: Option<String>,
    pub highlight: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pressed {
    Record,
    Highlight(bool),
}
