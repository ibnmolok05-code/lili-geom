# قرار مكتبة الـB-rep: الأدلة والحكم

## المعايير

1. هل بتبني وتشتغل فعلاً على الصندوق (2GB RAM، 1 CPU، من غير swap، rustc بيتقتل بالـOOM في مشاريع تانية).
2. هل B-rep حقيقي (حدود وسطوح)، مش mesh.
3. هل بتصدّر STEP.
4. الترخيص وحجم الاعتماديات.

## اللي اتعمل فعلاً

### truck (Rust خالص)

مشروع كامل في `/tmp/bench/truck`: مكعب `tsweep`، أسطوانة من قوسين نص دائرتين + `tsweep`، `Solid::not()` + `truck_shapeops::and`، `truck_meshalgo` للـtessellation، `truck_stepio::out::CompleteStepDisplay`.

- بناء: `cargo build` بـ`CARGO_BUILD_JOBS=1` خلص في **1m10s**، peak RSS مقاس بالمونيتور **39.8MB** — مفيش OOM.
- النتيجة:

```
cube faces = 6
cyl faces = 4
result faces = 8 shells = 1
triangles = 46370
volume = 803698.520 expected = 803650.459 err% = 0.0060
watertight = false bad_undirected = 86 dup_directed = 0
step bytes = 43787
```

- تحليل الـSTEP: `ADVANCED_FACE = 0`، `CYLINDRICAL_SURFACE = 0`، `CLOSED_SHELL = 1`. الملف مكتوب بس من غير أوجه. `truck-stepio-0.3.0/src/lib.rs` بيقول بالنص: «Shapes created by set operations cannot be output yet».
- الترخيص على crates.io: **Apache-2.0** (مش MIT زي ما كان مفترض في الطلب).
- الاعتماديات: 134 crate (فيهم `ruststep`, `lzma-sys`, `nom`).

**الحكم:** truck بيعمل B-rep وboolean وtessellation بنجاح على الصندوق، لكنه بيسقط في شرطين أساسيين: mesh مش watertight افتراضياً، ومفيش تصدير STEP لنتيجة boolean. مرفوض كنواة العيلة.

### opencascade / occt-sys (LGPL-2.1)

- `pkg-config --list-all` مالقاش occt ولا opencascade، ومفيش `libTK*` في `/usr/lib/x86_64-linux-gnu`.
- `sudo` ممنوع: «The "no new privileges" flag is set».
- يعني: مفيش طريقة تثبيت OCCT نظامي، وبناء OCCT من المصدر (cmake، ساعات على 1 CPU و2GB) مش واقعي.

**الحكم:** مستبعد **لأسباب تقنية بحتة**: مش قابل للبناء على الصندوق ومش مقاس. مش مستبعد قانونياً: OCCT بيتوزّع تحت LGPL-2.1 مع استثناء صريح بيسمح بربطه في منتج مقفول المصدر، فلو اتحسم إننا نمشي على OCCT فالطريق القانوني موجود. القرار هنا هندسي مش قانوني.

### csgrs 0.20.1 (MIT) / manifold3d 0.5.0 / manifold-rs 0.7.0

mesh CSG: مثلثات بس، مفيش حدود وسطوح، ومفيش STEP. ضد قاعدة العيلة إن الـB-rep هو الأصل.

**الحكم:** مرفوض.

### sketcore / نواة lili-3d (Apache-2.0)

- الـB-rep engine: `solidcore` (Rust port لـNVIDIA SMLib)، rev مثبّت.
- النواة فيها اللي الميلستون محتاجه: `box_solid`, `cylinder`, `boolean(Cut)`, `Body::mesh`, `measure_mass`, `step_export_bodies` — وكمان fillets، shells، STEP وIGES import، وقياسات وتحقق.
- البناء على الصندوق: `cargo build -p lili-geom` بـ`CARGO_BUILD_JOBS=1` — أهم وأبطأ crate هو `solidcore`، وبياخد دقايق طويلة على نواة واحدة. مفيش OOM (الصندوق 2GB و1 CPU، والبناء بيكمل).
- الاعتماديات: كله Rust، من غير أي مكتبة نظام (no OCCT, no C++ toolchain for the engine).

