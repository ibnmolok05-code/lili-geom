//! `lili-doc`: the `.lilim` shared model file.
//!
//! This crate owns the container and nothing else. It writes and reads the zip, validates
//! `manifest.json` and `semantics.json`, verifies every geometry hash, and produces the open report.
//! It does not read or write STEP or DXF content: each app already has those, and this crate only
//! moves the bytes, so the keep rule in section 5.1 of the specification holds by construction.
//!
//! ```no_run
//! use lili_doc::{App, GeometryKind, LilimDoc, Item};
//!
//! # fn main() -> Result<(), lili_doc::Error> {
//! let mut doc = LilimDoc::new(App::Cad, "0.21.0");
//! doc.set_title("plan");
//! doc.semantics.items.push(Item::new("rect1", "generic"));
//! let path = doc.add_geometry("rect1", GeometryKind::Dxf, b"0\nSECTION\n")?;
//! doc.semantics.item_mut("rect1").expect("just added").geometry = Some(path);
//! doc.write("plan.lilim")?;
//!
//! let (doc, report) = LilimDoc::read("plan.lilim")?;
//! assert_eq!(report.counts().opened, 1);
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]

mod error;
mod manifest;
mod report;
mod semantics;
mod timefmt;

pub use error::Error;
pub use manifest::{App, FileRef, Manifest, Writer};
pub use report::{Counts, OpenReport, ReportEntry, Status};
pub use semantics::{Item, Layer, Level, Placement, Semantics, KNOWN_CLASSES};
pub use timefmt::{iso8601_from_unix, now_iso8601};

use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io::{BufWriter, Cursor, Read, Seek, Write};
use std::path::Path;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// The only value of `manifest.format`.
pub const FORMAT: &str = "lilim";
/// The format version this crate writes and the newest it reads.
pub const VERSION: u32 = 0;
/// The only unit of v0.
pub const UNITS: &str = "mm";

/// How many entries a file may hold.
pub const MAX_ENTRIES: usize = 4096;
/// How large one entry may be.
pub const MAX_ENTRY_BYTES: u64 = 512 * 1024 * 1024;
/// How large all entries together may be.
pub const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// The compression ratio above which a file is treated as a zip bomb.
pub const MAX_RATIO: u64 = 100;
/// The ratio is checked only from this size up: a few hundred bytes of one repeated letter compress
/// to almost nothing and are not a bomb, and refusing them would refuse ordinary small files.
pub const RATIO_MIN_BYTES: u64 = 65_536;

/// Which kind of geometry a file holds, and so its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryKind {
    Step,
    Dxf,
}

impl GeometryKind {
    pub fn ext(self) -> &'static str {
        match self {
            GeometryKind::Step => "step",
            GeometryKind::Dxf => "dxf",
        }
    }
}

/// A `.lilim` in memory: the two JSON documents, and every other entry's bytes exactly as read.
///
/// The bytes of an entry are never interpreted here, so a file an app cannot read is carried
/// through unchanged, which is what the keep rule asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct LilimDoc {
    pub manifest: Manifest,
    pub semantics: Semantics,
    /// Every entry except `manifest.json` and `semantics.json`, in the order they were in the zip.
    entries: Vec<(String, Vec<u8>)>,
}

impl LilimDoc {
    /// A new, empty document written by this app.
    pub fn new(app: App, app_version: &str) -> LilimDoc {
        LilimDoc {
            manifest: Manifest::new(app, app_version, now_iso8601()),
            semantics: Semantics::default(),
            entries: Vec::new(),
        }
    }

    /// Reads and checks a file. Returns the document and the report of what was opened.
    ///
    /// Everything this function refuses is a refusal of the whole file: a bad hash, an unsafe name, a
    /// newer version. What an app can open only partly is the app's own report to fill in afterwards.
    pub fn read(path: impl AsRef<Path>) -> Result<(LilimDoc, OpenReport), Error> {
        let bytes = fs::read(path)?;
        LilimDoc::from_bytes(&bytes)
    }

    /// The same as [`LilimDoc::read`], from bytes already in memory.
    pub fn from_bytes(bytes: &[u8]) -> Result<(LilimDoc, OpenReport), Error> {
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| Error::NotAZip { detail: e.to_string() })?;

        let count = archive.len();
        if count > MAX_ENTRIES {
            return Err(Error::LimitExceeded {
                what: "the entry count",
                limit: MAX_ENTRIES as u64,
                found: count as u64,
            });
        }

