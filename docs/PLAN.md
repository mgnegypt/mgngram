# خطة إعادة كتابة Kurigram بلغة Rust

المرجع هو Kurigram upstream HEAD، وكل مرحلة بتتقاس على الكود الأصلي نفسه،
مش على الذاكرة. قائمة البنود الكاملة في [PARITY.md](PARITY.md)، والبند ما
بيتعلمش عليه غير لما يتنفذ ويتختبر.

## الحالة الحالية (2026-12-26)

- `main` عند `560dde1` بعد دمج PR رقم 52 (دفعة types رقم 12:
  BotCommand وBotCommandScope بسبع subclasses وMenuButton بثلاث
  subclasses وCallbackQuery بـ`CallbackData::Text/Bytes`) وPR رقم
  53 (دفعة types رقم 13: أنواع InputPrivacyRule الثلاثة عشر) وPR
  رقم 51 (كشف `subscription_period` على Invoice) وPR رقم 50
  (دفعة types رقم 11: أنواع payments وStars الأربعة عشر مع توسيع
  Invoice بحقول Kurigram الكاملة)، ودفعة types رقم 14 (أنواع
  InputCredentials وInputInvoice وInputInvoiceMessageContent
  التسعة) اتدمجت في PR رقم 54، ودفعة types رقم 15 (أنواع
  InputChatPhoto وInputChecklist وInputMessageContent
  وInputPhoneContact الاثنا عشر) اتدمجت في PR رقم 55، ودفعة
  types رقم 10 (أنواع chats/members: ChatMember
  وChatMemberUpdated وChatInviteLink وChatJoinRequest
  وChatJoiner وChatAdminWithInviteLinks وFailedToAddMember
  وعائلة ChatJoinResult) اتدمجت في PR رقم 56، ودفعة types
  رقم 17 (أنواع stories/media: AreaPosition وMediaArea
  وLivePhoto وStoryView وStoriesStealthMode وAnimatedChatPhoto
  وChatPhotoSticker وإكمال ChatPhoto) اتدمجت في PR رقم 58،
  ودفعة types رقم 18 (عائلة InlineQuery) اتدمجت في PR رقم 59،
  ودفعة types رقم 19 (عائلة InputRichBlock) اتدمجت في PR رقم 60،
  ودفعة types رقم 16 (عائلة InputMedia الاثنا عشر) اتدمجت في
  PR رقم 57 عند `main` رقم `1545102`، ودفعة types رقم 20
  (عائلة stickers/gifts: StickerSet وInputSticker وعائلة Gift
  والمزادات وإعادة البيع والترقية وأكواد الهدايا) اتدمجت في PR رقم 61 عند
  `main` رقم `bc60bdb`، ودفعة types رقم 21 (عائلة
  business/account: أنواع Business السبعة وBirthday
  وBotVerification وGlobalPrivacySettings وPrivacyRule
  وUserRating وعائلة EmojiType الثلاثة وChatSettings،
  ستة عشر بندًا) اتدمجت في PR رقم 63 عند `main` رقم
  `9115c0b`، ودفعة types رقم 23 (عائلة forum/topic:
  ForumTopic وDirectMessagesTopic وأنواع رسائل الخدمة الستة
  للمواضيع، ثمانية بنود) مفتوحة للمراجعة وموافقة الدمج.
  **2078 اختبار**
  (423 في mgngram و1652 في mgngram-tl و3 wire) على فرع دفعة 23.
  bound methods وحقل matches معلنة لدفعات لاحقة، ورفع ميديا
  InputRichBlock الخارجية والمحلية شغل عميل لمرحلة methods،
  وحقول RichText وRichBlockCaption وRichBlockTableCell
  وRichMessageButton شايلة raw TL صريح لحد دفعاتها.
- المراحل 0 و1 و2 و3 و4 خلصت واتدمجت، بما فيها ربط العميل
  والـcatch-up وإعادة الاتصال وإبطال كاش الرتب. الإثبات الحي تم
  ببوت الاختبار: get_me على DC4، ورسالة ورد، وبعد الإيقاف
  recover_gaps سلّم الرسالة التانية من غير إعادة تسليم الأولى.
