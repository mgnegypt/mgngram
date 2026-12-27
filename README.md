# MGNGRAM

Kurigram هي هي، إعادة كتابة من الصفر بلغة Rust، بكل مميزاتها.

الهدف تطابق حرفي مع Kurigram: نفس الـ Client، نفس الـ methods، نفس الـ types،
نفس الـ handlers والـ filters والـ enums، نفس الـ session والـ storage والـ parser،
ونفس سطح الـ raw TL، لكن Rust أصلي من أول سطر لآخر سطر. لا Python، ولا طبقة فوق
مكتبة جاهزة.

## الحالة

المراحل 0 ل4 خلصت واتدمجت على `main`: حصر كامل للي هيتنقل، ومولد كود TL
بيطلع كل الـ types والـ functions بـ serialization ثنائية مختبرة، والتشفير
والنقل والبروكسيات، والجلسة والمصادقة، وتخزين الجلسة والـupdates
والـdispatcher والـhandlers والـfilters، وربط العميل والـcatch-up وإعادة
الاتصال. الإثبات الحي تم ببوت الاختبار: get_me ورسالة ورد واستدراك رسالة
اتبعتت أثناء الإيقاف من غير إعادة تسليم اللي قبلها.

المرحلة 5 شغالة: الـenums وأخطاء RPC والـparser وfile_id ودفعات types
من 1 ل6 اتدمجت، وStory في PR رقم 28 اتدمج بعد نهاية التدقيق، ودفعة 9 أنواع auth/session في PR رقم 49، ودفعة 8 Widget وFormattedText
وMessageContent بشكل Kurigram مربوطين في Message في PR رقم 48. دفعات التدقيق كلها اتدمجت لحد
PR رقم 45 (قناة updates محدودة بحد ذاكرة معلن 1024 جسم وتقدم ردود
مستقل عن استهلاك التحديثات)، والـIssues الخمسة 22 ل26 اتقفلت
بملخص مكتوب لكل واحدة بعد التحقق بندًا بندًا.

دفعة باقي رقم 26 بنود 11 و12 في PR رقم 44 (اتدمجت):
`me_username` بيترجع بعد restart من كاش peers ففلاتر
`/cmd@BotUsername` تشتغل، و`ChannelForbidden` الـsupergroup بيفضل
supergroup في الفلاتر، وcursors الـdifference ما بترجعش لورا،
و`invoke` بيستنى FloodWait لحد `sleep_threshold` (الافتراضي 10
ثواني) بحد 3 محاولات، و303 DC migrate أثناء connect بينقل الجلسة
ويعيد المحاولة مرة، وdisconnect وstop محميين من اتصال متزامن
وconnect الجاري بيتلغي بـstop. 
اللي لسه معلن لمرحلة 6: `linked_channel` محتاج ChatFull من methods
المرحلة 6، وDC migration الكاملة مع طبقة methods.

عند `main` رقم `560dde1` بعد دمج PR رقم 52
(دفعة types رقم 12: BotCommand وBotCommandScope وMenuButton
وCallbackQuery) وPR رقم 53 (دفعة types رقم 13: أنواع
InputPrivacyRule) وPR رقم 51 (كشف `subscription_period` على
Invoice) وPR رقم 50 (دفعة types رقم 11: أنواع payments
وStars)، ودفعة types رقم 14 (أنواع InputCredentials
وInputInvoice وInputInvoiceMessageContent) اتدمجت في PR رقم 54،
ودفعة types رقم 15 (أنواع InputChatPhoto وInputChecklist
وInputMessageContent وInputPhoneContact) اتدمجت في PR رقم 55،
ودفعة types رقم 10 (أنواع chats/members: ChatMember
وChatMemberUpdated وChatInviteLink وChatJoinRequest
وChatJoiner وChatAdminWithInviteLinks وFailedToAddMember
وعائلة ChatJoinResult) اتدمجت في PR رقم 56، ودفعة types
رقم 17 (أنواع stories/media) اتدمجت في PR رقم 58، ودفعة
types رقم 18 (عائلة InlineQuery) اتدمجت في PR رقم 59، ودفعة
types رقم 19 (عائلة InputRichBlock) اتدمجت في PR رقم 60، ودفعة
types رقم 16 (عائلة InputMedia) اتدمجت في PR رقم 57 عند
`main` رقم `1545102`، ودفعة types رقم 20 (عائلة stickers/gifts:
StickerSet وInputSticker وعائلة Gift والمزادات وإعادة البيع
والترقية وأكواد الهدايا) اتدمجت في PR رقم 61 عند
`main` رقم `bc60bdb`، ودفعة types رقم 21 (عائلة
business/account: أنواع Business وBirthday وBotVerification
وGlobalPrivacySettings وPrivacyRule وUserRating وعائلة
EmojiType وChatSettings، ستة عشر بندًا) اتدمجت في PR رقم 63
عند `main` رقم `9115c0b`، ودفعة types رقم 23 (عائلة
forum/topic: ForumTopic وDirectMessagesTopic وأنواع رسائل
الخدمة الستة للمواضيع، ثمانية بنود) مفتوحة للمراجعة
وموافقة الدمج، و**2078 اختبار** على فرعها. المكتبة لسه مش
كاملة كبديل Kurigram: باقي الـtypes والـmethods والميديا والمكالمات
بيتبنوا مرحلة مرحلة حسب [docs/PLAN.md](docs/PLAN.md)، وكل بند بيتعلم
عليه في [docs/PARITY.md](docs/PARITY.md) بس لما يتنفذ ويتختبر فعلًا.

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
