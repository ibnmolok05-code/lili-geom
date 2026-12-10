//! The refusals and the keep rule of the specification, one test each.
//!
//! Every test here names the rule it holds: section 5.1 (nothing is dropped because it is not
//! understood), section 7 (the refusal list), and section 8's acceptance items that do not need an
//! app.

use std::io::{Cursor, Read, Write};

use lili_doc::{
    App, Error, GeometryKind, Item, Layer, Level, LilimDoc, OpenReport, Placement, Status,
    MAX_ENTRIES,
};
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

// ---------------------------------------------------------------- helpers

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for (name, bytes) in entries {
        writer.start_file(*name, options).expect("start_file");
        writer.write_all(bytes).expect("write_all");
    }
    writer.finish().expect("finish").into_inner()
}

fn entry_of(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut file = archive.by_name(name).expect("entry");
    let mut out = Vec::new();
    file.read_to_end(&mut out).expect("read");
    out
}

fn json_of(bytes: &[u8], name: &str) -> Value {
    serde_json::from_slice(&entry_of(bytes, name)).expect("json")
}

/// A manifest that every test can start from, with one geometry file and one item.
fn good_manifest(geometry_hash: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "format": "lilim",
        "version": 0,
        "units": "mm",
        "writer": { "app": "cad", "version": "0.21.0" },
        "created": "2026-12-10T18:00:00Z",
        "title": "plan",
        "kernel": "lili-geom v0.2.0",
        "files": [ { "path": "geometry/rect1.dxf", "sha256": geometry_hash } ]
    }))
    .expect("json")
}

fn good_semantics() -> Vec<u8> {
    serde_json::to_vec(&json!({
        "layers": [ { "id": "L1", "name": "WALLS", "color": "#ff0000", "visible": true } ],
        "levels": [ { "id": "V1", "name": "Ground", "elevation_mm": 0 } ],
        "items": [ { "id": "rect1", "name": "Wall A", "class": "wall",
                     "geometry": "geometry/rect1.dxf", "layer": "L1", "level": "V1",
                     "placement": { "origin_mm": [0, 0, 0], "rotation_deg": [0, 0, 0] } } ]
    }))
    .expect("json")
}

const DXF: &[u8] = b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n";

