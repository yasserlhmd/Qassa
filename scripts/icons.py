#!/usr/bin/env python3
"""Builds the moving icons built into Qassa from Tabler Icons (MIT).

    python3 scripts/icons.py <path to the unpacked @tabler/icons package>

Writes the curated SVGs to crates/qassa-engine/assets/icons (with Tabler's
licence), the engine's list (crates/qassa-engine/src/icon_list.rs) and the
interface's list with search words in English and Arabic
(apps/desktop/src/iconSet.ts). Only the icons named below are taken.
"""
import json
import re
import sys
from pathlib import Path

# name: Arabic words to find it by (English words come from Tabler's tags).
ICONS = {
    "arrow-right": "سهم يمين التالي", "arrow-left": "سهم يسار السابق", "arrow-up": "سهم فوق أعلى زيادة",
    "arrow-down": "سهم تحت أسفل نقص", "arrow-big-right": "سهم كبير", "check": "صح تم صحيح",
    "x": "خطأ غلط لا إلغاء", "heart": "قلب حب", "star": "نجمة نجم أفضل تقييم",
    "currency-dollar": "دولار عملة سعر فلوس", "chart-bar": "رسم أعمدة إحصاء أرقام", "chart-line": "رسم خط نمو أرقام",
    "chart-pie": "دائرة نسبة حصة أرقام", "chart-donut": "دائرة حلقة نسبة", "chart-arrows-vertical": "مقارنة أرقام",
    "chart-histogram": "توزيع أعمدة", "chart-candle": "أسهم سوق تداول", "chart-area": "مساحة رسم نمو",
    "users": "ناس جمهور فريق مستخدمين", "user": "شخص مستخدم حساب", "user-plus": "متابع جديد إضافة شخص",
    "users-group": "مجموعة فريق مجتمع", "friends": "أصدقاء صديق", "home": "بيت منزل رئيسية",
    "home-2": "بيت منزل سكن", "phone": "هاتف اتصال جوال", "mail": "بريد رسالة إيميل",
    "calendar": "تقويم تاريخ موعد يوم", "calendar-time": "موعد وقت جدول", "clock": "ساعة وقت",
    "alarm": "منبه تنبيه صباح", "hourglass": "ساعة رملية انتظار وقت", "hourglass-high": "انتظار بداية",
    "stopwatch": "مؤقت سرعة وقت", "map-pin": "موقع مكان خريطة", "map": "خريطة طريق",
    "compass": "بوصلة اتجاه", "route": "طريق مسار رحلة", "world": "عالم أرض دولي",
    "shopping-cart": "سلة شراء تسوق متجر", "shopping-bag": "كيس تسوق شراء", "gift": "هدية عيد مفاجأة",
    "bulb": "فكرة لمبة نصيحة", "rocket": "صاروخ إطلاق سريع انطلاق", "trophy": "كأس فوز بطولة",
    "target": "هدف تركيز", "shield-check": "أمان حماية موثوق", "lock": "قفل خصوصية أمان",
    "settings": "إعدادات ضبط", "tool": "أداة إصلاح", "tools": "أدوات صيانة", "hammer": "مطرقة بناء",
    "search": "بحث ابحث", "camera": "كاميرا تصوير صورة", "photo": "صورة", "video": "فيديو تصوير",
    "movie": "فيلم سينما", "microphone": "مايك صوت تسجيل بودكاست", "headphones": "سماعة استماع",
    "music": "موسيقى أغنية", "speakerphone": "إعلان مكبر صوت", "news": "خبر أخبار جريدة",
    "book": "كتاب قراءة", "school": "مدرسة تعليم دراسة تخرج", "presentation": "عرض شرح محاضرة",
    "briefcase": "عمل وظيفة شنطة", "briefcase-2": "عمل مكتب", "building": "مبنى شركة",
    "building-store": "متجر محل", "building-bank": "بنك مصرف", "building-hospital": "مستشفى",
    "building-mosque": "مسجد صلاة", "moon-stars": "ليل هلال رمضان عيد", "car": "سيارة",
    "car-suv": "سيارة جيب", "plane": "طائرة سفر رحلة", "truck": "شاحنة توصيل شحن",
    "bike": "دراجة", "gas-station": "بنزين وقود محطة", "coffee": "قهوة صباح", "cup": "كوب شاي",
    "pizza": "بيتزا أكل", "apple": "تفاحة صحة فاكهة", "salad": "سلطة أكل صحي", "cake": "كيك حلا عيد ميلاد",
    "ice-cream": "آيس كريم حلا", "glass-full": "كأس عصير ماء", "leaf": "ورقة طبيعة", "plant": "نبات زرع",
    "tree": "شجرة طبيعة", "sun": "شمس صيف نهار", "sunrise": "شروق صباح", "moon": "قمر ليل",
    "cloud": "سحابة غيم", "umbrella": "مظلة مطر", "snowflake": "ثلج برد شتاء", "mountain": "جبل",
    "beach": "شاطئ بحر", "temperature": "حرارة طقس", "droplet": "قطرة ماء", "flame": "نار حار",
    "bolt": "برق كهرباء سريع طاقة", "battery-charging": "بطارية شحن", "plug": "قابس كهرباء",
    "recycle": "تدوير بيئة", "wifi": "واي فاي إنترنت", "device-mobile": "جوال هاتف",
    "device-laptop": "لابتوب حاسوب", "code": "برمجة كود", "cpu": "معالج تقنية", "robot": "روبوت ذكاء آلي",
    "brain": "عقل دماغ تفكير", "database": "بيانات قاعدة", "language": "لغة ترجمة",
    "message": "رسالة دردشة تعليق", "brand-whatsapp": "واتساب رسالة", "thumb-up": "إعجاب لايك موافق",
    "thumb-down": "عدم إعجاب سيء", "mood-smile": "ابتسامة سعيد", "mood-sad": "حزين زعلان",
    "eye": "عين شاهد انظر", "ear": "أذن اسمع", "hand-click": "اضغط نقرة", "hand-stop": "توقف قف",
    "point": "نقطة", "heart-handshake": "شراكة ثقة تعاون", "alert-triangle": "تحذير انتبه خطر",
    "info-circle": "معلومة", "help": "مساعدة سؤال", "question-mark": "سؤال استفهام",
    "exclamation-mark": "مهم تعجب", "player-play": "تشغيل ابدأ", "download": "تحميل تنزيل",
    "upload": "رفع", "share": "مشاركة شارك", "link": "رابط", "tag": "سعر ملصق", "discount": "خصم تخفيض عرض",
    "receipt": "فاتورة إيصال", "credit-card": "بطاقة دفع", "cash": "نقد كاش فلوس", "cash-banknote": "ورقة نقدية مال",
    "coin": "عملة معدنية", "wallet": "محفظة مال", "report-money": "تقرير مالي أرباح", "package": "طرد شحنة صندوق",
    "brush": "فرشاة رسم", "palette": "ألوان رسم فن", "pencil": "قلم كتابة تعديل", "scissors": "مقص قص",
    "award": "جائزة تكريم", "crown": "تاج ملك أفضل", "medal": "ميدالية", "medal-2": "ميدالية فوز",
    "flag": "علم هدف", "bell": "جرس تنبيه اشتراك", "bookmark": "حفظ علامة", "trending-up": "صعود نمو زيادة ارتفاع",
    "trending-down": "هبوط نزول انخفاض", "percentage": "نسبة مئوية بالمئة", "calculator": "حاسبة حساب",
    "gauge": "عداد سرعة أداء", "stethoscope": "طبيب صحة", "heartbeat": "نبض قلب صحة", "pill": "دواء حبة",
    "first-aid-kit": "إسعافات أولية", "ambulance": "إسعاف طوارئ", "vaccine": "لقاح تطعيم", "mask": "كمام",
    "virus": "فيروس مرض", "dental": "أسنان", "run": "جري ركض رياضة", "swimming": "سباحة",
    "ball-football": "كرة قدم", "barbell": "حديد نادي تمرين", "yoga": "يوغا تأمل", "stretching": "إطالة تمرين",
    "paw": "حيوان أليف قطة كلب", "fish": "سمك", "baby-carriage": "طفل مولود", "sparkles": "لمعان جديد سحر",
    "confetti": "احتفال مبروك", "clipboard-check": "قائمة مهام تم", "list-check": "قائمة خطوات",
    "checklist": "قائمة تحقق", "circle-check": "تم صح دائرة", "circle-x": "خطأ دائرة", "square-check": "مربع صح",
    "plus": "زائد إضافة", "minus": "ناقص", "equal": "يساوي", "quote": "اقتباس قول", "rotate": "تدوير",
    "refresh": "تحديث إعادة", "bed": "سرير نوم فندق", "shirt": "قميص ملابس", "shoe": "حذاء",
}

