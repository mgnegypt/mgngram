# المساهمة في MGNGRAM

أهلًا بيك. MGNGRAM مكتبة عربية أولًا فوق Kurigram، والتوزيع من
GitHub فقط.

## قبل ما تبدأ

- شغّل `mgngram doctor` و`mgngram check` واتأكد إن Kurigram
  المثبتة هي الإصدار المثبّت في `docs/UPSTREAM.md`.
- أي دالة جديدة بتعتمد على Kurigram لازم تتسجل في
  `src/mgngram/surface.py` عشان فحص التوافق يغطيها.
- لو Kurigram شالت أو غيّرت دالة، الحل helper توافق في
  `compat.py` مع اختبار، مش تعديل صامت في الكود المستهلك.

## التطوير

```bash
git clone https://github.com/mgnegypt/mgngram.git
cd mgngram
python -m venv .venv
.venv/bin/pip install ".[media]" "ruff>=0.8"
.venv/bin/python -m unittest discover -s tests
.venv/bin/ruff check src tests examples
```

- كل ميزة معاها اختبارات من غير شبكة (fake clients).
- النصوص اللي بيشوفها المستخدم عربي بسيط أولًا، والإنجليزي في
  كتالوج الترجمة.
- مفيش emoji في الكود أو التوثيق أو رسائل الكوميت.
- رسائل الكوميت بصيغة Conventional Commits.

## الترخيص

المساهمات بتتقبل تحت نفس ترخيص المشروع: LGPL-3.0-or-later.