fn good_file() -> Vec<u8> {
    let hash = lili_doc::sha256_hex(DXF);
    zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("semantics.json", &good_semantics()),
        ("geometry/rect1.dxf", DXF),
    ])
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("lili-doc-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

// ---------------------------------------------------------------- a file that is written and read

#[test]
fn a_written_file_reads_back_with_its_item_and_its_layer() {
    let dir = temp_dir("roundtrip");
    let path = dir.join("plan.lilim");

    let mut doc = LilimDoc::new(App::Cad, "0.21.0");
    doc.set_title("plan");
    doc.semantics.layers.push(Layer {
        id: "L1".to_string(),
        name: "WALLS".to_string(),
        color: Some("#ff0000".to_string()),
        visible: Some(true),
        extra: Default::default(),
    });
    doc.semantics.levels.push(Level {
        id: "V1".to_string(),
        name: "Ground".to_string(),
        elevation_mm: 0.0,
        extra: Default::default(),
    });
    let mut item = Item::new("rect1", "generic");
    item.name = Some("Wall A".to_string());
    item.layer = Some("L1".to_string());
    item.level = Some("V1".to_string());
    item.placement = Some(Placement::default());
    doc.semantics.items.push(item);
    let geometry = doc
        .add_geometry("rect1", GeometryKind::Dxf, DXF)
        .expect("add_geometry");
    doc.semantics.item_mut("rect1").expect("item").geometry = Some(geometry);

    doc.write(&path).expect("write");

    let (read, report) = LilimDoc::read(&path).expect("read");
    assert_eq!(read.title(), Some("plan"));
    assert_eq!(read.items().len(), 1);
    let item = read.semantics.item("rect1").expect("item");
    assert_eq!(item.class, "generic");
    assert_eq!(item.name.as_deref(), Some("Wall A"));
    assert_eq!(item.layer.as_deref(), Some("L1"));
    assert_eq!(read.semantics.layers[0].name, "WALLS");
    assert_eq!(read.entry("geometry/rect1.dxf"), Some(DXF));
    assert_eq!(
        read.manifest.hash_of("geometry/rect1.dxf"),
        Some(lili_doc::sha256_hex(DXF).as_str())
    );
    assert_eq!(report.counts().opened, 1);
    assert!(report.counts().is_clean());
    assert_eq!(report.exit_code(), 0);
}

#[test]
fn an_arabic_title_and_name_round_trip_byte_identically() {
    // Acceptance item 3: a file titled and named in Arabic round-trips through a read and a write.
    let mut doc = LilimDoc::new(App::ThreeD, "0.9.0");
    doc.set_title("مخطط الدور الأرضي");
    let mut item = Item::new("wall1", "wall");
    item.name = Some("حائط المدخل".to_string());
    doc.semantics.items.push(item);
    let path = doc
        .add_geometry("wall1", GeometryKind::Step, b"ISO-10303-21;\n")
        .expect("add_geometry");
    doc.semantics.item_mut("wall1").expect("item").geometry = Some(path);
    doc.add_extra(App::ThreeD, "ملاحظات.txt", "نص عربي".as_bytes())
        .expect("extra");

    let first = doc.to_bytes().expect("to_bytes");
    let (read, _) = LilimDoc::from_bytes(&first).expect("read");
    let second = read.to_bytes().expect("to_bytes");

    assert_eq!(json_of(&first, "manifest.json"), json_of(&second, "manifest.json"));
    assert_eq!(
        json_of(&first, "semantics.json"),
        json_of(&second, "semantics.json")
    );
    assert_eq!(
        entry_of(&second, "extra/3d/ملاحظات.txt"),
        "نص عربي".as_bytes()
    );
    assert_eq!(json_of(&second, "manifest.json")["title"], "مخطط الدور الأرضي");
    assert_eq!(
        json_of(&second, "semantics.json")["items"][0]["name"],
        "حائط المدخل"
    );
}

// ---------------------------------------------------------------- the keep rule, section 5.1

#[test]
fn unknown_keys_are_kept_at_every_level() {
    let hash = lili_doc::sha256_hex(DXF);
    let manifest = serde_json::to_vec(&json!({
        "format": "lilim", "version": 0, "units": "mm",
        "writer": { "app": "bim", "version": "1.0.0", "build": "abc123" },
        "created": "2026-12-10T18:00:00Z",
        "files": [ { "path": "geometry/rect1.dxf", "sha256": hash, "note": "kept" } ],
        "future_key": { "nested": [1, 2, 3] }
    }))
    .expect("json");
    let semantics = serde_json::to_vec(&json!({
        "layers": [ { "id": "L1", "name": "WALLS", "hatch": "solid" } ],
        "levels": [ { "id": "V1", "name": "Ground", "elevation_mm": 0, "grid": true } ],
        "items": [ { "id": "rect1", "class": "column", "geometry": "geometry/rect1.dxf",
                     "ifc_guid": "3kQ9", "psets": { "Pset_WallCommon": { "IsExternal": true } } } ],
        "schema": "v0-plus"
    }))
    .expect("json");
    let bytes = zip_of(&[
        ("manifest.json", &manifest),
        ("semantics.json", &semantics),
        ("geometry/rect1.dxf", DXF),
    ]);

    let (doc, _) = LilimDoc::from_bytes(&bytes).expect("read");
    let written = doc.to_bytes().expect("write");
    let manifest = json_of(&written, "manifest.json");
    let semantics = json_of(&written, "semantics.json");

    assert_eq!(manifest["future_key"], json!({ "nested": [1, 2, 3] }));
    assert_eq!(manifest["writer"]["build"], "abc123");
    assert_eq!(manifest["files"][0]["note"], "kept");
    assert_eq!(semantics["schema"], "v0-plus");
    assert_eq!(semantics["layers"][0]["hatch"], "solid");
    assert_eq!(semantics["levels"][0]["grid"], true);
    assert_eq!(semantics["items"][0]["ifc_guid"], "3kQ9");
    assert_eq!(
        semantics["items"][0]["psets"]["Pset_WallCommon"]["IsExternal"],
        true
    );
}

#[test]
fn an_unknown_class_is_written_back_verbatim_and_never_lowered() {
    // A CAD file carrying a class this version does not define: the string survives the round trip.
    let hash = lili_doc::sha256_hex(DXF);
    let semantics = serde_json::to_vec(&json!({
        "items": [ { "id": "rect1", "class": "curtain_wall", "geometry": "geometry/rect1.dxf" } ]
    }))
    .expect("json");
    let bytes = zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("semantics.json", &semantics),
        ("geometry/rect1.dxf", DXF),
    ]);

    let (doc, report) = LilimDoc::from_bytes(&bytes).expect("read");
    assert_eq!(report.counts().opened, 1, "the crate opens items; the app lowers them");
    assert!(!doc.semantics.item("rect1").expect("item").class_is_known());

    let written = doc.to_bytes().expect("write");
    assert_eq!(
        json_of(&written, "semantics.json")["items"][0]["class"],
        "curtain_wall"
    );
}

