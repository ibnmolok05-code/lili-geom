# قدرات النواة والفجوة — جرد صريح

اقرأ الجدولين دول قبل أي وعد لبرنامج. الفرق اللي بيهم مش "فيه كود ولا لأ" — النواة فيها كود
كتير. الفرق اللي بيهم هو **إيه اللي مثبت بتشغيل في الـCI بتاع الريبو ده** وإيه اللي موجود بس
عمره ما اتشغّل هنا.

الوضع الحالي للتحقق: الـCI بيشغّل **8** من **9** ملفات اختبار متكاملة (الخمسة اللي كانت نايمة
اشتغلوا في run 48425491015)، و**7** اختبار من **827** اختبار جوه الـlib (الفلتر `cad2d::` بس).
يعني الـ820 الباقيين بيترجموا وما بيتشغلوش.

## الاختبارات اللي كانت نايمة — نتائجها الحقيقية (run 48425491015، commit d30f72c)

| الملف | النتيجة | الوقت | ملاحظة |
|---|---|---|---|
| `chamfer_curved_holder` | **3/3 نجحوا** | 34.96s | بقى بوابة في الـCI |
| `hidden_lines` | **3/3 نجحوا** | 1.06s | بقى بوابة في الـCI |
| `revolve_on_axis` | **2/2 نجحوا** | 31.64s | بقى بوابة في الـCI |
| `shell_barrel` | **2/2 نجحوا** | 18.03s | بقى بوابة في الـCI |
| `boolean_props` | **13 نجحوا، 2 فشلوا، 1 متجاهل** | 135.69s | بيشتغل وبيتسجل، مش بوابة لحد ما العيبين يتصلحوا |

يعني 10 اختبارات زيادة بقت بتحمي النواة في كل تشغيل، و16 اختبار مقاسين في واحد مش بوابة.

### العيبان اللي `boolean_props` لقاهم (مش عيب في الاختبار)

1. **`edge_only_box_join_is_refused_in_both_orders`**: صندوقين بيتلامسوا في حرف بس. المفروض النواة
   ترفض الوصلة دي لأنها non-manifold. فعليًا: ترتيب واحد بيرفض، والترتيب التاني بيرجع جسم بحجم
   **1,062.5** بدل ما يرفض. الرسالة: `an edge-only join is non-manifold: 1062.5`.
2. **`translation_invariant`**: ضم كرة (مركز 0,0,5، نصف قطر 2.5) مع صندوق 5×5×5، بعد ما الاتنين
   بيتنقلوا **100,000 مم**، بيرجع خطأ من فحص SMLib نفسه:
   `SMLib's check refuses the result (the first operand already fails it): SmBSplineSurface::Test #5
   Bad NonMonotonic CPts ... [owner SmSphere]`. يعني سطح الكرة عند إحداثيات 1e5 بيتفسد في المحرّك،
   مش في الكود بتاعنا. الإصلاح الواقعي: بوولين في إطار محلي قريب من الصفر ثم رجوع (تفكير، مش منفّذ).

الاثنين متسجلين هنا بأرقامهم، و`boolean_props` شغال في الـCI بـ`continue-on-error` لحد ما يتصلحوا —
مش متجاهلين.

## 1) اللي النواة بتعمله دلوقتي