- المرحلة 5 شغالة: enums وأخطاء RPC والـparser وfile_id ودفعات
  types من 1 ل6 اتدمجت (PR أرقام 13 ل17 و19 ل21)، وStory في
  PR رقم 28 اتدمج بعد نهاية التدقيق. دفعة 9 أنواع auth/session اتدمجت في PR رقم 49، ودفعة 8
  Widget وFormattedText وMessageContent في PR رقم 48.
- تدقيق 22 ل26: الدفعات كلها اتدمجت لحد PR رقم 45 (أرقام 27
  و29 ل45 عدا 28 بتاع Story)، بما فيها باقي بندي 11 و12 في PR رقم
  44 وقناة updates المحدودة من بند 9 في PR رقم 45. الـIssues
  الخمسة اتقفلت بملخص مكتوب لكل واحدة بعد التحقق بندًا بندًا.
  باقيان معلنان من رقم 26 لمرحلة 6: تعبئة linked_channel من
  ChatFull، وDC migration الكاملة مع طبقة methods.
- اللي جاي: باقي
  دفعات الـ535 type على دفعات صغيرة معلنة، وبعد ثبات
  types/parser تيجي methods المرحلة 6، ثم الميديا والمكالمات
  داخل mgngram نفسه. بنود مفتوحة معلنة: WEB proxy carrier.

## المرحلة 0: البداية على نضافة — خلصت

- مسح محتوى الريبو القديم من الشجرة، مع بقاء تاريخ Git والتاجات زي ما هي.
- حصر Kurigram بالأرقام وتوليد قائمة parity كاملة: 494 method، و535 type،
  و33 handler، و77 filter، و46 enum.
- Rust workspace من كريتين: `mgngram` و`mgngram-tl`.
- محرك قراءة TL schema شغال: بيقرأ الـ 2700 constructor والـ function
  بتوع layer 237 وبيفصل الـ flag-gated params، مع اختبارات.
- CI على أحدث Ubuntu وأحدث Actions: fmt وclippy وtest.

## المرحلة 1: توليد كود TL — خلصت

- مولد كود من الـ schema بيطلع Rust types وfunctions لكل constructor وfunction:
  712 enum و924 function من الـ schema الثلاثة (main وauth_key وsys_msgs)،
  حوالي 117 ألف سطر كود متولد وقت البناء.
- serialization وdeserialization ثنائية لكل نوع، مع roundtrip test لكل enum
  ولكل function: 1636 اختبار roundtrip، والمجموع 1650 اختبار ناجح.
- الأنواع الخاصة اللي Kurigram بتعالجها يدويًا: Bool وVector وbytes وstring،
  وكمان FutureSalts وMessage وMsgContainer وGzipPacked.

## المرحلة 2: التشفير والنقل — خلصت

- AES-IGE وAES-CTR، وRSA بمفاتيح سيرفرات تيليجرام التسعة، وDiffie-Hellman
  وتحليل PQ، وSHA1 وSHA256، واشتقاق مفاتيح MTProto وحزم الرسايل وفكها
  بكل فحوصات الأمان اللي Kurigram بتعملها.
- نقل TCP: abridged وintermediate وpadded وfull وobfuscated بنوعيه،
  والبروكسيات SOCKS4 وSOCKS5 وHTTP وMTProxy بأسراره الثلاثة (عادي وdd وee
  FakeTLS بتحية ClientHello وطبقة records). اللي لسه بره: WEB proxy carrier.
- اختبارات على vectors معروفة: AES متعايرة مع OpenSSL، وRSA مع Python pow،
  ونقل رايح جاي على سوكيت محلي. المجموع 1665 اختبار ناجح.

## المرحلة 3: الجلسة والمصادقة — خلصت، والإثبات الحي تم

- إنشاء auth key بـ DH handshake كامل مع فحوصات الأمان، والرسائل المشفرة،
  وmsg_id والـ seq والـ acks والـ containers وفك gzip_packed.
- invoke للـ raw functions مع توجيه rpc_result وrpc_error، واسترداد
  bad_server_salt، وfuture salts، وping وping worker. FloodWait والـ DC
  migration بييجوا مع طبقة الـ client في المرحلة 6.
