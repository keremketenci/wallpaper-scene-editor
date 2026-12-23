//! Errors for the user. The window translates `code` (`problems.<code>` in the locale files);
//! `detail` is a name, a path or a technical message that goes into the text.

use std::fmt;

#[derive(Debug, Clone, serde::Serialize)]
pub struct Problem {
    pub code: &'static str,
    pub detail: String,
}

pub type Result<T> = std::result::Result<T, Problem>;

impl Problem {
    pub fn new(code: &'static str, detail: impl fmt::Display) -> Self {
        Self { code, detail: detail.to_string() }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for Problem {}

macro_rules! unexpected {
    ($($t:ty),*) => { $(impl From<$t> for Problem {
        fn from(e: $t) -> Self { Problem::new("unexpected", e) }
    })* };
}
unexpected!(std::io::Error, serde_json::Error, image::ImageError, tauri::Error);

/// Adds the path to file errors; "Access is denied" alone does not help anybody.
pub trait At<T> {
    fn at(self, path: &std::path::Path) -> Result<T>;
}

impl<T, E: fmt::Display> At<T> for std::result::Result<T, E> {
    fn at(self, path: &std::path::Path) -> Result<T> {
        self.map_err(|e| Problem::new("file", format!("{}: {e}", path.display())))
    }
}
