# MGNGRAM

Kurigram هي هي، إعادة كتابة من الصفر بلغة Rust، بكل مميزاتها.

الهدف تطابق حرفي مع Kurigram: نفس الـ Client، نفس الـ methods، نفس الـ types،
نفس الـ handlers والـ filters والـ enums، نفس الـ session والـ storage والـ parser،
ونفس سطح الـ raw TL، لكن Rust أصلي من أول سطر لآخر سطر. لا Python، ولا طبقة فوق
مكتبة جاهزة.

## الحالة

المرحلة 0 و1 و2 خلصوا: الريبو اتمسح وبدأ على نضافة، واتعمل حصر كامل للي هيتنقل،
ومولد كود TL بيطلع كل الـ types والـ functions بـ serialization ثنائية مختبرة
بـ 1665 اختبار، والتشفير والنقل والبروكسيات شغالين ومختبَرين. المكتبة لسه مش قابلة للاستخدام كعميل
Telegram؛ ده بيتبني مرحلة مرحلة حسب [docs/PLAN.md](docs/PLAN.md)، وكل بند
بيتعلم عليه في [docs/PARITY.md](docs/PARITY.md) بس لما يتنفذ ويتختبر فعلًا.

تدقيق Issues رقم 22 ل26 شغال على دفعات معلنة، ودفعة باقي رقم 26
بنود 11 و12 في PR رقم 44: `me_username` بيترجع بعد restart من كاش
peers ففلاتر `/cmd@BotUsername` تشتغل، و`ChannelForbidden` الـsupergroup
بيفضل supergroup في الفلاتر، وcursors الـdifference ما بترجعش لورا،
و`invoke` بيستنى FloodWait لحد `sleep_threshold` (الافتراضي 10 ثواني)
بحد 3 محاولات، و303 DC migrate أثناء connect بينقل الجلسة ويعيد
المحاولة مرة، وdisconnect وstop محميين من اتصال متزامن وconnect الجاري
بيتلغي بـstop. الاختبارات 1947. اللي لسه معلن: `linked_channel` محتاج
ChatFull من methods المرحلة 6، وقناة updates المحدودة في دفعة الجلسة.

## أرقام الهدف

من Kurigram upstream commit `778ab4d` (2026-12-10)، إصدار 2.2.28، TL layer 237:

| البند | العدد |
| --- | ---: |
| ملفات Python | 1157 |
| سطور Python | 142326 |
| methods عامة | 494 |
| type classes | 535 |
| handlers | 33 |
| filters | 77 |
| enums | 46 |
| TL constructors | 1787 |
| TL functions | 913 |

## البنية

- `crates/mgngram` — المكتبة نفسها: الـ Client والـ methods والـ types.
- `crates/mgngram-tl` — قراءة TL schema وتوليد الكود منها. الـ schema
  (layer 237) موجودة في `crates/mgngram-tl/schema/`.

## الترخيص

LGPL-3.0-or-later، زي Kurigram الأصلية، لأن الشغل ده ترجمة حرفية منها.
حقوق Kurigram وPyrogram محفوظة لأصحابها في [NOTICE](NOTICE).
