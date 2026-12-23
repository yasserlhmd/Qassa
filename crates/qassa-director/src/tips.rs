//! Common points for everyday subjects, for when no AI is set up: "3 tips
//! for better sleep" still gets a first script to change. They are plain,
//! widely known advice, with no numbers, names or medical promises, and the
//! person always reads the script before the video is made. A subject that
//! is not clearly one of these gets nothing, and the person is asked.

/// The most points a script takes.
const MOST: usize = 5;

/// How many points a subject asks for: the number in it, else three.
pub(crate) fn wanted(topic: &str) -> usize {
    let digits: String = topic
        .chars()
        .map(|c| match c {
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            c => c,
        })
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    match digits.parse::<usize>() {
        Ok(n) if (2..=MOST).contains(&n) => n,
        _ => 3,
    }
}

struct Subject {
    /// Words that name it, folded (see [`fold`]), English then Arabic.
    names: &'static [&'static str],
    en: [&'static str; 5],
    ar: [&'static str; 5],
}

/// Words that say nothing about what the video is about.
const PLAIN: &[&str] = &[
    "a",
    "an",
    "the",
    "of",
    "for",
    "to",
    "in",
    "on",
    "at",
    "with",
    "and",
    "or",
    "my",
    "your",
    "how",
    "what",
    "why",
    "about",
    "is",
    "are",
    "you",
    "i",
    "we",
    "tip",
    "tips",
    "way",
    "ways",
    "step",
    "steps",
    "idea",
    "ideas",
    "thing",
    "things",
    "rule",
    "rules",
    "habit",
    "habits",
    "secret",
    "secrets",
    "reason",
    "reasons",
    "mistake",
    "mistakes",
    "advice",
    "guide",
    "better",
    "best",
    "good",
    "great",
    "easy",
    "easily",
    "simple",
    "quick",
    "quickly",
    "fast",
    "faster",
    "more",
    "most",
    "every",
    "everyone",
    "beginner",
    "beginners",
    "start",
    "starting",
    "started",
    "improve",
    "make",
    "making",
    "get",
    "getting",
    "home",
    "day",
    "daily",
    "new",
    "important",
    "benefits",
    "help",
    "well",
    "that",
    "this",
    "should",
    "know",
    "people",
    "anyone",
    "from",
    "without",
    "نصائح",
    "نصيحه",
    "نصايح",
    "خطوات",
    "خطوه",
    "طرق",
    "طريقه",
    "افكار",
    "فكره",
    "اشياء",
    "قواعد",
    "عادات",
    "عاده",
    "اسرار",
    "اسباب",
    "سبب",
    "اخطاء",
    "خطا",
    "افضل",
    "اسهل",
    "سهله",
    "بسيطه",
    "سريعه",
    "اهم",
    "كيف",
    "كيفيه",
    "احسن",
    "تحسن",
    "نحسن",
    "ماذا",
    "لماذا",
    "عن",
    "في",
    "من",
    "الي",
    "علي",
    "مع",
    "بدون",
    "كل",
    "يوم",
    "يوميا",
    "جديد",
    "جديده",
    "للمبتدئين",
    "المبتدئين",
    "البيت",
    "المنزل",
    "تحسين",
    "فوائد",
    "اهميه",
    "تبدا",
    "ابدا",
    "و",
    "لك",
    "تساعدك",
    "تجعل",
    "ان",
];

const SUBJECTS: &[Subject] = &[
    Subject {
        names: &["sleep", "sleeping", "asleep", "bedtime", "insomnia", "نوم", "النوم", "نومك", "الارق", "ارق", "تنام"],
        en: [
            "Go to bed and wake up at the same time every day",
            "Put your phone away before bed",
            "Keep your room cool, dark and quiet",
            "Skip coffee late in the day",
            "Wind down with a book or a warm shower",
        ],
        ar: [
            "نم واستيقظ في الوقت نفسه كل يوم",
            "أبعد الجوال قبل النوم",
            "اجعل غرفتك باردة ومظلمة وهادئة",
            "تجنّب القهوة في آخر النهار",
            "اهدأ قبل النوم بكتاب أو حمّام دافئ",
        ],
    },
    Subject {
        names: &["coffee", "espresso", "brew", "brewing", "قهوه", "القهوه", "قهوتك"],
        en: [
            "Grind the beans just before you brew",
            "Use fresh, filtered water",
            "Let boiling water rest a moment before you pour",
            "Weigh the coffee so every cup tastes the same",
            "Clean your tools after every use",
        ],
        ar: [
            "اطحن البن قبل التحضير مباشرة",
            "استخدم ماءً نقيًا ومفلترًا",
            "اترك الماء المغلي يهدأ قليلًا قبل الصب",
            "زِن البن ليكون طعم كل كوب ثابتًا",
            "نظّف أدواتك بعد كل استخدام",
        ],
    },
    Subject {
        names: &[
            "study",
            "studying",
            "exam",
            "exams",
            "homework",
            "revision",
            "دراسه",
            "الدراسه",
            "مذاكره",
            "المذاكره",
            "تذاكر",
            "اختبار",
            "الاختبار",
            "اختبارات",
            "الاختبارات",
            "امتحان",
            "الامتحان",
            "الامتحانات",
        ],
        en: [
            "Study in short sessions with real breaks",
            "Test yourself instead of rereading",
            "Start with the hardest subject",
            "Keep your phone in another room",
            "Explain what you learned to someone else",
        ],
        ar: ["ذاكر في جلسات قصيرة بينها راحة حقيقية", "اختبر نفسك بدل إعادة القراءة", "ابدأ بأصعب مادة", "ضع الجوال في غرفة أخرى", "اشرح ما تعلمته لشخص آخر"],
    },
    Subject {
        names: &[
            "money",
            "saving",
            "savings",
            "save",
            "budget",
            "budgeting",
            "spending",
            "مال",
            "المال",
            "فلوس",
            "الفلوس",
            "توفير",
            "التوفير",
            "توفر",
            "ادخار",
            "الادخار",
            "ميزانيه",
            "الميزانيه",
            "مصروف",
        ],
        en: [
            "Write down what you spend",
            "Set money aside as soon as you get paid",
            "Wait a day before you buy something you want",
            "Cancel subscriptions you don't use",
            "Make a list before you shop",
        ],
        ar: ["اكتب كل ما تصرفه", "ادّخر فور استلام راتبك", "انتظر يومًا قبل شراء ما تشتهيه", "ألغِ الاشتراكات التي لا تستخدمها", "اكتب قائمة قبل التسوق"],
    },
    Subject {
        names: &[
            "fitness",
            "workout",
            "workouts",
            "exercise",
            "exercising",
            "gym",
            "training",
            "رياضه",
            "الرياضه",
            "تمرين",
            "التمرين",
            "تمارين",
            "التمارين",
            "لياقه",
            "اللياقه",
            "النادي",
        ],
        en: [
            "Start small and stay consistent",
            "Warm up before every workout",
            "Learn good form before you add weight",
            "Rest days are part of the plan",
            "Pick a workout you enjoy",
        ],
        ar: ["ابدأ بالقليل واستمر عليه", "سخّن قبل كل تمرين", "تعلّم الأداء الصحيح قبل زيادة الوزن", "أيام الراحة جزء من الخطة", "اختر تمرينًا تستمتع به"],
    },
    Subject {
        names: &["walk", "walking", "steps", "مشي", "المشي", "تمشي"],
        en: [
            "Walk at the same time every day",
            "Wear comfortable shoes",
            "Take the stairs when you can",
            "Walk while you talk on the phone",
            "Invite a friend to walk with you",
        ],
        ar: ["امشِ في الوقت نفسه كل يوم", "البس حذاءً مريحًا", "اصعد الدرج كلما استطعت", "امشِ وأنت تتكلم في الهاتف", "ادعُ صديقًا ليمشي معك"],
    },
    Subject {
        names: &["water", "hydration", "hydrated", "ماء", "الماء", "المويه", "مويه"],
        en: [
            "Start your morning with a glass of water",
            "Keep a bottle where you can see it",
            "Drink a glass with every meal",
            "Add lemon or mint for flavour",
            "Drink more when it's hot or you move a lot",
        ],
        ar: ["ابدأ صباحك بكوب ماء", "ضع زجاجة الماء أمام عينيك", "اشرب كوبًا مع كل وجبة", "أضف الليمون أو النعناع للنكهة", "اشرب أكثر في الحر وعند الحركة"],
    },
    Subject {
        names: &[
            "productivity",
            "productive",
            "focus",
            "focused",
            "concentration",
            "procrastination",
            "procrastinating",
            "انتاجيه",
            "الانتاجيه",
            "انتاجيتك",
            "تركيز",
            "التركيز",
            "تركيزك",
            "تسويف",
            "التسويف",
        ],
        en: [
            "Choose your one most important task",
            "Turn off notifications while you work",
            "Work in short blocks, then take a break",
            "Do the hard thing first",
            "Plan tomorrow before you finish today",
        ],
        ar: ["اختر أهم مهمة واحدة", "أغلق الإشعارات وقت العمل", "اعمل في فترات قصيرة ثم استرح", "ابدأ بالأصعب", "خطّط لغدك قبل أن تنهي يومك"],
    },
    Subject {
        names: &["morning", "mornings", "routine", "صباح", "الصباح", "صباحك", "روتين", "الروتين", "صباحي"],
        en: [
            "Prepare your clothes and bag the night before",
            "Get up when the first alarm rings",
            "Open the curtains and let the light in",
            "Move your body for a few minutes",
            "Leave your phone until after breakfast",
        ],
        ar: ["جهّز ملابسك وحقيبتك من الليل", "انهض مع أول منبّه", "افتح الستائر ودع الضوء يدخل", "حرّك جسمك لدقائق", "اترك الجوال إلى ما بعد الفطور"],
    },
    Subject {
        names: &["phone", "screen", "scrolling", "addiction", "جوال", "الجوال", "الهاتف", "الشاشه", "الشاشات", "ادمان"],
        en: [
            "Turn off notifications you don't need",
            "Keep your phone out of the bedroom",
            "Take the apps that waste your time off the first page",
            "Eat without a screen",
            "Fill the time with something you love",
        ],
        ar: [
            "أغلق الإشعارات التي لا تحتاجها",
            "أبقِ الجوال خارج غرفة النوم",
            "أبعد التطبيقات التي تضيّع وقتك عن الشاشة الأولى",
            "تناول طعامك بدون شاشة",
            "املأ الوقت بشيء تحبه",
        ],
    },
    Subject {
        names: &["reading", "read", "book", "books", "قراءه", "القراءه", "كتاب", "كتب", "الكتب", "تقرا"],
        en: [
            "Read a few pages at the same time every day",
            "Always carry a book with you",
            "Choose books you enjoy, not books you should read",
            "Stop reading a book you don't like",
            "Write down one idea from every book",
        ],
        ar: [
            "اقرأ صفحات قليلة في الوقت نفسه كل يوم",
            "احمل معك كتابًا دائمًا",
            "اختر الكتب التي تستمتع بها",
            "اترك الكتاب الذي لا يعجبك",
            "اكتب فكرة واحدة من كل كتاب",
        ],
    },
    Subject {
        names: &["cooking", "cook", "kitchen", "طبخ", "الطبخ", "المطبخ", "تطبخ"],
        en: [
            "Read the whole recipe before you start",
            "Prepare all your ingredients first",
            "Taste as you cook",
            "Heat the pan before you add the food",
            "Clean while you wait",
        ],
        ar: ["اقرأ الوصفة كاملة قبل أن تبدأ", "جهّز كل المكونات أولًا", "تذوّق وأنت تطبخ", "سخّن المقلاة قبل إضافة الطعام", "نظّف وأنت تنتظر"],
    },
    Subject {
        names: &[
            "eating",
            "food",
            "diet",
            "meals",
            "nutrition",
            "healthy",
            "اكل",
            "الاكل",
            "طعام",
            "الطعام",
            "غذاء",
            "الغذاء",
            "وجبات",
            "صحي",
            "الصحي",
            "تغذيه",
            "التغذيه",
        ],
        en: [
            "Fill half your plate with vegetables",
            "Eat slowly and enjoy your food",
            "Cook at home more often",
            "Keep fruit where you can see it",
            "Drink water instead of soda",
        ],
        ar: ["املأ نصف طبقك بالخضار", "كُل ببطء واستمتع بطعامك", "اطبخ في البيت أكثر", "ضع الفاكهة أمام عينيك", "اشرب الماء بدل المشروبات الغازية"],
    },
    Subject {
        names: &[
            "travel",
            "traveling",
            "travelling",
            "trip",
            "trips",
            "packing",
            "vacation",
            "سفر",
            "السفر",
            "رحله",
            "رحلتك",
            "الرحله",
            "تسافر",
            "الشنطه",
            "حقيبه",
        ],
        en: [
            "Pack light and leave room in your bag",
            "Keep a copy of your documents",
            "Put your charger and medicine in your hand bag",
            "Download maps before you leave",
            "Try the food where the locals eat",
        ],
        ar: ["خفّف حقيبتك واترك فيها مساحة", "احتفظ بنسخة من مستنداتك", "ضع الشاحن والأدوية في حقيبة اليد", "نزّل الخرائط قبل السفر", "كُل حيث يأكل أهل البلد"],
    },
    Subject {
        names: &["filming", "film", "video", "videos", "shooting", "تصوير", "التصوير", "فيديو", "الفيديو", "فيديوهات", "تصور"],
        en: [
            "Face the window for soft light",
            "Wipe your lens before you film",
            "Get close to the microphone",
            "Hold the phone steady or lean it on something",
            "Say the most important thing first",
        ],
        ar: ["قابل النافذة لتحصل على ضوء ناعم", "امسح عدسة الجوال قبل التصوير", "اقترب من الميكروفون", "ثبّت الجوال أو أسنده على شيء", "قل أهم شيء في البداية"],
    },
    Subject {
        names: &["photo", "photos", "photography", "pictures", "صور", "الصور", "صوره", "فوتوغرافي"],
        en: [
            "Clean your lens first",
            "Look for soft light in the morning or before sunset",
            "Move closer instead of zooming in",
            "Keep the background simple",
            "Take several shots and keep the best one",
        ],
        ar: ["نظّف العدسة أولًا", "ابحث عن الضوء الناعم صباحًا أو قبل الغروب", "اقترب بدل التكبير", "اجعل الخلفية بسيطة", "التقط عدة صور واحتفظ بالأجمل"],
    },
    Subject {
        names: &[
            "content",
            "creator",
            "creators",
            "followers",
            "instagram",
            "tiktok",
            "youtube",
            "account",
            "محتوي",
            "المحتوي",
            "متابعين",
            "المتابعين",
            "انستقرام",
            "تيك",
            "توك",
            "يوتيوب",
            "حسابك",
        ],
        en: [
            "Talk about one clear subject",
            "Win attention in the first seconds",
            "Post on days you can keep up with",
            "Answer the comments",
            "Look at what worked and make more of it",
        ],
        ar: ["تكلّم في موضوع واحد واضح", "اجذب الانتباه من أول الثواني", "انشر في أيام تستطيع الالتزام بها", "ردّ على التعليقات", "انظر إلى ما نجح واصنع مثله"],
    },
    Subject {
        names: &[
            "business",
            "selling",
            "sales",
            "sell",
            "store",
            "shop",
            "customers",
            "مشروع",
            "مشروعك",
            "المشروع",
            "تجاره",
            "التجاره",
            "بيع",
            "البيع",
            "متجر",
            "متجرك",
            "المبيعات",
            "العملاء",
        ],
        en: [
            "Solve one clear problem",
            "Listen to your first customers",
            "Show your product in real use",
            "Make it easy to order and to ask",
            "Keep the promises you make",
        ],
        ar: ["حلّ مشكلة واحدة واضحة", "استمع إلى عملائك الأوائل", "اعرض منتجك وهو يُستخدم", "سهّل الطلب والسؤال", "التزم بوعودك"],
    },
    Subject {
        names: &["speaking", "speech", "presentation", "presentations", "audience", "القاء", "الالقاء", "خطابه", "الخطابه", "الجمهور", "عرض", "تقديمي"],
        en: [
            "Start with a story or a question",
            "Practise out loud",
            "Speak slower than you think you should",
            "Look at one person at a time",
            "End with one clear message",
        ],
        ar: ["ابدأ بقصة أو سؤال", "تدرّب بصوت مسموع", "تكلّم أبطأ مما تظن", "انظر إلى شخص واحد كل مرة", "اختم برسالة واحدة واضحة"],
    },
    Subject {
        names: &["interview", "interviews", "job", "cv", "resume", "مقابله", "المقابله", "مقابلات", "وظيفه", "الوظيفه", "وظيفيه", "السيره"],
        en: [
            "Read about the company first",
            "Prepare short stories about your work",
            "Arrive a little early",
            "Ask a question of your own",
            "Send a thank you message after",
        ],
        ar: ["اقرأ عن الشركة أولًا", "جهّز قصصًا قصيرة عن عملك", "احضر قبل الموعد بقليل", "اطرح سؤالًا من عندك", "أرسل رسالة شكر بعدها"],
    },
    Subject {
        names: &["language", "languages", "english", "arabic", "vocabulary", "لغه", "اللغه", "لغات", "الانجليزيه", "انجليزي", "الانجليزي"],
        en: [
            "Practise a little every day",
            "Listen to things you enjoy in the language",
            "Learn whole sentences, not single words",
            "Speak early, even with mistakes",
            "Change your phone to the language",
        ],
        ar: ["تدرّب قليلًا كل يوم", "استمع إلى ما تحبه بهذه اللغة", "تعلّم جملًا كاملة لا كلمات مفردة", "تكلّم مبكرًا ولو أخطأت", "غيّر لغة جوالك إليها"],
    },
    Subject {
        names: &["stress", "stressed", "calm", "relax", "relaxing", "relaxation", "توتر", "التوتر", "ضغط", "الضغوط", "هدوء", "الهدوء", "استرخاء", "الاسترخاء"],
        en: [
            "Breathe slowly for a minute",
            "Go outside for a short walk",
            "Write down what worries you",
            "Do one thing at a time",
            "Talk to someone you trust",
        ],
        ar: ["تنفّس ببطء لدقيقة", "اخرج في مشي قصير", "اكتب ما يقلقك", "افعل شيئًا واحدًا كل مرة", "تكلّم مع شخص تثق به"],
    },
    Subject {
        names: &["plant", "plants", "houseplants", "gardening", "garden", "نبات", "نباتات", "النباتات", "نبته", "زراعه", "الزراعه", "حديقه"],
        en: [
            "Check the soil before you water",
            "Put the plant where it gets enough light",
            "Use a pot with holes in the bottom",
            "Wipe the dust off the leaves",
            "Start with plants that forgive mistakes",
        ],
        ar: ["تفقّد التربة قبل السقي", "ضع النبتة حيث يصلها ضوء كافٍ", "استخدم إناءً فيه ثقوب من الأسفل", "امسح الغبار عن الأوراق", "ابدأ بنباتات تتحمّل الأخطاء"],
    },
    Subject {
        names: &[
            "cleaning",
            "organizing",
            "organising",
            "tidy",
            "tidying",
            "declutter",
            "decluttering",
            "clutter",
            "تنظيف",
            "التنظيف",
            "ترتيب",
            "الترتيب",
            "تنظيم",
            "ترتب",
        ],
        en: [
            "Start with one small corner",
            "Give everything its own place",
            "Let go of what you don't use",
            "Put things back right after you use them",
            "Tidy a little every evening",
        ],
        ar: ["ابدأ بزاوية صغيرة واحدة", "اجعل لكل شيء مكانًا", "تخلّص مما لا تستخدمه", "أعد الأشياء إلى مكانها بعد استخدامها", "رتّب قليلًا كل مساء"],
    },
    Subject {
        names: &[
            "password",
            "passwords",
            "online",
            "safety",
            "security",
            "privacy",
            "scam",
            "scams",
            "كلمه",
            "المرور",
            "امان",
            "الامان",
            "خصوصيه",
            "الخصوصيه",
            "احتيال",
            "الاحتيال",
        ],
        en: [
            "Use a different password for every account",
            "Turn on sign-in with a second step",
            "Don't open links from people you don't know",
            "Keep your phone and apps up to date",
            "Never share a code sent to your phone",
        ],
        ar: ["استخدم كلمة مرور مختلفة لكل حساب", "فعّل التحقق بخطوتين", "لا تفتح روابط من أشخاص لا تعرفهم", "حدّث جوالك وتطبيقاتك", "لا تعطِ أحدًا الرمز الذي يصلك"],
    },
    Subject {
        names: &["ramadan", "fasting", "iftar", "suhoor", "رمضان", "صيام", "الصيام", "افطار", "الافطار", "سحور", "السحور"],
        en: [
            "Don't skip suhoor",
            "Break your fast gently, then rest before the meal",
            "Drink water through the evening",
            "Plan the week's meals ahead",
            "Leave quiet time for yourself every day",
        ],
        ar: ["لا تفوّت السحور", "أفطر بلطف ثم استرح قبل الوجبة", "اشرب الماء على مدار المساء", "خطّط لوجبات الأسبوع مسبقًا", "اترك وقتًا هادئًا لنفسك كل يوم"],
    },
];

/// One form for matching: lower case, no short vowels, one alef, ya and ta marbuta.
fn fold(word: &str) -> String {
    word.to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '\u{064B}'..='\u{0652}' | '\u{0640}'))
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            c => c,
        })
        .collect()
}