SKIP_PATH = re.compile(r'\s*<path stroke="none" d="M0 0h24v24H0z" fill="none"\s*/>\s*')


def body(svg: str) -> str:
    """The drawing inside the <svg>, without Tabler's invisible frame."""
    inner = svg[svg.index(">", svg.index("<svg")) + 1 : svg.rindex("</svg>")]
    inner = SKIP_PATH.sub("", inner)
    return re.sub(r"\s+", " ", inner).replace("> <", "><").strip()


def main(pkg: Path) -> None:
    root = Path(__file__).resolve().parent.parent
    meta = json.loads((pkg / "icons.json").read_text())
    out = root / "crates/qassa-engine/assets/icons"
    out.mkdir(parents=True, exist_ok=True)
    for old in out.glob("*.svg"):
        old.unlink()
    (out / "LICENSE").write_text((pkg / "LICENSE").read_text())
    rows = []
    for name, ar in ICONS.items():
        inner = body((pkg / "icons/outline" / f"{name}.svg").read_text())
        svg = (
            '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" '
            'stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">' + inner + "</svg>\n"
        )
        (out / f"{name}.svg").write_text(svg)
        tags = [name.replace("-", " ")] + [str(t) for t in meta.get(name, {}).get("tags", [])][:8]
        words = list(dict.fromkeys(w.lower() for w in tags + ar.split()))
        rows.append((name, words, inner))
    rs = ["// Generated by scripts/icons.py from Tabler Icons (MIT, see assets/icons/LICENSE).",
          "pub(crate) const ICONS: &[(&str, &str)] = &["]
    rs += [f'    ("{n}", include_str!("../assets/icons/{n}.svg")),' for n, _, _ in rows]
    rs.append("];\n")
    (root / "crates/qassa-engine/src/icon_list.rs").write_text("\n".join(rs))
    ts = ["// Generated by scripts/icons.py: the moving icons built into Qassa, from",
          "// Tabler Icons (MIT, Paweł Kuna), with words to find them by in English and Arabic.",
          "/** One icon: its name, the words that find it, and its drawing (24 by 24, lines in currentColor). */",
          "export interface IconDef { name: string; words: string[]; body: string }",
          "export const ICON_SET: IconDef[] = ["]
    ts += [f"  {{ name: {json.dumps(n)}, words: {json.dumps(w, ensure_ascii=False)}, body: {json.dumps(b)} }}," for n, w, b in rows]
    ts.append("];\n")
    (root / "apps/desktop/src/iconSet.ts").write_text("\n".join(ts))
    print(f"{len(rows)} icons")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
