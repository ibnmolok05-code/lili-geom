# .lilim, the shared Lili model file: specification v0

This is the description that comes before any code. It supersedes lili-document-format-v0.md; the decisions there stand. Status: v0 final, with the two closing points from review (the keep-what-you-do-not-understand rule in 5.1 and the on-screen open report in 5.2). Changing it needs a reason written in the change.

What is built, as of 10 December 2026: the `lili-doc` crate (`crates/lili-doc`) reads and writes the
container with its own tests, and the three apps have an adapter that opens a `.lilim` and reports
what it did: `cadcraft-cli` writes one from a drawing and reads it back, `sketcraft-cli` opens its
DXF items as sketches, and `bimcraft-cli` opens them as CAD underlays. Acceptance test 1 of section
8 runs in CI (`.github/workflows/cross-app.yml`). Not built yet: STEP bodies (section 8 test 2), the
Arabic round trip (test 3), the keep-rule round trip (test 6), and the on-screen dialog (5.2 is done
for the command lines only: the report goes to stderr, and CAD exits 4 when an item was skipped).

Decisions fixed by the owner: zip container; one crate `lili-doc` inside the lili-geom repo; the extension `.lilim` is for exchange only (each app keeps saving in its own format; `.lilim` is exported and opened, never the default save).

## 1. The file

A `.lilim` is a ZIP (deflate or stored; no encryption, no zip64 needed under 4 GB, no nested zips). Names inside use UTF-8, `/` separators, no `..` and no absolute paths. A reader refuses a name that breaks these rules and any entry over the size limits in 7.

```
model.lilim
  manifest.json             required
  semantics.json            required (may be minimal)
  geometry/<id>.step        0 or more solids, STEP AP203/AP214/AP242, units mm
  geometry/<id>.dxf         0 or more 2D drawings, ASCII DXF, units mm
  extra/<app>/...           0 or more, the writer's own data, opaque to others
```
`<id>` is `[a-z0-9_-]{1,64}`. `<app>` is one of `cad`, `bim`, `3d`.

## 2. manifest.json
```json
{
  "format": "lilim",
  "version": 0,
  "units": "mm",
  "writer": { "app": "cad|bim|3d", "version": "0.21.0" },
  "created": "2026-12-10T18:00:00Z",
  "title": "free text, UTF-8, may be Arabic",
  "kernel": "lili-geom v0.2.0",
  "files": [ { "path": "geometry/wall1.step", "sha256": "<hex>" } ]
}
```
- `format` must equal `lilim`. `version` is an integer; a reader of version N refuses N+1 or higher, with a message saying which app and version wrote it. Unknown keys are kept and written back.
- `units` is always `mm` in v0. A writer working in other units converts before writing.
- `files` lists every entry under `geometry/` with its SHA-256. A reader verifies it and refuses on a mismatch. `extra/` is not listed and is not verified.

## 3. semantics.json
```json
{
  "layers":  [ { "id": "L1", "name": "WALLS", "color": "#ff0000", "visible": true } ],
  "levels":  [ { "id": "V1", "name": "Ground", "elevation_mm": 0 } ],
  "items": [
    { "id": "wall1", "name": "Wall A", "class": "wall",
      "geometry": "geometry/wall1.step", "layer": "L1", "level": "V1",
      "placement": { "origin_mm": [0,0,0], "rotation_deg": [0,0,0] } }
  ]
}
```
- `class` is an open string. The names `generic, wall, slab, column, beam, door, window` are the ones v0 defines. An app that does not know a class treats the item as `generic` for what it shows and does, but keeps the original string (see 5.1).
- `geometry` must name a file listed in the manifest. A DXF item is a 2D drawing placed on the XY plane of its level.
- `layer` and `level` are optional and, when present, must name an id defined above. A dangling id is an error.
- Names are UTF-8 and kept exactly as written, with no normalisation, including Arabic and right-to-left text.
- Placement is a plain transform applied to the geometry file as stored; there is no scale.

## 4. What is NOT in v0 (and does not survive)
Edit history and feature trees; sketch constraints and parameters; dimensions, hatches, blocks, text styles beyond what the DXF holds; BIM families, materials, schedules, quantities, and relationships such as a door hosted in a wall; IFC property sets; splines (no exact curve form in the kernel yet, so they stay as DXF entities and are not converted); anything in `extra/`, which only the writing app can read back.

## 5. Who writes and who reads

| App | Writes | Reads |
|---|---|---|
| cad (Lili CAD) | DXF drawings, layers | DXF items and layers. A STEP solid shows as a plan outline only, or is listed as unsupported in the open report |
| 3d (Lili 3D) | STEP solids, names, DXF sketches | STEP solids as dead bodies (no history); DXF items as sketches |
| bim (Lili BIM) | STEP solids with class and level; plans as DXF | everything: a classed item becomes a native element; an unknown or failed one becomes a `generic` body; a DXF item becomes a 2D underlay |

Every reader produces an **open report**: items opened, items degraded (and why), items skipped (and why). 

### 5.1 The keep rule: nothing is dropped because it is not understood

This holds for every layer of the file and in every app, on every read and every write.
- **Unknown keys** in manifest.json, semantics.json, any layer, level or item are kept and written back unchanged, in the same place.
- **Unknown or unsupported `class`**: the item's `class` string is kept verbatim. If CAD opens a BIM file with a `column` and writes it again, the item is still `column`. The app shows it as generic, and writes the original string back. Nothing is rewritten as `generic`.
- **Unsupported geometry**: a geometry file the app cannot display or edit (CAD with a STEP solid, for example) is still carried: its bytes are kept untouched and written back with the same hash, and its item entry (name, class, layer, level, placement and all unknown keys) is kept. The item appears in the open report as "kept, not shown".
- **`extra/<other app>/`** entries are carried through byte for byte even though the app cannot read them.
- **What the user changes does change.** If the user moves, edits or deletes an item the app does understand, that edit is written. If the user edits geometry of an item whose class the app does not understand, only the geometry bytes change; class and unknown keys stay. An app never edits, and never deletes, what it only carries.
- If an app cannot keep something for a technical reason, it must say so in the open report as "could not keep" before the write completes, and the user must confirm. It is never silent.

