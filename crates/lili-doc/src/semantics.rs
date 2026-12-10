//! `semantics.json`: layers, levels and the items that name a geometry file.
//!
//! The keep rule lives here as much as in the reader: every struct carries a `flatten` map of the
//! keys this version does not know, and `class` is a plain string that is never rewritten.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::Error;
use crate::manifest::Manifest;

/// Classes v0 defines. An app treats any other string as `generic` for what it shows, and writes the
/// original string back.
pub const KNOWN_CLASSES: [&str; 7] = [
    "generic", "wall", "slab", "column", "beam", "door", "window",
];

/// Where an item's geometry sits, as a plain transform applied to the file as stored.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Placement {
    pub origin_mm: [f64; 3],
    pub rotation_deg: [f64; 3],
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

impl Default for Placement {
    fn default() -> Self {
        Placement {
            origin_mm: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Layer {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Level {
    pub id: String,
    pub name: String,
    pub elevation_mm: f64,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// An open string. Never rewritten, never lowered to `generic` on the way out.
    pub class: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<Placement>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

impl Item {
    /// An item with the fields v0 needs and nothing else.
    pub fn new(id: &str, class: &str) -> Item {
        Item {
            id: id.to_string(),
            name: None,
            class: class.to_string(),
            geometry: None,
            layer: None,
            level: None,
            placement: None,
            extra: Map::new(),
        }
    }

    /// Whether this version knows the class. An app shows an unknown class as generic and keeps it.
    pub fn class_is_known(&self) -> bool {
        KNOWN_CLASSES.contains(&self.class.as_str())
    }
}

/// `semantics.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Semantics {
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub levels: Vec<Level>,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

impl Default for Semantics {
    fn default() -> Self {
        Semantics {
            layers: Vec::new(),
            levels: Vec::new(),
            items: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl Semantics {
    /// Refuses a dangling `layer`, `level` or `geometry`, and an item or a layer id that is not usable.
    /// A `geometry` that is present must name a file the manifest lists.
    pub fn validate(&self, manifest: &Manifest) -> Result<(), Error> {
        for layer in &self.layers {
            if layer.id.is_empty() {
                return Err(Error::BadId {
                    id: layer.id.clone(),
                    why: "a layer id is empty",
                });
            }
        }
        for level in &self.levels {
            if level.id.is_empty() {
                return Err(Error::BadId {
                    id: level.id.clone(),
                    why: "a level id is empty",
                });
            }
        }
        for (i, item) in self.items.iter().enumerate() {
            if item.id.is_empty() {
                return Err(Error::BadId {
                    id: item.id.clone(),
                    why: "an item id is empty",
                });
            }
            if self.items[..i].iter().any(|other| other.id == item.id) {
                return Err(Error::BadId {
                    id: item.id.clone(),
                    why: "two items share an id",
                });
            }
            if let Some(layer) = &item.layer {
                if !self.layers.iter().any(|l| &l.id == layer) {
                    return Err(Error::DanglingId {
                        item: item.id.clone(),
                        kind: "layer",
                        id: layer.clone(),
                    });
                }
            }
            if let Some(level) = &item.level {
                if !self.levels.iter().any(|l| &l.id == level) {
                    return Err(Error::DanglingId {
                        item: item.id.clone(),
                        kind: "level",
                        id: level.clone(),
                    });
                }
            }
            if let Some(geometry) = &item.geometry {
                if manifest.hash_of(geometry).is_none() {
                    return Err(Error::DanglingId {
                        item: item.id.clone(),
                        kind: "geometry",
                        id: geometry.clone(),
                    });
                }
            }
        }
        Ok(())
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }
}