        let mut raw: Vec<(String, Vec<u8>)> = Vec::with_capacity(count);
        let mut total: u64 = 0;
        for index in 0..count {
            let mut file = archive
                .by_index(index)
                .map_err(|e| Error::NotAZip { detail: e.to_string() })?;
            if file.is_dir() {
                continue;
            }
            let name = file
                .name()
                .map_err(|_| Error::UnsafePath {
                    path: format!("entry {index}"),
                })?
                .to_string();
            check_entry_path(&name)?;
            if raw.iter().any(|(seen, _)| seen == &name) {
                return Err(Error::DuplicateEntry { path: name });
            }
            let size = file.size();
            if size > MAX_ENTRY_BYTES {
                return Err(Error::LimitExceeded {
                    what: "an entry's size",
                    limit: MAX_ENTRY_BYTES,
                    found: size,
                });
            }
            let compressed = file.compressed_size();
            if size >= RATIO_MIN_BYTES && compressed > 0 && size / compressed > MAX_RATIO {
                return Err(Error::LimitExceeded {
                    what: "the compression ratio",
                    limit: MAX_RATIO,
                    found: size / compressed,
                });
            }
            total = total.saturating_add(size);
            if total > MAX_TOTAL_BYTES {
                return Err(Error::LimitExceeded {
                    what: "the unpacked total",
                    limit: MAX_TOTAL_BYTES,
                    found: total,
                });
            }
            let mut buffer = Vec::with_capacity(size.min(16 * 1024 * 1024) as usize);
            file.read_to_end(&mut buffer)
                .map_err(|e| Error::NotAZip { detail: e.to_string() })?;
            raw.push((name, buffer));
        }

        let mut manifest_bytes: Option<Vec<u8>> = None;
        let mut semantics_bytes: Option<Vec<u8>> = None;
        let mut entries: Vec<(String, Vec<u8>)> = Vec::with_capacity(raw.len());
        for (name, bytes) in raw {
            match name.as_str() {
                "manifest.json" => manifest_bytes = Some(bytes),
                "semantics.json" => semantics_bytes = Some(bytes),
                _ => entries.push((name, bytes)),
            }
        }

        let manifest_bytes = manifest_bytes.ok_or(Error::NoManifest)?;
        let semantics_bytes = semantics_bytes.ok_or(Error::NoSemantics)?;
        let manifest: Manifest =
            serde_json::from_slice(&manifest_bytes).map_err(|e| Error::InvalidJson {
                file: "manifest.json".to_string(),
                detail: e.to_string(),
            })?;
        manifest.validate()?;
        let semantics: Semantics =
            serde_json::from_slice(&semantics_bytes).map_err(|e| Error::InvalidJson {
                file: "semantics.json".to_string(),
                detail: e.to_string(),
            })?;

        let doc = LilimDoc {
            manifest,
            semantics,
            entries,
        };

        // Every listed file must be here, with the bytes the manifest recorded.
        for file in &doc.manifest.files {
            let bytes = doc.entry(&file.path).ok_or_else(|| Error::MissingGeometry {
                path: file.path.clone(),
            })?;
            let actual = hex(&sha256(bytes));
            if !actual.eq_ignore_ascii_case(&file.sha256) {
                return Err(Error::HashMismatch {
                    path: file.path.clone(),
                    expected: file.sha256.clone(),
                    actual,
                });
            }
        }
        // And every geometry entry must be listed, or its bytes would go unverified.
        for (name, _) in &doc.entries {
            if name.starts_with("geometry/") && doc.manifest.hash_of(name).is_none() {
                return Err(Error::UnlistedGeometry { path: name.clone() });
            }
        }
        doc.semantics.validate(&doc.manifest)?;

