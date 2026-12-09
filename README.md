# lili-geom — النواة الهندسية المشتركة لعيلة Lili

> المستودع ده هو النواة الواحدة اللي تحت Lili CAD وLili3D وLili BIM وLili Building.
> أول ميلستون: مكعب B-rep، ناقص منه أسطوانة، يطلع mesh، ويتصدّر STEP، مع اختبارات.

## الخلاصة في دقيقة

- **الكود هنا مش مكتوب من الأول.** ده نواة Lili3D (`lili-3d/crates/{geom,kernel,step,smlib,profile}`) اتنقلت زي ما هي واتسمّت `lili-geom-*`. التفاصيل في [docs/inventory.md](docs/inventory.md).
- **المحرك: sketcore** — الـRust port بتاع NVIDIA SMLib، Apache-2.0، مربوط على revision ثابت. B-rep أصلي، وSTEP بيتصدّر من الـB-rep نفسه.
- **قرار المكتبة اتاخد بتشغيل فعلي**، مش بحث: truck وOCCT وcsgrs/manifold اتجرّبوا على صندوق 2GB / 1 CPU. النتيجة في [docs/decision.md](docs/decision.md)، وملخصها تحت.

## الميلستون الأول

| خطوة | اللي بيحصل | الاختبار |
|---|---|---|
| 1 | مكعب 100×100×100 كـB-rep (`box_solid`) | `cube_is_a_brep_solid` — 6 أوجه، `is_mesh() == false` |
| 2 | أسطوانة r=25 طولها 120 ماشية في نص المكعب، والطرح `boolean(Cut)` | `cut_face_count` — 6 أوجه + حيطة الفتحة |
| 3 | tessellate | `mesh_is_watertight` — كل ضلع مشترك في مثلثين بالظبط |
| 4 | تصدير STEP (Part 21 / AP203-AP242) | `step_export` — الملف فيه `ADVANCED_FACE` لكل وجه و`CYLINDRICAL_SURFACE` |
| 5 | الحجم نقص قد الأسطوانة | `volume_drops_by_the_cylinder` — خطأ أقل من 0.1% |

```sh
cargo test -p lili-geom --test milestone -- --nocapture
```

## النتيجة المتحققة (CI، run 48400862504)

`cargo test -p lili-geom --test milestone` — 5/5 نجحوا على `ubuntu-latest`:

```
running 5 tests
cube: faces=6 mesh=false
cut: faces=7
volume: before=1000000.000 after=803650.459 lost=196349.541 expected=196349.541
mesh: triangles=1760 edges=2640 not-shared-by-two=0
step: bytes=12370 ADVANCED_FACE=7 CYLINDRICAL_SURFACE=1
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.83s
```

اللي الأرقام دي بتقوله:
- المكعب B-rep حقيقي (6 أوجه، `is_mesh() == false`).
- بعد طرح الأسطوانة: 7 أوجه — 6 جدران مسطحة + حيطة أسطوانية واحدة.
- الحجم نقص 196,349.541 مم³، والمتوقع π×25²×100 = 196,349.541 بالظبط (SMLib بيكامل على السطوح الحقيقية، مش على المثلثات).
- الـmesh مقفول: 1,760 مثلث و2,640 ضلع، ومفيش ولا ضلع واحد مش مشترك في مثلثين.
- الـSTEP فيه 7 `ADVANCED_FACE` و1 `CYLINDRICAL_SURFACE` — كل وجه في الـB-rep اتكتب، وحيطة الفتحة معاها.

الـSTEP المصدَّر بيترفع كـartifact في كل تشغيل للـCI.

## القرار: نكمل على نواة العيلة، مش نبدأ مكتبة جديدة

الاختيار اتقاس بأربع معايير: هل بتبني وتشتغل على صندوق 2GB، هل B-rep حقيقي، هل بتصدّر STEP، والترخيص وحجم الاعتماديات.

| الخيار | بيبني هنا؟ | B-rep | STEP | الترخيص | الحكم |
|---|---|---|---|---|---|
| **sketcore / نواة lili-3d** | أيوه (بطيء: solidcore لوحده بياخد دقايق على نواة واحدة) | أيوه | أيوه، قراءة وكتابة | Apache-2.0 | **مختار** |
| truck 0.6/0.4/0.3/0.4 | أيوه، 70 ثانية | أيوه | **لأ**: نتيجة العمليات Boolean مش بتتكتب | Apache-2.0 (مش MIT) | مرفوض |
| opencascade / occt-sys | لأ: مفيش OCCT على الصندوق، ومفيش root، وبناء OCCT من المصدر على 1 CPU/2GB مش واقعي | أيوه | أيوه | LGPL-2.1 مع استثناء يسمح بمنتج مقفول | مستبعد تقنياً، مش قانونياً |
| csgrs / manifold | أيوه | لأ، mesh CSG | لأ | MIT / Apache-2.0 | مرفوض |