#[test]
fn geometry_an_app_cannot_read_is_carried_byte_for_byte() {
    let opaque: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
    let hash = lili_doc::sha256_hex(&opaque);
    let semantics = serde_json::to_vec(&json!({
        "items": [ { "id": "solid1", "class": "generic", "geometry": "geometry/solid1.step",
                     "unknown_key": 7 } ]
    }))
    .expect("json");
    let manifest = serde_json::to_vec(&json!({
        "format": "lilim", "version": 0, "units": "mm",
        "writer": { "app": "3d", "version": "0.9.0" },
        "created": "2026-12-10T18:00:00Z",
        "files": [ { "path": "geometry/solid1.step", "sha256": hash } ]
    }))
    .expect("json");
    let bytes = zip_of(&[
        ("manifest.json", &manifest),
        ("semantics.json", &semantics),
        ("geometry/solid1.step", &opaque),
    ]);

    let (doc, _) = LilimDoc::from_bytes(&bytes).expect("read");
    let written = doc.to_bytes().expect("write");
    assert_eq!(entry_of(&written, "geometry/solid1.step"), opaque);
    assert_eq!(
        json_of(&written, "manifest.json")["files"][0]["sha256"],
        lili_doc::sha256_hex(&opaque)
    );
    assert_eq!(json_of(&written, "semantics.json")["items"][0]["unknown_key"], 7);
}

#[test]
fn another_apps_extra_entry_is_carried_byte_for_byte() {
    let hash = lili_doc::sha256_hex(DXF);
    let extra: Vec<u8> = vec![0u8, 1, 2, 255, 254, 0, 7];
    let bytes = zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("semantics.json", &good_semantics()),
        ("geometry/rect1.dxf", DXF),
        ("extra/bim/families.bin", &extra),
    ]);

    let (doc, _) = LilimDoc::from_bytes(&bytes).expect("read");
    assert_eq!(doc.entry("extra/bim/families.bin"), Some(extra.as_slice()));
    let written = doc.to_bytes().expect("write");
    assert_eq!(entry_of(&written, "extra/bim/families.bin"), extra);
}

#[test]
fn a_file_that_opens_cleanly_is_not_reported_as_dirty() {
    let (_, report) = LilimDoc::from_bytes(&good_file()).expect("read");
    assert!(report.counts().is_clean());
    assert_eq!(report.summary_line(), "Opened 1");
    assert_eq!(report.exit_code(), 0);
}

// ---------------------------------------------------------------- the refusal list, section 7

fn refusal(bytes: &[u8]) -> Error {
    LilimDoc::from_bytes(bytes).err().expect("a refusal")
}

#[test]
fn not_a_zip_is_named() {
    let error = refusal(b"this is not a zip file at all");
    assert_eq!(error.reason(), "not_a_zip");
}

#[test]
fn a_truncated_zip_is_named() {
    let whole = good_file();
    let error = refusal(&whole[..whole.len() / 2]);
    assert_eq!(error.reason(), "not_a_zip");
}

#[test]
fn no_manifest_is_named() {
    let error = refusal(&zip_of(&[("semantics.json", &good_semantics())]));
    assert_eq!(error.reason(), "no_manifest");
}

#[test]
fn no_semantics_is_named() {
    let hash = lili_doc::sha256_hex(DXF);
    let error = refusal(&zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("geometry/rect1.dxf", DXF),
    ]));
    assert_eq!(error.reason(), "no_semantics");
}

#[test]
fn a_wrong_format_is_named() {
    let hash = lili_doc::sha256_hex(DXF);
    let mut manifest: Value = serde_json::from_slice(&good_manifest(&hash)).expect("json");
    manifest["format"] = json!("lilim-v2");
    let error = refusal(&zip_of(&[
        ("manifest.json", &serde_json::to_vec(&manifest).expect("json")),
        ("semantics.json", &good_semantics()),
        ("geometry/rect1.dxf", DXF),
    ]));
    assert_eq!(error.reason(), "wrong_format");
}

