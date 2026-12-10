# إيه اللي كل برنامج محتاجه من النواة

اتقرأ من كود المستودعات نفسها (HEAD 9 ديسمبر 2026)، مش من الورقة.

## lili-cad — LiliCad

**بيمثّل الهندسة إزاي:** رسم 2D بس. كيانات: خطوط، أقواس (بـbulge)، بيضاوي، splines/NURBS، regions، hatches، أبعاد وبلوكات. مفيش solids ومفيش 3D خالص (`F24` في docs/gaps.md: «No 3D: 3D views, orbit, solids, surfaces, meshes, sections, visual styles…»).

**مكتبته:** `cadcraft-geom` (7,673 سطر) للرياضيات، و`cadcraft-io` (62,222) لـDXF/DWG/SVG/PDF. مفيش أي kernel خارجي.

**الخطة عنده:** `M11 — 3D: UCS, orbit, visual styles, solids, surfaces, meshes, sections, rendering`، نسبة الإنجاز ≈2%، تقدير 300–450 وحدة. الـADR اللي بيشاور عليه (`plan/adr/0001`) **مش موجود في المستودع**.

| محتاج من النواة | موجود في lili-geom؟ |
|---|---|
| extrude/revolve من profile مقفول | أيوه: `extrude(&Plane, &[Region2], start, end)` و`revolve` |
| تحويل كيانات CAD (قوس، spline، bulge) لـ`Region2` | **ناقص** — مفيش محوّل من `cadcraft-geom` لـ`Loop2/Seg2` |
| boolean على الـprofiles قبل البثق | أيوه: `planar_regions_boolean` |
| booleans على solids | أيوه: `boolean(a,b,BoolOp)` |
| قطاعات (sections) | أيوه: `split_by_plane`, `half_space` |
| tessellation للعرض | أيوه: `Body::mesh(&MeshTolerance)` |
| خصائص كتلية (حجم/مساحة/مركز) | أيوه: `measure_mass` |
| تصدير STEP | أيوه: `step_export_bodies` |
| استيراد solids من DWG (ACIS) | **ناقص** — lili-cad بيحفظ ACIS كـraw ومش بيفسّره |

## lili-3d — Lili3D

**بيمثّل الهندسة إزاي:** B-rep حقيقي عبر `sketcraft-kernel` (اللي بقى `lili-geom`)، وفوقه موديل حواف/أوجه زي SketchUp (`crates/mesh`: vertex/edge/face، push/pull) للرسم الحر، والـtessellation للعرض بس.

**مكتبته:** sketcore (SMLib port) من خلال `sketcraft-smlib`، وSTEP بتاعه (`crates/step`).

| محتاج من النواة | موجود؟ |
|---|---|
| كل primitives والعمليات (extrude، revolve، loft، sweep، booleans، fillet، chamfer، shell) | أيوه — دي أصل النواة |
| push/pull من وجه في موديل الحواف | جزئياً: `convert_prismatic_mesh` بيحوّل mesh لـbody؛ مفيش جسر كامل من `crates/mesh` |
| STEP/IGES قراءة وكتابة | أيوه |
| tessellation فيها حدود وأوجه للعرض والاختيار | أيوه (`Mesh` فيه `edges`, `tri_face`, `seams`) |
| ألوان لكل وجه | أيوه (`with_color`, `FacePaint`) |
| تصدير IFC | في `crates/ifc` (893 سطر، mesh→IFC) — **لسه مش في lili-geom** |

## lili-bim — LiliBIM

**بيمثّل الهندسة إزاي:** موديل عناصر (حوائط، بلاطات، أسقف، فتحات، عائلات parametric زي Revit) + هندسة مخطط 2D خاصة (`geom.rs`: `P2`, 909 سطر) + **CSG خاص بيه على المثلثات** (`csg.rs`: BSP زي csg.js، 390 سطر، سقف 20,000 مثلث) لقطع الفتحات + تصدير IFC4 بيكتب swept solids وclosed shells بنفسه (`ifc.rs`, 4,500 سطر).

**مكتبته:** مفيش kernel. `tiny-skia` للرسم، `krilla` للـPDF، ومفيش truck/OCCT/sketcore.

| محتاج من النواة | موجود؟ |
|---|---|
| solid دقيق لكل عنصر (حيطة بسماكاتها وفتحاتها) بدل BSP على مثلثات | أيوه كأدوات (`extrude`, `boolean`) — **ناقص باني العنصر نفسه** |
| قطع الفتحات والشوافت | أيوه `boolean(Cut)` |
| خصائص كتلية للجداول والحصر | أيوه `measure_mass` |
| قطاعات وواجهات | أيوه `split_by_plane` |
| tessellation للعرض 3D | أيوه، بس **مش على خيط واحد ومش من غير إعادة استخدام**: 9.3M مثلث = 3.7 لـ7.4 دقيقة و381 MB على خيط واحد (مقاس في `bim_scale`، والجواب كامل في `capabilities.md`) |
| تصدير IFC من solids (IfcAdvancedBrep) | **ناقص** — lili-geom مفيهوش IFC |
| استيراد IFC | **ناقص** |

## lilibuilding — Lili Building

**بيمثّل الهندسة إزاي:** TypeScript + Tauri. الموديل إنشائي مش مجسمات: nodes، frames، plates/slabs، loads. التحليل على محرك Stabileo (`dedaliano-engine`, AGPL-3.0، WASM).

| محتاج من النواة | موجود؟ |
|---|---|
| خصائص مقاطع وكتل للأحمال | جزئياً (`measure_mass`) |
| هندسة البلاطات/الجدران للتحليل (شبكة عناصر) | **ناقص** — مفيش meshing للتحليل في النواة |
| قراءة العناصر من موديل BIM | مش شغل النواة — عقد بين التطبيقين |

## الخلاصة: الفجوات الحقيقية

1. **جسر 2D CAD ← النواة** (تحويل كيانات CAD لـ`Region2`): أول حاجة Lili CAD هيحتاجها لما يبدأ M11.
2. **باني العناصر لـBIM** (حيطة + سماكة + فتحات + وصلات mitred → solid): ده اللي بيخلي BIM يستغنى عن BSP الـ20 ألف مثلث.
   **اتعمل النص الأول:** `wall(centreline, thickness, height, openings)` في `wall.rs`، مقاس في الـCI (خطوة "Walls as solids"):
   حيطة مستقيمة 3000×200×3000 = 1,800,000,000.0000 مم³ بخطأ 0 و6 أوجه؛ حيطة L بدراعين 3000 = 3,600,000,000.0000
   بخطأ 1.32e-16 و8 أوجه؛ نفس الحيطة بفتحة 1000×1200 = 3,360,000,000.0000 بخطأ 1.42e-16 و12 وجه.
   **اللي لسه:** حيطتين بيتقابلوا عند نفس الزاوية لازم يتشاركوا الـmitre (دلوقتي كل واحدة بتحسب بتاعها فيتداخلوا)،
   البلاطة/السقف، والفتحة بحلق مايل بدل المستقيم.
3. **IFC من النواة** (تصدير من solids، واستيراد): موجود متفرق في `sketcraft-ifc` (mesh) و`bimcraft-core/ifc` (عناصر)، ومش في النواة.
4. **الأداء على مقياس مبنى**: عمليات الـkernel لكل عنصر غالية؛ محتاجة كاش على مستوى العنصر/العائلة.
5. **تكرار 2D/NURBS**: `cadcraft-geom` و`lili-geom-core` فيهم الاتنين NURBS وtessellation — لازم يتوحدوا.