        let mut report = OpenReport::new();
        for item in &doc.semantics.items {
            report.push(
                &item.id,
                item.name.as_deref(),
                &item.class,
                Status::Opened,
                None,
            );
        }
        Ok((doc, report))
    }

    /// Writes the file atomically: a temporary file beside it, then a rename. A failed write leaves
    /// no partial `.lilim` behind.
    pub fn write(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        let path = path.as_ref();
        let dir = match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        };
        let stem = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "model.lilim".to_string());
        let mut hasher = DefaultHasher::new();
        stem.hash(&mut hasher);
        std::process::id().hash(&mut hasher);
        let tmp = dir.join(format!(".{stem}.{:x}.tmp", hasher.finish()));

        let attempt = (|| -> Result<(), Error> {
            let file = File::create(&tmp)?;
            let mut writer = BufWriter::new(file);
            self.write_zip(&mut writer)?;
            writer.flush()?;
            let file = writer
                .into_inner()
                .map_err(|e| Error::Io { detail: e.to_string() })?;
            file.sync_all()?;
            Ok(())
        })();
        match attempt {
            Ok(()) => {
                fs::rename(&tmp, path)?;
                Ok(())
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    /// The whole file as bytes, for a test or a transfer that does not touch the filesystem.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        let mut buffer = Cursor::new(Vec::new());
        self.write_zip(&mut buffer)?;
        Ok(buffer.into_inner())
    }

    fn write_zip<W: Write + Seek>(&self, sink: &mut W) -> Result<(), Error> {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut zip = ZipWriter::new(sink);

        let manifest = serde_json::to_vec_pretty(&self.manifest).map_err(|e| {
            Error::InvalidJson {
                file: "manifest.json".to_string(),
                detail: e.to_string(),
            }
        })?;
        let semantics = serde_json::to_vec_pretty(&self.semantics).map_err(|e| {
            Error::InvalidJson {
                file: "semantics.json".to_string(),
                detail: e.to_string(),
            }
        })?;

        zip.start_file("manifest.json", options)?;
        zip.write_all(&manifest)?;
        zip.start_file("semantics.json", options)?;
        zip.write_all(&semantics)?;
        for (name, bytes) in &self.entries {
            zip.start_file(name.as_str(), options)?;
            zip.write_all(bytes)?;
        }
        zip.finish()?;
        Ok(())
    }

    /// Adds a geometry file under `geometry/<id>.<ext>` and records its hash. Adding the same id
    /// again replaces it, which is what an app re-exporting an item does.
    pub fn add_geometry(
        &mut self,
        id: &str,
        kind: GeometryKind,
        bytes: &[u8],
    ) -> Result<String, Error> {
        if !is_geometry_id(id) {
            return Err(Error::BadId {
                id: id.to_string(),
                why: "a geometry id is [a-z0-9_-]{1,64}",
            });
        }
        let path = format!("geometry/{id}.{}", kind.ext());
        let hash = hex(&sha256(bytes));
        self.entries.retain(|(name, _)| name != &path);
        self.entries.push((path.clone(), bytes.to_vec()));
        self.manifest.files.retain(|file| file.path != path);
        self.manifest.files.push(FileRef {
            path: path.clone(),
            sha256: hash,
            extra: Map::new(),
        });
        Ok(path)
    }

    /// Replaces the bytes of a geometry file already in the document and updates its hash, so the
    /// file stays consistent for the next reader.
    pub fn set_geometry(&mut self, path: &str, bytes: &[u8]) -> Result<(), Error> {
        let slot = self
            .entries
            .iter_mut()
            .find(|(name, _)| name == path)
            .ok_or_else(|| Error::MissingGeometry {
                path: path.to_string(),
            })?;
        slot.1 = bytes.to_vec();
        let hash = hex(&sha256(bytes));
        match self.manifest.files.iter_mut().find(|f| f.path == path) {
            Some(file) => file.sha256 = hash,
            None => self.manifest.files.push(FileRef {
                path: path.to_string(),
                sha256: hash,
                extra: Map::new(),
            }),
        }
        Ok(())
    }

    /// Adds an entry under `extra/<app>/`, which only that app can read back and every other app
    /// carries untouched.
    pub fn add_extra(&mut self, app: App, name: &str, bytes: &[u8]) -> Result<String, Error> {
        if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
            return Err(Error::UnsafePath {
                path: name.to_string(),
            });
        }
        let path = format!("{}/{}", app.extra_dir(), name);
        self.entries.retain(|(seen, _)| seen != &path);
        self.entries.push((path.clone(), bytes.to_vec()));
        Ok(path)
    }

    /// The bytes of any entry other than the two JSON documents, which are read with
    /// [`LilimDoc::manifest_json`] and [`LilimDoc::semantics_json`].
    pub fn entry(&self, path: &str) -> Option<&[u8]> {
        self.entries
            .iter()
            .find(|(name, _)| name == path)
            .map(|(_, bytes)| bytes.as_slice())
    }

    /// Every entry except the two JSON documents, in zip order.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.entries
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
    }

    pub fn items(&self) -> &[Item] {
        &self.semantics.items
    }

    pub fn set_title(&mut self, title: &str) {
        self.manifest.title = Some(title.to_string());
    }

    pub fn title(&self) -> Option<&str> {
        self.manifest.title.as_deref()
    }

    /// The manifest as the bytes a reader would see.
    pub fn manifest_json(&self) -> Result<Vec<u8>, Error> {
        serde_json::to_vec_pretty(&self.manifest).map_err(|e| Error::InvalidJson {
            file: "manifest.json".to_string(),
            detail: e.to_string(),
        })
    }

    /// The semantics as the bytes a reader would see.
    pub fn semantics_json(&self) -> Result<Vec<u8>, Error> {
        serde_json::to_vec_pretty(&self.semantics).map_err(|e| Error::InvalidJson {
            file: "semantics.json".to_string(),
            detail: e.to_string(),
        })
    }

    /// Any key of the manifest this reader does not know, kept for a write-back.
    pub fn manifest_extra(&self) -> &Map<String, Value> {
        &self.manifest.extra
    }
}

/// `[a-z0-9_-]{1,64}`: what may name a geometry file.
pub fn is_geometry_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Refuses an entry name that is not UTF-8, that is absolute, that walks up, or that carries a
/// backslash or a control character.
fn check_entry_path(name: &str) -> Result<(), Error> {
    let unsafe_path = || Error::UnsafePath {
        path: name.to_string(),
    };
    if name.is_empty() || name.starts_with('/') || name.contains('\\') {
        return Err(unsafe_path());
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(unsafe_path());
    }
    if name
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(unsafe_path());
    }
    Ok(())
}

/// The SHA-256 of a geometry entry, as the lowercase hex the manifest records.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&sha256(bytes))
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().into()
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Io {
            detail: e.to_string(),
        }
    }
}