#[test]
fn a_newer_version_is_refused_and_names_its_writer() {
    let hash = lili_doc::sha256_hex(DXF);
    let mut manifest: Value = serde_json::from_slice(&good_manifest(&hash)).expect("json");
    manifest["version"] = json!(1);
    manifest["writer"] = json!({ "app": "bim", "version": "2.4.0" });
    let error = refusal(&zip_of(&[
        ("manifest.json", &serde_json::to_vec(&manifest).expect("json")),
        ("semantics.json", &good_semantics()),
        ("geometry/rect1.dxf", DXF),
    ]));
    assert_eq!(error.reason(), "newer_version");
    let message = error.to_string();
    assert!(message.contains("bim 2.4.0"), "the message names the writer: {message}");
}

#[test]
fn units_other_than_mm_are_refused() {
    let hash = lili_doc::sha256_hex(DXF);
    let mut manifest: Value = serde_json::from_slice(&good_manifest(&hash)).expect("json");
    manifest["units"] = json!("inch");
    let error = refusal(&zip_of(&[
        ("manifest.json", &serde_json::to_vec(&manifest).expect("json")),
        ("semantics.json", &good_semantics()),
        ("geometry/rect1.dxf", DXF),
    ]));
    assert_eq!(error.reason(), "wrong_units");
}

#[test]
fn a_hash_mismatch_is_refused() {
    let hash = lili_doc::sha256_hex(b"the bytes the writer meant to record");
    let error = refusal(&zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("semantics.json", &good_semantics()),
        ("geometry/rect1.dxf", DXF),
    ]));
    assert_eq!(error.reason(), "hash_mismatch");
}

#[test]
fn an_unsafe_path_is_refused() {
    let hash = lili_doc::sha256_hex(DXF);
    let error = refusal(&zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("semantics.json", &good_semantics()),
        ("geometry/rect1.dxf", DXF),
        ("../escaped.txt", b"no"),
    ]));
    assert_eq!(error.reason(), "unsafe_path");
}

#[test]
fn an_absolute_path_is_refused() {
    let hash = lili_doc::sha256_hex(DXF);
    let error = refusal(&zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("semantics.json", &good_semantics()),
        ("geometry/rect1.dxf", DXF),
        ("/etc/passwd", b"no"),
    ]));
    assert_eq!(error.reason(), "unsafe_path");
}

#[test]
fn geometry_the_manifest_does_not_list_is_refused() {
    let hash = lili_doc::sha256_hex(DXF);
    let error = refusal(&zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("semantics.json", &good_semantics()),
        ("geometry/rect1.dxf", DXF),
        ("geometry/sneaked.step", b"unverified"),
    ]));
    assert_eq!(error.reason(), "unlisted_geometry");
}

#[test]
fn geometry_the_manifest_lists_but_the_zip_lacks_is_refused() {
    let error = refusal(&zip_of(&[
        ("manifest.json", &good_manifest(&lili_doc::sha256_hex(b"gone"))),
        ("semantics.json", &good_semantics()),
    ]));
    assert_eq!(error.reason(), "missing_geometry");
}

#[test]
fn a_dangling_layer_is_refused() {
    let hash = lili_doc::sha256_hex(DXF);
    let semantics = serde_json::to_vec(&json!({
        "items": [ { "id": "rect1", "class": "generic", "geometry": "geometry/rect1.dxf",
                     "layer": "L9" } ]
    }))
    .expect("json");
    let error = refusal(&zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("semantics.json", &semantics),
        ("geometry/rect1.dxf", DXF),
    ]));
    assert_eq!(error.reason(), "dangling_id");
}

#[test]
fn an_item_whose_geometry_is_not_listed_is_refused() {
    let hash = lili_doc::sha256_hex(DXF);
    let semantics = serde_json::to_vec(&json!({
        "items": [ { "id": "rect1", "class": "generic", "geometry": "geometry/other.step" } ]
    }))
    .expect("json");
    let error = refusal(&zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("semantics.json", &semantics),
        ("geometry/rect1.dxf", DXF),
    ]));
    assert_eq!(error.reason(), "dangling_id");
}