- تسجيل دخول bot وuser (كود تليفون وsign up)، وQR login token، وكلمة سر
  التحقق بخطوتين (SRP بـ PBKDF2 متعايرة مع Python).
- إثبات حي تم على السيرفر ببوت الاختبار: اتصال وget_me على DC4
  بعد USER_MIGRATE، ورسالة ورد، وإيقاف ثم recover_gaps سلّم
  الرسالة اللي اتبعتت أثناء الإيقاف من غير إعادة تسليم الأولى.
  خطأ DATE_EMPTY اللي ظهر في أول محاولة اتصلح من الجذر في PR
  رقم 18 قبل إعادة الاختبار الناجحة.

## المرحلة 4: التخزين والتحديثات — خلصت واتدمجت

- session storage: ذاكرة وSQLite بنفس schema وإصدار Kurigram (7)، وكاش
  الـ peers باليوزرنيم ورقم التليفون، وsession string رايح جاي بتوافق
  كامل مع صيغ Kurigram/Pyrogram الثلاثة، عشان جلسات المساعدين تشتغل.
- استقبال الـ updates: فك حاويات Updates بما فيها الـshort updates
  الثلاثة بتركيب رسالة قابلة للتصنيف، وتتبع pts/qts/seq لكل stream
  باستخراج شامل للعدادات والقنوات، وكشف الفجوات والتكرار بتطبيق ذري
  قبل التوزيع.
- الـ dispatcher بدلالات Kurigram الأصلية: مرور واحد على المجموعات
  تصاعديا، أول handler مطابق فلتره ناجح يكسب المجموعة، الرجوع الطبيعي
  للمجموعة اللي بعدها، ContinuePropagation يكمل داخل نفس المجموعة،
  وStopPropagation بيوقف الكل. Any امتداد Rust بيشتغل مرة واحدة بالظبط
  لكل update، وErrorHandler من مسار الاستثناءات بس.
- الـ 33 handler kind والـ 77 filter موجودين، بـ command وregex حقيقي
  وتركيب & و| و! زي Kurigram، واستخراج chat member وephemeral. بنودهم
  في PARITY.md غير معلمة لحد ما كل handler وfilter يبقى له اختبار سلوك
  والـcallbacks تبقى بالـclient والـtypes الكاملة في المرحلة 5. فلاتر
  محتاجة بيانات الشات (admin/forum/direct/linked_channel/bot/supergroup)
  بتاخدها من FilterContext بيملاه الـ client.
- متانة التخزين: تحقق من إصدار وschema ملف الجلسة، transactions للكتابة،
  حذف sidecars عند delete، صلاحيات 0600 على POSIX، ورفض الحقول غير
  الصالحة بدل تحويلها بصمت.
- المكالمات والموسيقى داخل نطاق mgngram نفسه بقرار محمود، وتتحدد
  مرحلتها صراحة في الخطة قبل التنفيذ، مش ضمنيًا.
- ربط العميل اتدمج (PR5 عند 838757b): config وload_session وconnect
  بـinitConnection ومضخة updates بحفظ الحالة قبل التسليم at-most-once.
- شريحة catch-up/reconnection بـPRs صغيرة متتابعة: أولها getDifference
  وgetChannelDifference الحي وكاش peers من الحاويات (fetch_peers) مع
  recover_gaps، بعدها إعادة الاتصال بـbackoff وsession stop، بعدها
  إبطال كاش الرتب على أحداث chat member وتعويضه عند الاستدراك.
- الإثبات الحي تم زي ما هو موثق في المرحلة 3 والحالة الحالية.

## المرحلة 5: الـ types والـ parser — شغالة، دفعات 1 ل7 و9 اتدمجت ودفعة 8 في PR رقم 48

- أول شريحة: الـ enums الـ 46 كلهم، وأخطاء RPC بجدول Kurigram الكامل
  (945 خطأ معروف)، وparser الـ HTML والـ Markdown رايح جاي مع entities
  بأوفست UTF-16، ونوع MessageEntity بتحويل raw TL رايح جاي من غير فقد.
