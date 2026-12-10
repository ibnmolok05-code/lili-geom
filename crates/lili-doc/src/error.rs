//! The errors of a `.lilim` read or write, each with a stable name.
//!
//! Every refusal the specification lists is one variant here, and [`Error::reason`] is the name that
//! goes into the open report, the CLI message and the test assertions, so a refusal is never a
//! sentence someone has to parse.

use std::fmt;

/// Why a `.lilim` was refused, or why writing one failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The bytes are not a readable zip: not one at all, or truncated.
    NotAZip { detail: String },
    /// `manifest.json` is missing.
    NoManifest,
    /// `semantics.json` is missing. It may be minimal, but it is required.
    NoSemantics,
    /// `format` is not `lilim`.
    WrongFormat { found: String },
    /// Written by a later version of the format than this reader knows.
    NewerVersion { version: u32, writer: String },
    /// `units` is not `mm`, which is the only unit of v0.
    WrongUnits { found: String },
    /// A file the manifest lists is not in the zip.
    MissingGeometry { path: String },
    /// A file under `geometry/` that the manifest does not list, so its bytes are unverified.
    UnlistedGeometry { path: String },
    /// A listed file whose bytes do not hash to the hash in the manifest.
    HashMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    /// An entry name that could escape the archive, or that is not UTF-8.
    UnsafePath { path: String },
    /// The same entry name twice.
    DuplicateEntry { path: String },
    /// An entry count, an entry size, the unpacked total or the compression ratio is over the limit.
    LimitExceeded {
        what: &'static str,
        limit: u64,
        found: u64,
    },
    /// An item, layer or level names an id that is not defined.
    DanglingId {
        item: String,
        kind: &'static str,
        id: String,
    },
    /// An id that is empty, or a geometry id that is not `[a-z0-9_-]{1,64}`.
    BadId { id: String, why: &'static str },
    /// A JSON file that does not parse, or that does not have the shape the format needs.
    InvalidJson { file: String, detail: String },
    /// The filesystem refused the read or the write.
    Io { detail: String },
}

impl Error {
    /// The stable name of this refusal. These are the strings in the spec, and they do not change
    /// without a change to the format.
    pub fn reason(&self) -> &'static str {
        match self {
            Error::NotAZip { .. } => "not_a_zip",
            Error::NoManifest => "no_manifest",
            Error::NoSemantics => "no_semantics",
            Error::WrongFormat { .. } => "wrong_format",
            Error::NewerVersion { .. } => "newer_version",
            Error::WrongUnits { .. } => "wrong_units",
            Error::MissingGeometry { .. } => "missing_geometry",
            Error::UnlistedGeometry { .. } => "unlisted_geometry",
            Error::HashMismatch { .. } => "hash_mismatch",
            Error::UnsafePath { .. } => "unsafe_path",
            Error::DuplicateEntry { .. } => "duplicate_entry",
            Error::LimitExceeded { .. } => "limit_exceeded",
            Error::DanglingId { .. } => "dangling_id",
            Error::BadId { .. } => "bad_id",
            Error::InvalidJson { .. } => "invalid_json",
            Error::Io { .. } => "io",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotAZip { detail } => write!(f, "not a zip file: {detail}"),
            Error::NoManifest => write!(f, "manifest.json is missing"),
            Error::NoSemantics => write!(f, "semantics.json is missing"),
            Error::WrongFormat { found } => {
                write!(f, "format is {found:?}, not \"lilim\"")
            }
            Error::NewerVersion { version, writer } => write!(
                f,
                "written by {writer}, format version {version}; this reader knows version {}",
                crate::VERSION
            ),
            Error::WrongUnits { found } => {
                write!(f, "units are {found:?}; v0 is millimetres only")
            }
            Error::MissingGeometry { path } => {
                write!(f, "the manifest lists {path}, which is not in the file")
            }
            Error::UnlistedGeometry { path } => {
                write!(f, "{path} is not listed in the manifest, so it is unverified")
            }
            Error::HashMismatch {
                path,
                expected,
                actual,
            } => write!(
                f,
                "{path} hashes to {actual}, not the {expected} the manifest records"
            ),
            Error::UnsafePath { path } => write!(f, "{path:?} is not a safe entry name"),
            Error::DuplicateEntry { path } => write!(f, "{path} appears twice"),
            Error::LimitExceeded { what, limit, found } => {
                write!(f, "{what} is {found}, over the limit of {limit}")
            }
            Error::DanglingId { item, kind, id } => {
                write!(f, "{item}: {kind} {id:?} is not defined")
            }
            Error::BadId { id, why } => write!(f, "{id:?} is not a usable id: {why}"),
            Error::InvalidJson { file, detail } => write!(f, "{file}: {detail}"),
            Error::Io { detail } => write!(f, "the filesystem refused: {detail}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io {
            detail: e.to_string(),
        }
    }
}
