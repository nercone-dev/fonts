use std::fmt;

/// A failure a user can act on: a wrong project file, a download that failed or
/// did not match its checksum, a file that could not be read or written.
///
/// A broken invariant inside the font pipeline (a table that cannot be parsed
/// after this crate wrote it, for example) is a bug and panics instead.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error {
    pub message: String,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Error {
        Error { message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