### الأدلة اللي اتشغلت فعلاً

**truck** (مشروع اختبار كامل: مكعب، أسطوانة، `and(a, !b)`، tessellate، `truck-stepio`):

```
cube faces = 6
cyl faces = 4
result faces = 8 shells = 1
triangles = 46370
volume = 803698.520 expected = 803650.459 err% = 0.0060
watertight = false bad_undirected = 86 dup_directed = 0
step bytes = 43787      ← وفي الملف: ADVANCED_FACE = 0، CYLINDRICAL_SURFACE = 0، CLOSED_SHELL = 1
```

يعني: truck بيعمل الـboolean وبيطلع شكل صح، بس (أ) الـmesh مش watertight (86 ضلع مش مشترك في اتنين)، و(ب) الـSTEP اللي طلع فاضي من الأوجه. ده متوقع من كلام `truck-stepio` نفسه في `lib.rs`: «Shapes created by set operations cannot be output yet».

**OCCT**: مفيش `libTK*` ولا `pkg-config` بيعرف occt/opencascade على الصندوق، و`sudo` ممنوع (`no new privileges`). فالتجربة اتوقفت عند «مش قابل للبناء هنا» مش عند «مش شغال».

**csgrs / manifold**: mesh CSG. الورقة بتقول الـB-rep هو الأصل والـmesh للعرض بس، فالاتنين مش بيحققوا الشرط.

### تعارض مفتوح محتاج قرار

ورقة البنية (`docs/family-architecture.md`) بتقول «المحرك OpenCascade، ونفس المحرك ده اللي FreeCAD مبني عليه». الكود الفعلي في `lili-3d` شغال على **sketcore (SMLib)**، ومفيش أي أثر لـOCCT في المستودعات التلاتة. القرار في المستودع ده مبني على اللي موجود وشغال. لو المطلوب فعلاً OCCT، ده قرار منفصل: يا الورقة تتحدّث، يا نعمل خطة هجرة — ومش هنخبي إن الاتنين مش نفس الحاجة.

## اللي اتنقل واللي فضل

- **اتنقل هنا:** `geom` → `lili-geom-core`، `kernel` → `lili-geom`، `step` → `lili-geom-step`، `smlib` → `lili-geom-smlib`، `profile` → `lili-geom-profile`.
- **فضل في lili-3d:** `mesh` (موديل الحواف/الأوجه بتاع SketchUp)، `sketch`، `skp`، `ifc`، وengine/doc/ui.
- **فضل في lili-cad:** `cadcraft-geom` (رياضيات الرسم 2D: NURBS، تقاطعات، tessellation للعرض) و`io` (DXF/DWG/SVG/PDF).
- **فضل في lili-bim:** موديل العناصر، تصدير IFC4، القطاعات والمخططات. Building بياخد الهندسة من هنا لما يحتاج مجسمات.
- **متحذفش حاجة من المستودعات التلاتة في الميلستون ده.** النقل copy-then-cutover: بعد ما `lili-geom` يبان شغال، `lili-3d` يتغيّر ياخده كـdependency وتتشال النسخة القديمة.

الجرد الكامل بالأرقام: [docs/inventory.md](docs/inventory.md).

## ملاحظة على البناء محلياً (صندوق 2GB)

بناء النواة على صندوق 2GB/1CPU بيفشل في `solidcore`: `rustc` بيوصل 1.77GB والـOOM killer بيقتله.
الأمر والخطأ كاملين في [docs/decision.md](docs/decision.md#فشل-البناء-محلياً-rustc-بيتقتل-بالـoom-موثّق-مش-مخبّي).
البناء الأخف اللي بيشتغل على الصندوق:

```sh
CARGO_BUILD_JOBS=1 cargo build -p lili-geom \
  --config 'profile.dev.debug=0' \
  --config 'profile.dev.package."*".debug=0' \
  --config 'profile.dev.package."*".opt-level=1'
```

## الاعتمادات والترخيص

MIT OR Apache-2.0 للكود المنقول من SketCraft ([LICENSE-MIT](LICENSE-MIT) و[LICENSE-APACHE](LICENSE-APACHE)). المحرك sketcore (port لـusd-brep v1.0.1) Apache-2.0. بيان المصدر والعلامات في [NOTICE](NOTICE)، والتفاصيل في [ATTRIBUTION.md](ATTRIBUTION.md).