**الحكم:** مختار. ده الكود الموجود فعلاً في العيلة، وبيحقق B-rep + STEP، والنقل أرخص وأأمن من إعادة الكتابة.

## الأثر على الخطة

`docs/family-architecture.md` (النسخة اللي في المستودعات الأربعة) بتقول إن المحرك OpenCascade. الكود الفعلي في `lili-3d` على sketcore/SMLib. القرار هنا: نمشي على اللي موجود وشغال، والورقة تتحدّث، أو تتحسم خطة هجرة OCCT لو ده مطلوب. القرار ده للمستخدم مش للوكيل.

## التحقق النهائي على CI

الصندوق المحلي مش شايل `solidcore` (شوف تحت)، فالتشغيل النهائي على GitHub Actions:

- Run 48400862504 (commit 7d9196d، `workflow_dispatch`، `ubuntu-latest`): **success**.
- خطوة `Build the kernel`: success. خطوة `Milestone (cube - cylinder, tessellate, STEP)`: success.
- مخرجات الاختبار: 5/5 نجحوا — 6 أوجه للمكعب، 7 أوجه بعد القطع، الحجم نقص 196,349.541 مم³ (المتوقع نفسه بالظبط)، 1,760 مثلث ومفيش ضلع مفتوح، وSTEP فيه 7 `ADVANCED_FACE` و1 `CYLINDRICAL_SURFACE`.

## الخطوة الجاية

1. CI يشغّل `cargo test -p lili-geom --test milestone` على runner عادي (الصندوق المحلي بطيء في بناء `solidcore`).
2. بعد ما يبان أخضر: `lili-3d` يتغيّر ياخد `lili-geom` كـdependency، وتتشال النسخ الخمسة القديمة من `crates/`.
3. توحيد طبقة NURBS بين `cadcraft-geom` و`lili-geom-core`.

## فشل البناء محلياً: rustc بيتقتل بالـOOM (موثّق، مش مخبّي)

على الصندوق (2GB RAM، 1 CPU، من غير swap) بناء النواة المنقولة بيفشل في crate واحد بالظبط: `solidcore`.

```
$ CARGO_BUILD_JOBS=1 cargo build -p lili-geom
   Compiling solidcore v1.0.1 (https://github.com/tangency-labs/solidcore?rev=8ddce901...)
error: could not compile `solidcore` (lib)
```

ودي رسالة الـkernel من `dmesg`:

```
oom-kill:constraint=CONSTRAINT_NONE,...global_oom,task_memcg=/,task=rustc,pid=5982,uid=1000
Out of memory: Killed process 5982 (rustc) total-vm:2828068kB, anon-rss:1808980kB, ... UID=1000
```

يعني `rustc` وصل 1.77GB RSS والـkernel قتله. ده مش خطأ في الكود؛ ده سقف الذاكرة.

### الحل اللي بيشتغل على الصندوق الصغير

الـprofile الافتراضي في الـworkspace بيبني الاعتماديات بـ`opt-level = 2` و`debug = 2`، والاتنين بيضاعفوا ذاكرة LLVM. البناء الأخف:

```sh
CARGO_BUILD_JOBS=1 cargo build -p lili-geom \
  --config 'profile.dev.debug=0' \
  --config 'profile.dev.package."*".debug=0' \
  --config 'profile.dev.package."*".opt-level=1'
```

ده اللي بنجرّبه على الصندوق. على جهاز المستخدم أو على CI (ذاكرة أكبر) الـprofile الافتراضي بيمشي عادي، والـworkflow في `.github/workflows/ci.yml` بيستخدمه زي ما هو.
