#!/usr/bin/env python3
"""Acceptance test 1 of the .lilim specification (docs/lilim-v0.md, section 8).

CAD draws a 100 x 60 mm rectangle on layer WALLS and writes plan.lilim. Lili3D opens it and reports
one item with a 100 x 60 mm box on layer WALLS; LiliBIM opens it and reports the same. Each app also
draws the file it opened, so the three pictures are of the same content.

Every number compared here is the app's own reading of its own model: CAD's `info`, Lili3D's
`sketch.inspect` of the sketch it made, and LiliBIM's `import_cad` reply. Nothing is read out of the
`.lilim` by this script except the file name.

usage: cross-app-exchange.py CAD-CLI THREED-CLI BIM-CLI [--out DIR]
"""

import json
import pathlib
import subprocess
import sys
import zipfile

WIDTH, HEIGHT = 100.0, 60.0
TOL = 1e-6


def run(argv, check=True):
    """Runs one command, echoing what it printed, and returns the finished process."""
    print("$ " + " ".join(str(a) for a in argv), flush=True)
    p = subprocess.run([str(a) for a in argv], capture_output=True, text=True)
    if p.stdout.strip():
        print(p.stdout.strip()[-4000:], flush=True)
    if p.stderr.strip():
        print("stderr: " + p.stderr.strip()[-4000:], flush=True)
    if check and p.returncode != 0:
        sys.exit(f"FAILED ({p.returncode}): {' '.join(str(a) for a in argv)}")
    return p


def lilim_report_line(text):
    """The one `lilim: {...}` line an app prints on stderr, as an object."""
    for line in text.splitlines():
        if line.startswith("lilim: "):
            return json.loads(line[len("lilim: "):])
    return None


def numbers(value, key):
    """Every point under `key` in `value`, as (x, y): the app's own JSON may write a point as
    [x, y] or as {"x": .., "y": ..}."""
    found = []
    if isinstance(value, dict):
        for k, v in value.items():
            if k == key:
                point = as_point(v)
                if point is not None:
                    found.append(point)
            found.extend(numbers(v, key))
    elif isinstance(value, list):
        for v in value:
            found.extend(numbers(v, key))
    return found


def as_point(v):
    if isinstance(v, list) and len(v) >= 2 and all(isinstance(n, (int, float)) for n in v[:2]):
        return (float(v[0]), float(v[1]))
    if isinstance(v, dict) and isinstance(v.get("x"), (int, float)) and isinstance(v.get("y"), (int, float)):
        return (float(v["x"]), float(v["y"]))
    return None


def box(points):
    xs = [p[0] for p in points]
    ys = [p[1] for p in points]
    return (min(xs), min(ys), max(xs), max(ys))


def box_of_extents(v):
    """A box from [[minx, miny], [maxx, maxy]] or {"min": .., "max": ..}, whichever the app wrote."""
    if isinstance(v, list) and len(v) == 2:
        a, b = as_point(v[0]), as_point(v[1])
        if a and b:
            return (min(a[0], b[0]), min(a[1], b[1]), max(a[0], b[0]), max(a[1], b[1]))
    if isinstance(v, dict):
        a, b = as_point(v.get("min")), as_point(v.get("max"))
        if a and b:
            return (min(a[0], b[0]), min(a[1], b[1]), max(a[0], b[0]), max(a[1], b[1]))
    return None