- شريحة file_id: فك وتركيب كامل byte-for-byte بvectors مسجلة من
  Kurigram نفسه لكل أنواع الميديا ومصادر الـthumbnail وتخطيطات
  الإصدارات، وfile_unique_id. مسارين encode عند Kurigram ما بيرجعوش
  roundtrip (web location وweb unique) اتصلحوا من الجذر على التخطيط
  اللي decoder Kurigram نفسه بيقراه، وموثقين في الكود.
- دفعة types الأولى: أنواع المستخدم والشات الأساسية.
- دفعة الرسائل والميديا الأساسية: Photo وDocument وAnimation وAudio
  وVoice وVideo وVideoNote وSticker وThumbnail وStrippedThumbnail
  وMaskPosition وFile، مع Message الأساسي بـsender_chat
  وauthor_signature صريحين وتصنيف ميديا مطابق لـKurigram والـraw
  محفوظ كامل. باقي سطح Message (service actions وreactions وforward
  origin وreply markup) في دفعات جاية، وبند Message في PARITY لسه
  غير معلم.
- دفعة باقي Message والتفاعل والكيبورد: forward origin بأنواعه
  الخمسة، وreactions مع paid reactors، وreply header بكل ids
  والquote والexternal reply، وreply markup بأزرار inline وreply
  الملونة (ButtonStyle مع أيقونة custom emoji، وLINK بيفشل صراحة
  زي Kurigram)، والرسائل المؤقتة صريحة (id صفر و
  ephemeral_message_id والمستقبل وEphemeralMessageParameters).
  اللي لسه بره ومعلن: service actions وباقي ميديا Message
  الإضافية، وبند Message في PARITY لسه غير معلم.
- دفعة service actions: تصنيف كل MessageAction لـ
  MessageServiceType بفروع Kurigram المعتمدة على السياق
  (supergroup/channel، وdirect price، وtopic hidden/closed،
  وgroup/phone call started/ended، وbot allowed domain،
  وsuggested post approval)، مع الحقول الأساسية الصريحة
  (أعضاء جدد وjoin type، وleft member، وعنوان وصورة الشات،
  وcreated flags، وmigrate ids، وchat boost، وconnected
  website، وauto-delete time، وcustom text) والraw محفوظ كامل
  للأنواع المتداخلة (gift وpayment وsuggested post وchecklist
  وcommunity وغيرها) لدفعات جاية. اللي لسه بره ومعلن: باقي
  ميديا Message الإضافية في دفعة لوحدها، وبند Message في
  PARITY لسه غير معلم.
- دفعة باقي ميديا Message الإضافية: Contact وLocation وVenue وDice
  وGame وInvoice وPoll وPollOption وWebPage بحقول صريحة مربوطة في
  Message، والraw محفوظ كامل فمفيش field بيقع في أي اتجاه، ومن
  غير قيم مخترعة (persistent id بايتات زي ما وصل، وvoter count
  غائب يفضل None). اللي لسه بره ومعلن: Story وGiveaway وPaidMedia
  وChecklist وWidget وFormattedText وMessageContent لدفعات جاية،
  وبند Message في PARITY لسه غير معلم.
- دفعة Giveaway وPaidMedia وChecklist: Giveaway وGiveawayWinners
  وPaidMediaInfo وPaidMediaPreview وChecklist وChecklistTask بحقول
  صريحة مربوطة في Message، والraw محفوظ كامل، ومن غير قيم مخترعة
  (مراجع القنوات والفائزين ids صريحة لحد حل العميل). اللي لسه بره
  ومعلن: Story لوحده في دفعة جاية، وWidget وFormattedText
  وMessageContent، وبند Message في PARITY لسه غير معلم.
- دفعة Story: Story بحقول صريحة مربوطة في Message، والraw محفوظ
  كامل، ومن غير قيم مخترعة (مراجع الـpeers ids صريحة، ومفيش fetch
  للskipped أو min جوه الـparser). اللي لسه بره ومعلن: MediaArea
  وStoryView وWidget وFormattedText وMessageContent، وبند Message
  في PARITY لسه غير معلم.
