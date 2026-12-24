//! Two jobs for a language model: repair the language of single segments ([`clean`]), and turn
//! all segments into one structured text ([`compile`]). Nothing here reads or writes files.

mod client;
mod tasks;

pub use client::{Client, Kind, Service, server_url};
pub use tasks::{Change, Line, Section, clean, compile};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a valid address")]
    Address,
    #[error("no connection")]
    Unreachable,
    #[error("the key is missing or was rejected")]
    Key,
    #[error("no language model answers at this address")]
    NoModelServer,
    #[error("the answer was cut off")]
    CutOff,
    #[error("the model declined")]
    Refused,
    #[error("the model gave an answer that cannot be used")]
    Unusable,
    #[error("{message} ({code})")]
    Status { code: u16, message: String },
    #[error("{0}")]
    Other(String),
}

impl Error {
    /// A fixed name, for messages in the person's language.
    pub fn name(&self) -> &'static str {
        match self {
            Error::Address => "address",
            Error::Unreachable => "unreachable",
            Error::Key => "key",
            Error::NoModelServer => "noModelServer",
            Error::CutOff => "cutOff",
            Error::Refused => "refused",
            Error::Unusable => "unusable",
            Error::Status { .. } | Error::Other(_) => "other",
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