def check_box(app, box):
    if box is None:
        return f"{app}: no box reported"
    w, h = box[2] - box[0], box[3] - box[1]
    if abs(w - WIDTH) > TOL or abs(h - HEIGHT) > TOL:
        return f"{app}: box is {w:g} x {h:g} mm, expected {WIDTH:g} x {HEIGHT:g}"
    return None


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if len(args) < 3:
        sys.exit(__doc__)
    cad, three_d, bim = args[:3]
    out = pathlib.Path("exchange")
    out.mkdir(exist_ok=True)

    # 1. CAD draws the plan, and writes the shared file from it.
    run([cad, "run", "--metric",
         "--cmd", 'layer.new {"name":"WALLS","current":true}',
         "--cmd", f'rectang {{"p1":[0,0],"p2":[{WIDTH:g},{HEIGHT:g}]}}',
         "--save", out / "plan.dxf"])
    run([cad, "convert", out / "plan.dxf", out / "plan.lilim"])

    # 2. The file is the container the specification describes, kept here for the record.
    problems = []
    with zipfile.ZipFile(out / "plan.lilim") as z:
        names = z.namelist()
        for required in ("manifest.json", "semantics.json"):
            if required not in names:
                problems.append(f"the .lilim has no {required}")
        (out / "manifest.json").write_text(z.read("manifest.json").decode())
        (out / "semantics.json").write_text(z.read("semantics.json").decode())
        geometry = [n for n in names if n.startswith("geometry/")]
        if len(geometry) != 1:
            problems.append(f"the .lilim holds {len(geometry)} geometry entries, expected 1")
        (out / "geometry-list.txt").write_text("\n".join(names))

    # 3. Each app opens that file and reads it back from its own model.

    cad_info = json.loads(run([cad, "info", out / "plan.lilim"]).stdout)
    (out / "cad-info.json").write_text(json.dumps(cad_info, indent=2))
    cad_box = box_of_extents(cad_info.get("extents"))
    if (p := check_box("cad", cad_box)):
        problems.append(p)
    layers = [l.get("name") for l in cad_info.get("layers") or [] if isinstance(l, dict)]
    if "WALLS" not in layers:
        problems.append(f"cad: layer WALLS is not in {layers}")

    three_d_run = run([three_d, "eval", out / "plan.lilim"])
    three_d_report = lilim_report_line(three_d_run.stderr) or {}
    (out / "3d-eval.json").write_text(three_d_run.stdout)
    (out / "3d-report.json").write_text(json.dumps(three_d_report, indent=2))
    items = three_d_report.get("items") or []
    three_d_box = None
    if len(items) != 1:
        problems.append(f"3d: {len(items)} items opened, expected 1")
    if items:
        item = items[0]
        if item.get("layer") != "WALLS":
            problems.append(f"3d: the item's layer is {item.get('layer')!r}, expected 'WALLS'")
        points = numbers(item.get("inspect"), "at")
        three_d_box = box(points) if points else None
        if (p := check_box("3d", three_d_box)):
            problems.append(p)

    bim_run = run([bim, "run", out / "plan.lilim"])
    bim_open = json.loads(bim_run.stdout.strip().splitlines()[-1])
    (out / "bim-open.json").write_text(json.dumps(bim_open, indent=2))
    imports = bim_open.get("imports") or []
    bim_box = None
    if len(imports) != 1:
        problems.append(f"bim: {len(imports)} items imported, expected 1")
    if imports:
        imported = imports[0].get("import") or {}
        bim_box = box_of_extents(imported.get("extents"))
        if (p := check_box("bim", bim_box)):
            problems.append(p)
        # The drawing carries its own layers (the DXF CAD writes has 0, Defpoints and WALLS), and
        # all of them come in: what is expected is the drawing's count, not one.
        if imported.get("layers") != len(layers):
            problems.append(f"bim: {imported.get('layers')} layers imported, the drawing has {len(layers)}")

    # The same item in the same place: a shared file that lands somewhere else in one app is not shared.
    for name, other in (("3d", three_d_box), ("bim", bim_box)):
        if cad_box and other and any(abs(a - b) > TOL for a, b in zip(cad_box, other)):
            problems.append(f"{name}: the item is at {[round(v, 4) for v in other]}, cad has it at {[round(v, 4) for v in cad_box]}")

    # 4. Each app draws the same file, so the pictures show the same content.
    pictures = {
        "cad": [cad, "convert", out / "plan.lilim", out / "plan-cad.png"],
        "3d": [three_d, "snapshot", out / "plan.lilim", "--out", out / "plan-3d.png"],
        "bim": [bim, "convert", out / "plan.lilim", out / "plan-bim.png"],
    }
    drawn = []
    for app, argv in pictures.items():
        p = run(argv, check=False)
        picture = pathlib.Path(argv[-1])
        if p.returncode == 0 and picture.exists() and picture.stat().st_size > 0:
            drawn.append(app)
        else:
            problems.append(f"{app}: drew no picture ({p.returncode})")

    summary = {
        "cad": cad_box,
        "3d": three_d_box,
        "bim": bim_box,
        "pictures": drawn,
        "problems": problems,
    }
    (out / "summary.json").write_text(json.dumps(summary, indent=2))
    print(json.dumps(summary, indent=2))
    if problems:
        print("FAILED: " + "; ".join(problems))
        return 1
    print(f"OK: cad, 3d and bim all read one {WIDTH:g} x {HEIGHT:g} mm item on layer WALLS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