- دفعة 8 في PR رقم 48: Widget بشكل Kurigram (html من فك ضغط
  zlib/gzip محدود، والفشل أو html الفاضي يرجع None) وFormattedText
  بـparse_mode وMessageContent بحقول الميديا الكاملة بما فيها Story،
  مربوطين في Message. دفعة 9 أنواع auth/session اتدمجت في PR رقم 49.
- اللي لسه بره ومعلن: باقي الـ 535 type class على دفعات صغيرة معلنة.
  مفيش methods أو calls قبل ثبات types/parser.
- بنود مفتوحة معلنة من مراحل قبلها: WEB proxy carrier.
  الإثبات الحي للرسائل تم.
- تدقيق Issues رقم 22 ل26 خلص واتقفل، وStory اتدمج في PR رقم 28
  بعد نهاية التدقيق.
  أول دفعة اتدمجت في PR رقم 27 عند bd91242 (بانك parser على العربي،
  وحد 16 MiB لطول الباكت وفك gzip). دفعة باقي رقم 22 الخاصة
  بـ TL/file_id في PR رقم 29: حد عمق recursion، ورفض عناصر vector
  صفرية البايت، وحد RLE وإدخال في file_id، وحواف bytes وschema
  وcodegen، باختبارات regression فشلت قبل الإصلاح ونجحت بعده.
  دفعة رقم 26 جزء 1 في PR رقم 30: توجيه qts بتاع
  UpdateChannelParticipant للـ stream صفر، وUpdateChannelTooLong
  من غير pts بيطلب channel difference، وفحوص تقدم الـ difference،
  وحساب مشبع للعدادات ومعرفات الـ peers غير الموثوقة، باختبارات
  regression فشلت قبل الإصلاح ونجحت بعده. دفعة رقم 25 جزء 1 في
  PR رقم 36 بالتوازي مع PR رقم 32 و34 ومن غير ما تلمس ملفاتهم:
  تخصيص (msg_id, seq_no) والتسجيل والكتابة على الـ wire تحت قفل
  الـ sender فمفيش send يسبق التاني، وsend_body بيرفض على جلسة
  stopped من غير ما يسجل pending، ومسار انتظار واحد بيمسح إدخال
  الـ pending عند timeout الـ invoke والـ ping، باختبارات
  regression فشلت قبل الإصلاح ونجحت بعده. دفعة رقم 25 التالية
  بندا 1 و5: الـ ping worker بيحتفظ بمرجع ضعيف وبيقف مع stop أو
  خطأ إرسال، وكتابة الإرسال نفسها بتتلغي مع stop فما بيسربش
  الجلسة والـ auth key، وتوجيه الرسائل بيفك gzip_packed بميزانية
  فك ضغط واحدة مشتركة لكل أبناء الباكت قبل التوجيه وبيفك حاويات
  MsgContainer
  المتداخلة بحد عمق وبيتبنى server_salt من new_session_created،
  باختبارات regression فشلت قبل الإصلاح ونجحت بعده. دفعة رقم 25
  الأخيرة بندا 4 و6: مهلة واحدة معلنة 15 ثانية لمحاولة الاتصال
  كلها (TCP connect ومصافحات البروكسي وfake-TLS وكتابة علامة
  الـ framing) فالبروكسي العالق ما يعلقش connect بلا حد، و
  frame_packet بيرفض الأطوال اللي الـ framing ما يقدرش يمثلها
  وحمولة abridged غير كاملة الكلمات بدل القص الصامت وseq_no
  بيلف عند u32::MAX، وmodpow_bytes بيرجع فاضي مع modulus صفر
  بدل بانك القسمة على صفر، باختبارات regression فشلت قبل
  الإصلاح ونجحت بعده. بكده بنود رقم 25 الباقية صفر.
  دفعة رقم 23 بندا 7 و8: مصافحات البروكسي بترفض حقن CRLF في
  HTTP CONNECT وبتحصر عناوين IPv6، وSOCKS5 ما بيبعتش كلمة السر
  لطريقة مصادقة ما اتعرضتش وبيتحقق من إصدار رد المصادقة، و
  SOCKS4 بيرفض null في اسم المستخدم وبيستخدم SOCKS4a لحل
  أسماء النطاقات عند البروكسي وبيتحقق من بايت الرد الأول، و
  Debug بتاع Proxy وAuthKey بيحجب كلمات السر والـ secret والـ
  auth key، وملف جلسة SQLite بيتنشأ 0o600 قبل فتحه وبيتضيق
  الموجود قبل قراءته مع busy_timeout خمس ثواني، باختبارات
  regression فشلت قبل الإصلاح ونجحت بعده.
  دفعة رقم 23 الأخيرة: توصيل ReplayGuard ونافذة وقت msg_id في
  حلقة الاستقبال فالرسالة المعادة أو بره النافذة بتقع قبل التوجيه،
  ومقارنة HMAC الـ fake-TLS بقت ثابتة الوقت. ملاحظات CodeRabbit
  على PR رقم 43 اتصلحت من الجذر: الجلسة المستعادة من غير offset
  معروف بتأسسه من أول باكت موثق قبل فرض النافذة وإشعارات
  bad_server_salt وbad_msg_notification الموثقة بتتحفظ وبتعيد
  المزامنة بدل ما تقع، وReplayGuard بيحتفظ بأرضية أعلى معرف
  مطرود فالمنسي يفضل مرفوض جوه النافذة، والحداثة على الغلاف
  الخارجي بس فالابن القديم جوه حاوية جديدة بيتسلم مرة واحدة
  وحماية الإعادة على معرفه، باختبارات regression.
  regression فشلت قبل الإصلاح ونجحت بعده. دفعة رقم 26 جزء 2 في
  PR رقم 32 بالتوازي مع باقي parser رقم 24 عند الميوز التاني، وكل
  واحد يراجع شغل التاني: ping worker بيوقف الجلسة الزومبي عشان
  إعادة الاتصال، وskip_updates بيكتب cursor طازة من getState على
  restart وreconnect ويمسح cursors القنوات، وعزل بانك handlers
  الـ Disconnect والـ Error، وفشل جلب الـ difference بيبقى طلب
  قابل لإعادة الإصدار بالظبط بما فيه قناة من غير cursor.
  ملاحظات CodeRabbit على PR رقم 32 اتصلحت من الجذر: الطلبات غير
  المكتملة بقت ملك العميل نفسه مش outcome ممكن يضيع، وبتتصالح مع
  الـ cursor المؤكد قبل إعادة الإصدار، وفشل المصادقة النهائي
  بيتنقل بدل ما يبان نجاح قابل لإعادة المحاولة، وبداية التشغيل
  ماسكة بوابة التحديثات عبر الاتصال وgetState والتصفير، وفلاتر
  Error معزولة زي الـ callbacks.
  دفعة رقم 26 التالية في PR رقم 37 بالتوازي مع PR رقم 34 و35 و36
  ومن غير ملفات مشتركة معاهم غير الملف ده: بند 8 معرفات handlers
  ثابتة ومتزايدة وما بتتكررش فالحذف ما يمسحش handler غلط بعد إزاحة،
  وجزء dispatcher من بند 12 إن HandlerKind::Any ما يطابقش Lifecycle
  ولا يستهلك الجروب، وجزء التصنيف من بند 11 إن MessageMediaEmpty
  يبقى من غير ميديا وfilters::channel يستبعد monoforum الـ direct.
  دفعة رقم 26 بندا 9 و10: حدود معلنة لكل كاشات الذاكرة، قرارات
  العضو 8192 بإخلاء الأقدم وترجع مجهولة مش قديمة، وحارس qts لكل
  (شات، مستخدم) 8192 وحارس نسخة legacy لكل شات 1024 وبيتصفروا عند
  الحد ورا أرضية محافظة فقرار قبل التصفير بيترفض لأي عضو ومفيش
  نافذة كاش قديم، وتصفير legacy بيمسح حقائق admin تعويضًا لأن نسخ
  legacy عدادات لكل شات فأرضية عالية من شاتات تانية ما تسيبش admin
  قديم موجب وراها، وأرضية qts بتتحسب آخر qts في تحديث العضو فإعادة
  تسليم قبل التصفير ما تقلبش حقيقة admin، وفحص حارس الحظر العام بقى O(1) بفهرس لكل
  مستخدم بدل مسح الكل، ومجموعات حقائق الفلاتر (bot_ids وغيرها)
  8192 لكل مجموعة بإخلاء الأقدم وترجع مجهولة. وقفل streams وstorage
  بيتسقطوا حوالين كل callback مستخدم في process_pending وprocess_batch
  مع الحفاظ على حفظ الحالة قبل التسليم وترتيب Kurigram المتداخل
  وat-most-once. وباقي بند 9 في دفعة الجلسة (PR رقم 45، اتدمج):
  قناة updates محدودة 512 وطابور spill محدود 512
  عند حلقة الاستقبال، فالحد المعلن للذاكرة 1024 جسم. توجيه
  التحديث ما بيستناش مكان في القناة، فالردود والتحكم
  (rpc_result وpong وbad_server_salt) بتتقدم حتى والقناة
  مليانة والمضخة مستنية RPC، والتحديثات الفائضة بتتنقل
  للقناة بترتيبها لما المضخة تفضي. الفيض فوق حد الـspill
  بينهي الجلسة بصوت عالٍ وبيفشل المنتظرين فورًا بدل إسقاط
  صامت أو تعليق، واللي في القناة بيتسلم قبل القفل،
  والاسترجاع حسب الإعداد: الافتراضي skip_updates=true بيكتب
  cursor طازة من getState وبيتخطى غير المسلم،
  وskip_updates=false بيكمل catch-up من آخر cursor محفوظ
  اللي ما تقدمش فوق غير المسلم. دفعة رقم 26 باقي 11 و12
  (PR رقم 44، اتدمج):
  me_username بيترجع بعد restart من كاش peers اللي
  record_authorization بيكتبه للحساب نفسه، وChannelForbidden
  الـ supergroup بيفضل supergroup في الفلاتر، وAdvance بيقفل pts وqts
  وseq وdate بحد أقصى أحادي فما يرجعش لورا، وinvoke بيستنى FloodWait
  لحد sleep_threshold (الافتراضي 10 ثواني) بحد 3 محاولات وبعدها الخطأ
  المسمى، و303 DC migrate أثناء connect بينقل الجلسة ويعيد المحاولة
  مرة، وdisconnect وstop محميين بـ generation من اتصال متزامن،
  وconnect الجاري بيتلغي بـ stop. اللي لسه معلن: linked_channel محتاج
  ChatFull من methods المرحلة 6 فما بيتملاش من حاويات updates، وDC
  migration الكاملة مع طبقة methods.