### 5.2 The open report is shown to the user, on screen

The promise is that a read drops nothing silently. A report that goes to a log breaks it, so each app shows it:
- **After every open** of a `.lilim` that has anything other than "opened" in it, a dialog appears at once, in the app's language (Arabic-first, right-to-left in the Arabic UI, with item names in the file's own text direction). One summary line: `Opened 12 · Lowered 2 · Kept, not shown 3 · Skipped 1`. Then a list, one row per affected item: name, class, status, one-line reason. Items are grouped by status, and `Skipped` and `Could not keep` come first. The dialog stays until the user closes it. It does not close on a timer and is not a toast.
- **Afterwards** a status-bar badge (`⚠ 4 items`) stays for as long as the file is open, and opens the same list.
- **Statuses**: `Opened` (shown and editable), `Lowered` (shown with less than the file had: a class read as generic, or a solid shown as an outline), `Kept, not shown` (carried untouched, section 5.1), `Skipped` (not brought in at all, with the reason, which is the only status that loses data), `Could not keep` (technical reason; asks for confirmation).
- **Save and export again**: when the user writes a native-format file (not `.lilim`) from a document that opened with `Lowered`, `Kept, not shown` or `Skipped` items, the app warns once that the native file will not contain them, with the count, and lets the user go back.
- **Buttons**: `Copy report` and `Save report` write the same list as plain UTF-8 text. When everything opened fully the app shows a one-line "Opened 12 of 12" in the status bar, with no dialog.
- **Command line and tests** (`sketcraft-cli`, `bimcraft-cli`, `cadcraft-cli`): the same report is printed to stderr as text, and as JSON with `--report FILE`. The exit code is 0 when nothing was skipped. It is 4 (unsupported, from the family's exit-code set) when any item was `Skipped`, so a script cannot miss a loss.
- Items with names or reasons in Arabic show in Arabic. The report is built by `lili-doc` as data (status, item id, name, class, reason code), and each app turns it into the on-screen text, so the three apps use the same statuses and reason codes.

Existing code each adapter builds on (verified in the repos, not yet used for `.lilim`): 3D reads DXF through `sketch.insert_dxf` and STEP through its STEP importer, and writes DXF through `sketch.export_dxf`. BIM reads DXF through `import_cad`. CAD writes DXF through its `dxf_write`. Gaps with no existing code: CAD reading STEP; BIM reading STEP as a body; any app writing `semantics.json`.

## 6. The crate: `lili-doc` (in lili-geom)
Pure Rust, no unsafe, no UI. It reads and writes the zip, validates the manifest and semantics, and verifies hashes. It does not read or write STEP or DXF content. Each app already has those, and the crate only moves the bytes. API sketch: `LilimDoc::read(path) -> Result<(LilimDoc, OpenReport)>`, `LilimDoc::write(path)`, `LilimDoc::add_geometry(id, kind, bytes)`, `LilimDoc::items()`. The three apps depend on it through the same pinned lili-geom revision (v0.2.0 until the kernel is green).

## 7. Limits and failure rules
- Entry count 4096; any single entry 512 MB; total unpacked 2 GB; a ratio above 100:1 is refused (zip bomb).
- Refused with a named reason: not a zip, no manifest, wrong `format`, a newer `version`, a hash mismatch, an unsafe path, a duplicate entry name, a limit exceeded, a dangling id.
- Writes are atomic: write to a temporary file in the same folder, then rename. A failed write leaves no partial `.lilim`.
- Arabic file names and titles round-trip unchanged (tested).

## 8. Acceptance test (before anyone says the apps share files)
Run in CI on Linux, with the files kept as artifacts:
1. cad writes `plan.lilim`: a 100 x 60 mm rectangle on layer WALLS. 3d opens it and reports one item with a 100 x 60 mm bounding box and layer WALLS. bim opens it and reports the same.
2. 3d writes `box.lilim` with a 100 x 60 x 25 mm box as STEP. bim opens it and reports a body with a 100 x 60 x 25 mm bounding box and a volume of 150,000 mm3 (the volume is measured through the kernel from the STEP, so this step needs the BIM STEP-body reader listed as a gap in section 5). cad lists it as unsupported or shows its outline, per the table above.
3. A file titled and named in Arabic round-trips byte-identically through each app's read then write.
4. Each app reads its own written file with `extra/` intact.
5. Corrupt files (bad hash, unsafe path, truncated zip) are refused with the named reason and never crash.
6. Keep rule: bim writes a `.lilim` with a column (and an unknown key on it and an `extra/bim/` entry); cad opens it and writes it again; reading the result with bim gives the same column, the same unknown key, a byte-identical STEP file with the same hash, and the same `extra/bim/` bytes.
7. Open report: opening that same file in cad shows the dialog with the column as `Kept, not shown`. The test reads the dialog's data (the report) and a screenshot of the dialog is attached. The CLI exits with 4 for a file that has a `Skipped` item and 0 for one that has none.
Screenshots of the same content open in each app are attached. Until this passes in CI, the claim is "specified", not "working".

## 9. Order of work
1. Kernel green and one pin (v0.2.0) in all three. 2. `lili-doc` crate with its own unit tests. 3. 3D adapter (it has the most existing import and export code). 4. CAD adapter. 5. BIM adapter. 6. The acceptance test in CI.