/// A word as written, and without a joined Arabic "و", "ل", "ب" or "لل".
fn forms(word: &str) -> Vec<String> {
    let w = fold(word);
    let mut out = vec![w.clone()];
    if let Some(rest) = w.strip_prefix("لل") {
        out.push(format!("ال{rest}"));
        out.push(rest.to_owned());
    }
    for p in ['و', 'ل', 'ب'] {
        out.extend(w.strip_prefix(p).filter(|r| r.chars().count() >= 3).map(str::to_owned));
    }
    out
}

/// Common points for `topic`, as many as it asks for; none when it is not
/// clearly about one of the subjects known here.
pub fn common_points(topic: &str, arabic: bool) -> Vec<String> {
    let words: Vec<Vec<String>> = topic
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '\u{064B}'..='\u{0652}'))
        .filter(|w| w.chars().any(char::is_alphabetic))
        .map(forms)
        .collect();
    let names = |s: &Subject, w: &[String]| w.iter().any(|f| s.names.contains(&f.as_str()));
    let hits = |s: &Subject| words.iter().filter(|w| names(s, w)).count();
    let Some(best) = SUBJECTS.iter().map(hits).max().filter(|n| *n > 0) else { return Vec::new() };
    let mut found = SUBJECTS.iter().filter(|s| hits(s) == best);
    let (Some(subject), None) = (found.next(), found.next()) else { return Vec::new() };
    // Another word that matters means a narrower subject than these points
    // are about ("sleep" is known, "sleep training for twins" is not).
    let others = words.iter().filter(|w| !names(subject, w) && !w.iter().any(|f| PLAIN.contains(&f.as_str()))).count();
    if others > 0 {
        return Vec::new();
    }
    (if arabic { &subject.ar } else { &subject.en }).iter().take(wanted(topic)).map(|p| (*p).to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subject_says_how_many() {
        assert_eq!(wanted("3 tips for better sleep"), 3);
        assert_eq!(wanted("٤ نصائح لنوم أفضل"), 4);
        assert_eq!(wanted("coffee"), 3);
        assert_eq!(wanted("100 ways to save"), 3);
    }

    #[test]
    fn a_known_subject_gets_as_many_points_as_it_asks_for() {
        assert_eq!(common_points("3 tips for better sleep", false).len(), 3);
        assert_eq!(common_points("5 ways to save money", false).len(), 5);
        assert_eq!(common_points("3 نصائح لنوم أفضل", true)[1], "أبعد الجوال قبل النوم");
        assert_eq!(common_points("٤ نصائح للدراسة", true).len(), 4);
        assert_eq!(common_points("كيف أحسّن التركيز", true).len(), 3);
        assert!(common_points("coffee", false)[0].contains("beans"));
    }

    #[test]
    fn a_subject_that_is_narrower_unknown_or_two_at_once_gets_none() {
        for t in ["sleep training for twins", "why I love Kuwait", "coffee and money", "our new sofa", "", "قصة جدي في الصيد"] {
            assert!(common_points(t, false).is_empty(), "{t}");
        }
    }

    #[test]
    fn the_points_are_short_and_claim_no_numbers() {
        for p in SUBJECTS.iter().flat_map(|s| s.en.iter().chain(&s.ar)) {
            assert!(p.split_whitespace().count() <= 12 && !p.chars().any(char::is_numeric) && !p.ends_with('.'), "{p}");
        }
        for (i, s) in SUBJECTS.iter().enumerate() {
            for n in s.names {
                assert_eq!(*n, fold(n), "names are matched folded");
                assert!(!SUBJECTS.iter().skip(i + 1).any(|o| o.names.contains(n)), "{n} names two subjects");
            }
        }
        assert!(PLAIN.iter().all(|w| *w == fold(w)));
    }
}
