# جرد كود الهندسة في lili-cad وlili-3d وlili-bim

اتقاس بـ`find <crate> -name '*.rs' | xargs cat | wc -l` على HEAD يوم 9 ديسمبر 2026 (clone بـ`--depth 1`).

## lili-cad (LiliCad, منحدر من CadCraft)

| crate | LOC | شايل إيه من هندسة |
|---|---|---|
| `cadcraft-geom` | 7,673 | رياضيات الرسم 2D/3D للـdrafting: `vec`, `mat`, `curve`, `nurbs`, `spline`, `spline_fit`, `intersect`, `region`, `fillet`, `bounds`، وtessellation للعرض. زوايا radians من +X زي DXF. |
| `cadcraft-engine` | 176,451 | موديل المستند والأوامر (line، circle، dim، block، layer…) — هندسة 2D بس، مفيش solids. |
| `cadcraft-io` | 62,222 | DXF/DWG قراءة وكتابة، SVG/SVGZ، PDF. |
| `cadcraft-doc` | 19,214 | المستند: كيانات، جداول، xrefs، dynblocks. |
| `cadcraft-render` | 17,798 | الرسم على الشاشة. |
| `cadcraft-constraints` | 5,288 | قيود parametric 2D. |

مفيش B-rep، مفيش STEP، مفيش IGES (بحث في `crates/*/src` عن `brep|extrude|step|iges` مالقاش حاجة غير إشارات لـDXF solids).

## lili-3d (Lili3D، منحدر من SketCraft) — دي اللي شايلة النواة

| crate | LOC | شايل إيه |
|---|---|---|
| `sketcraft-kernel` | 70,420 | حد B-rep الكامل: `box_solid`, `cylinder`, `sphere`, `torus`, extrude/revolve/loft/sweep، booleans (`BoolOp::{Union,Cut,Intersect}`)، fillets/chamfers، shell/offset، tessellation (`tess/`: CDT بـspade، sag، seams)، measures، validity، STEP in/out، IGES، والترميز الأصلي للـB-rep (`SCBREP05`). |
| `sketcraft-geom` | 36,653 | بيانات الـB-rep (`brep/`: check، eval، form، geometry، pcurve، split)، NURBS وB-spline وT-spline، BVH، ومقاييس الـmesh. |
| `sketcraft-smlib` | 24,717 | الغلاف الآمن على sketcore (SMLib port): ops، sweeps، ssi، pcurves، measure، import/export. |
| `sketcraft-step` | 8,926 | STEP ISO 10303 من غير أي backend: Part 21، Part 42، topology، units، قراءة وكتابة. |
| `sketcraft-profile` | 705 | spans للبروفايلر. |
| `sketcraft-mesh` | 2,226 | موديل الحواف/الأوجه زي SketchUp (مش solids) — paradigm مش نواة. |
| `sketcraft-sketch` | 32,458 | الـsketcher (قيود 2D). |
| `sketcraft-ifc` | 893 | تصدير IFC2X3/IFC4 من meshes. |
| `sketcraft-skp` | 3,897 | قراءة SketchUp. |
| `sketcraft-engine` | 194,416 | الأوامر والتاريخ. |
| `sketcraft-doc` | 82,790 | المستند. |
| `sketcraft-ui-egui` | 357,460 | الواجهة. |

المحرك: `sketcore` = `github.com/tangency-labs/solidcore` (port لـNVIDIA SMLib، Apache-2.0)، rev مثبّت في `Cargo.toml`. ADR المحلي `crates/kernel/CLAUDE.md` بيقول: «The backend is sketcore, reached through `sketcraft-smlib`».

## lili-bim (LiliBIM، منحدر من BIMCraft)

| crate | LOC | شايل إيه |
|---|---|---|
| `bimcraft-core` | 278,316 | موديل المبنى والعناصر، الـcommands، المخططات SVG/PNG، القطاعات والواجهات، العرض 3D، الشيتات PDF، الجداول، وتصدير IFC4 (`src/ifc/`، حوالي 100 ملف). |
| `bimcraft-rvt` | 18,310 | قراءة Revit. |
| `bimcraft-dwg` | 722 | قراءة DWG. |

مفيش B-rep ولا اعتماد على أي kernel: الهندسة عند BIM عناصر + meshes + IFC4، وده اللي بيخلي Building/BIM محتاجين النواة المشتركة لما يبقى فيه مجسمات حقيقية.

## التكرار اللي لقيناه

1. **NURBS/B-spline:** موجود مرتين — `cadcraft-geom/{nurbs,spline,spline_fit}.rs` و`lili-geom-core/{bspline,spline_space,tspline,fill,network}`.
2. **Tessellation:** `cadcraft-geom` بيعمل tessellation 2D للعرض، والنواة عندها `tess/` كامل (CDT + Ruppert + seams).
3. **IFC:** تصدير من meshes في `sketcraft-ifc`، وتصدير من العناصر في `bimcraft-core/ifc`. الاتنين مش نفس الحاجة، بس فيه تداخل في كتابة الـSTEP/IFC.
4. **STEP:** موجود في lili-3d بس (قراءة وكتابة). مفيش تكرار.

## قرار النقل

- يرفع للنواة المشتركة: `geom`, `kernel`, `step`, `smlib`, `profile` → `lili-geom-*`. دي الطبقة اللي CAD و3D وBIM وBuilding كلهم محتاجينها.
- يفضل مكانه: `mesh` (paradigm خاص بـ3D)، `sketch`, `skp`, `ifc` (تصدير 3D)، وموديل العناصر في BIM.
- يتوحّد لاحقاً (مش في الميلستون ده): طبقة NURBS/curve بين `cadcraft-geom` و`lili-geom-core`، وتصدير IFC.