| العملية | مثبتة في الـCI بـ | القيود المعروفة |
|---|---|---|
| boolean (قطع/ضم/تقاطع) | `milestone::cut_*` + `boolean_robustness` (9 حالات: ثقبين، ثقب على حرف، قطع مسطح، قطع مش لامس، أداة منحنية، ترتيب العمليات) | المحاور متحاذية أو متوازية بس؛ مفيش حالة تماس؛ القياس على الحجم الكلي (مش على الشكل) |
| extrude | `milestone` + `profile_bridge::a_rectangle_extruded` (150,000 مم³، خطأ 0) | مقطع واحد مستوٍ لكل جسم؛ مفيش سحب على مسار (ده `sweep`، مش في الـCI) |
| revolve | `profile_bridge::a_rectangle_revolved_into_a_ring` (28,274.3339، 2.1e-11) و`a_half_disc_revolved_into_a_sphere` (33,510.3216، 1.5e-11) | المقطع لازم يبقى على ناحية واحدة من المحور؛ الحافة على المحور مسموحة |
| الجسر 2D→Region2 | `cad2d::tests` 7/7 (رفض المفتوح/المسطح/المتقاطع/اللي جوّه ثقب، وقلب الاتجاه، والجزيرة) | الحلقات الملامسة بتتعامل كجوّا؛ التحويل من `cadcraft-geom` بره الريبو |
| المنحنيات في المقاطع | `profile_bridge::an_ellipse_extruded` (75,398.2237، 3.3e-12) و`a_circle_drawn_as_four_cubics_extruded` (1.6e-12 مقابل مساحة الحلقة) | الخط والقوس والـconic والبيزييه لحد درجة 9؛ مفيش NURBS مباشرة |
| tessellate + watertight | كل الاختبارات بتفحص `open_edges=0` (أمثلة: 124 / 562 / 2,144 مثلث) | دقة الـmesh بمعاملين (`chord`, `angle`) ومفيش مقياس انحراف معلن لكل حالة |
| قياس الحجم/الكتلة | `measure_mass` في كل اختبار (أخطاء 1e-12…1e-10) | الحجم الكلي؛ مفيش عزم قصور مُقاس في أي اختبار هنا |
| STEP export | `milestone` (12,370 بايت، 7 `ADVANCED_FACE`)، `boolean_robustness` (15,874 بايت، 8/2)، `profile_bridge` (13,237 بايت، 7/1) | AP203/214-ish أساسي؛ مفيش ألوان/طبقات/تجميعات مُختبرة |
| STEP import | — (كود + 17 ملف مرجعي في `tests/step-conformance`، اختباراته في الـlib ومش في الـCI) | عمره ما اتشغّل في الـCI هنا |
| بدائيات: مكعب، أسطوانة، كرة، torus | `milestone`, `boolean_robustness`, `ssi_investigation` | — |
| IGES import/export | — (2,416 سطر في `iges_in.rs` + `iges_out.rs`) | مش في الـCI |
| fillet / chamfer (ثابت، متغير، g2، chord، setback، زوايا) | — (~4,000 سطر: `blend.rs` 1,678، `blend_corner.rs` 619، `blend_variable.rs` 883، `blend_smlib.rs` 811) | مش في الـCI |
| loft (مناطق، rails، sheet، blend) | — (`loft_blend.rs` 554، `loft_rails.rs` 417) | مش في الـCI |
| sweep (مسار، rails، sheet، helix) | — (`sweep_path.rs` 678) | مش في الـCI |
| shell | — (`polyhedron.rs` 237، `shell_groups.rs` 110) + `tests/shell_barrel.rs` | مش في الـCI |
| offset (سطح، أوجه) | — (`offset.rs` 145، `offset_backend.rs` 293، `surface_offset.rs`) | مش في الـCI |
| draft / زوايا الصب | — (`draft_corners.rs` 228) | مش في الـCI |
| sew / unstitch / repair / delete faces / split / trim | — (`sew.rs` 2,017، `repair.rs`، `splitface.rs` 904) | مش في الـCI |
| hidden lines (خطوط مخفية) | — `tests/hidden_lines.rs` موجود | مش في الـCI |
| fair (NURBS/B-spline) / match surface / fill-patch | — (`fair.rs` 1,608، `fill.rs` 1,635، `matchsurf.rs`) | مش في الـCI |
| history / provenance (من فين الوش جه) | — (`history.rs`, `provenance.rs`) | مش في الـCI |
| property tests على الـboolean | — `tests/boolean_props.rs` (proptest) | مش في الـCI |

## 2) الفجوة

الحجم مكتوب بعدد المفاهيم اللي محتاجة كتابة أو عدد الملفات، مش بكلام.

| القدرة | حالتها | الحجم | الدليل |
|---|---|---|---|
| **التحقق نفسه**: تشغيل الـ820 اختبار lib و5 ملفات اختبار متكاملة | **ناقصة في الـCI** | **صغير** | ملف الـworkflow واحد + خطوة؛ الملفات المرجعية ناقصة اتنقلت خلاص (18 ملف) |
| تحويل `cadcraft-geom` → `Curve2` | ناقص هنا (بره الريبو بقرار) | صغير | ملف واحد + 5 كيانات (خط، قوس، دايرة، قطع ناقص، polyline) + spline |
| NURBS/splines كمقطع | مؤجل | متوسط | 3 مفاهيم: إدخال عُقد، تقريب الأوزان، سقف انحراف + اختبار انحراف بالعيّنات |
| boolean بين سطحين منحنيين **مايلين** | غير مقاس | صغير (للقياس) | حالة واحدة في `ssi_investigation` |
| حلقات ملامسة للحد الخارجي في نقطة | ناقص | صغير | حالة واحدة في `cad2d` |
| IFC import/export (solids) | ناقص تماماً | كبير | مسار جديد كامل؛ lili-bim عنده `ifc.rs` ~4,500 سطر بيكتب swept solids، والـIfcAdvancedBrep محتاج باني جديد |
| استيراد DWG/ACIS | ناقص | كبير | lili-cad بيحفظ ACIS كـraw ومش بيفسّره |
| meshing للتحليل الإنشائي | ناقص | كبير | lilibuilding عنده `dedaliano-engine` (WASM) — النواة مفيهاش meshing تحليلي |
| تجميعات وقيود (assemblies/constraints) | بره النواة | كبير | ملك lili-cad (`constraints` crate) |
| رسم 2D من موديل 3D (views + أبعاد) | جزئي | متوسط | `hidden_lines` موجود، مفيش إسقاط أوتوماتيك لورق رسم |
| sheet metal (فرد وحساب) | ناقص | كبير | — |
| صفات/BOM على الـSTEP | جزئي | صغير | `step_export_products` موجود، مش مختبر |
| fillet بين أوجه متعددة معقدة / shell / draft | **موجودة في الكود، مش مثبتة هنا** | صغير (للتحقق) | نقل ~10 اختبارات lib لخطوة CI |

## الخلاصة بجملة واحدة

أكبر فجوة عندنا مش كود ناقص، هي **إثبات ناقص**: النواة فيها fillet وchamfer وloft وsweep وshell
وoffset وdraft وSTEP import، والـCI بيشغّل 7 اختبارات من 827. أرخص وأعلى قيمة حاجة نعملها هي
تشغيل الباقي، مش كتابة عمليات جديدة.
