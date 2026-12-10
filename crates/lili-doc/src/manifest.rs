//! `manifest.json`: what the file is, who wrote it, and the hash of every geometry entry.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::Error;
use crate::{FORMAT, UNITS, VERSION};

/// The app that wrote the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum App {
    Cad,
    Bim,
    ThreeD,
}

impl App {
    pub fn as_str(self) -> &'static str {
        match self {
            App::Cad => "cad",
            App::Bim => "bim",
            App::ThreeD => "3d",
        }
    }

    /// The directory under `extra/` this app owns.
    pub fn extra_dir(self) -> String {
        format!("extra/{}", self.as_str())
    }

    pub fn parse(s: &str) -> Option<App> {
        match s {
            "cad" => Some(App::Cad),
            "bim" => Some(App::Bim),
            "3d" => Some(App::ThreeD),
            _ => None,
        }
    }
}

/// Who wrote the file: the app and its version, for the message a reader of a newer format gives.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Writer {
    pub app: String,
    pub version: String,
    /// Keys this reader does not know, kept and written back.
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

/// One entry under `geometry/`, with its SHA-256.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileRef {
    pub path: String,
    pub sha256: String,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

/// `manifest.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub units: String,
    pub writer: Writer,
    pub created: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel: Option<String>,
    #[serde(default)]
    pub files: Vec<FileRef>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

impl Manifest {
    /// A fresh manifest for a file this app is writing.
    pub fn new(app: App, app_version: &str, created: String) -> Manifest {
        Manifest {
            format: FORMAT.to_string(),
            version: VERSION,
            units: UNITS.to_string(),
            writer: Writer {
                app: app.as_str().to_string(),
                version: app_version.to_string(),
                extra: Map::new(),
            },
            created,
            title: None,
            kernel: None,
            files: Vec::new(),
            extra: Map::new(),
        }
    }

    /// Everything a reader refuses before it looks at any content: the format, the version, the units.
    pub fn validate(&self) -> Result<(), Error> {
        if self.format != FORMAT {
            return Err(Error::WrongFormat {
                found: self.format.clone(),
            });
        }
        if self.version > VERSION {
            return Err(Error::NewerVersion {
                version: self.version,
                writer: format!("{} {}", self.writer.app, self.writer.version),
            });
        }
        if self.units != UNITS {
            return Err(Error::WrongUnits {
                found: self.units.clone(),
            });
        }
        Ok(())
    }

    /// The recorded hash of a path, if the manifest lists it.
    pub fn hash_of(&self, path: &str) -> Option<&str> {
        self.files
            .iter()
            .find(|f| f.path == path)
            .map(|f| f.sha256.as_str())
    }
}