- حالة التدقيق عند `a958e15`: دفعات 22 ل26 كلها اتدمجت لحد
  PR رقم 45، بما فيها باقي رقم 26 في PR رقم 44 (باقي 11 و12)
  وPR رقم 45 (قناة updates محدودة بسلوك امتلاء معلن من بند
  9). Issues رقم 22 ل26 كلها اتقفلت بملخص مكتوب بعد التحقق،
  وباقيا رقم 26 المعلنان لمرحلة 6 هما
  linked_channel من ChatFull وDC migration الكاملة.

## المرحلة 6: الـ methods على دفعات

بالترتيب حسب الحجم والأهمية، وكل دفعة باختباراتها قبل اللي بعدها:

1. messages (115) وusers (23) وauth (19)
2. chats (96) وinvite_links (17) وcontacts (10)
3. bots (48) وstickers (28) وstories (23)
4. payments (45) وwallet (9) وpremium (3)
5. account (11) وnewsfeed (11) وbusiness (5) وfolders وphone وpassword
6. utilities (17) وadvanced (9)

## المرحلة 7: الميديا والملفات

- رفع وتنزيل الملفات على أجزاء، مع progress، وDC migration، وCDN.
- إرسال كل أنواع الميديا، والألبومات، والـ thumbnails.

## المرحلة 8: الإغلاق

- قائمة parity كلها متعلم عليها، من غير استثناءات صامتة.
- أمثلة شغالة، وتوثيق، وقياس أداء قدام Kurigram بالأرقام.
- إصدار رسمي على GitHub.