#[test]
fn too_many_entries_are_refused() {
    let hash = lili_doc::sha256_hex(DXF);
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        ("manifest.json".to_string(), good_manifest(&hash)),
        ("semantics.json".to_string(), good_semantics()),
        ("geometry/rect1.dxf".to_string(), DXF.to_vec()),
    ];
    for i in 0..MAX_ENTRIES {
        entries.push((format!("extra/cad/{i}.bin"), Vec::new()));
    }
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for (name, bytes) in &entries {
        writer.start_file(name.as_str(), options).expect("start_file");
        writer.write_all(bytes).expect("write_all");
    }
    let bytes = writer.finish().expect("finish").into_inner();
    let error = refusal(&bytes);
    assert_eq!(error.reason(), "limit_exceeded");
}

#[test]
fn a_zip_bomb_ratio_is_refused() {
    let hash = lili_doc::sha256_hex(DXF);
    let zeros = vec![0u8; 4 * 1024 * 1024];
    let error = refusal(&zip_of(&[
        ("manifest.json", &good_manifest(&hash)),
        ("semantics.json", &good_semantics()),
        ("geometry/rect1.dxf", DXF),
        ("extra/cad/bomb.bin", &zeros),
    ]));
    assert_eq!(error.reason(), "limit_exceeded");
}

#[test]
fn a_bad_geometry_id_is_refused() {
    let mut doc = LilimDoc::new(App::Cad, "0.21.0");
    assert_eq!(
        doc.add_geometry("Wall 1", GeometryKind::Dxf, DXF)
            .err()
            .expect("refused")
            .reason(),
        "bad_id"
    );
    assert_eq!(
        doc.add_geometry("UPPER", GeometryKind::Dxf, DXF)
            .err()
            .expect("refused")
            .reason(),
        "bad_id"
    );
}

// ---------------------------------------------------------------- writing

#[test]
fn a_failed_write_leaves_no_partial_file() {
    let dir = temp_dir("atomic");
    let missing = dir.join("not-a-directory").join("plan.lilim");
    let doc = LilimDoc::new(App::Cad, "0.21.0");
    assert!(doc.write(&missing).is_err());
    assert!(!missing.exists());
    // And nothing was left beside it either.
    let leftovers: Vec<_> = std::fs::read_dir(&dir).expect("read_dir").collect();
    assert!(leftovers.is_empty(), "no temporary file was left: {leftovers:?}");
}

#[test]
fn a_write_over_an_existing_file_replaces_it() {
    let dir = temp_dir("replace");
    let path = dir.join("plan.lilim");
    let first = LilimDoc::new(App::Cad, "0.21.0");
    first.write(&path).expect("write");
    let mut second = LilimDoc::new(App::Cad, "0.21.0");
    second.set_title("second");
    second.write(&path).expect("write again");
    let (read, _) = LilimDoc::read(&path).expect("read");
    assert_eq!(read.title(), Some("second"));
}

// ---------------------------------------------------------------- the report

#[test]
fn the_report_orders_skips_first_and_sets_the_exit_code() {
    let mut report = OpenReport::new();
    report.push("w1", Some("Wall"), "wall", Status::Opened, None);
    report.push("c1", Some("Column"), "column", Status::KeptNotShown, Some("step_not_readable"));
    report.push("x1", None, "unknown", Status::Skipped, Some("geometry_missing"));
    report.push("d1", Some("Door"), "door", Status::Lowered, Some("class_read_as_generic"));

    let counts = report.counts();
    assert_eq!(counts.opened, 1);
    assert_eq!(counts.lowered, 1);
    assert_eq!(counts.kept_not_shown, 1);
    assert_eq!(counts.skipped, 1);
    assert!(!counts.is_clean());
    assert_eq!(report.exit_code(), 4);
    assert_eq!(
        report.summary_line(),
        "Opened 1 · Lowered 1 · Kept, not shown 1 · Skipped 1"
    );
    let order: Vec<&str> = report.ordered().iter().map(|e| e.item.as_str()).collect();
    assert_eq!(order, vec!["x1", "d1", "c1", "w1"]);
    let text = report.to_text();
    assert!(text.starts_with("Opened 1 · Lowered 1 · Kept, not shown 1 · Skipped 1\n"));
    assert!(text.contains("Skipped\tx1\t\tunknown\tgeometry_missing"));
}

#[test]
fn a_report_with_no_skip_exits_zero() {
    let mut report = OpenReport::new();
    report.push("c1", None, "column", Status::KeptNotShown, Some("step_not_readable"));
    assert_eq!(report.exit_code(), 0);
}
