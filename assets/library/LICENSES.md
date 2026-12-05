# Licences of the Qassa library items

Every item in `assets/library` is listed below with its SPDX licence identifier. The same data is in `manifest.json` (`licence`, `author`, `source`, `attribution`).

## Summary

| What | Licence | Credit needed in videos |
|---|---|---|
| Shapes, text holders, cards, CTAs, intros, outros, transitions and stickers in this folder (drawn for Qassa) | [CC0-1.0](https://creativecommons.org/publicdomain/zero/1.0/) | No |
| Sound effects in `sounds/` (synthesised by `sounds/make-sounds.sh`, no recordings or samples) | [CC0-1.0](https://creativecommons.org/publicdomain/zero/1.0/) | No |
| `sounds/make-sounds.sh`, `manifest.json`, `fonts/fonts.json` | CC0-1.0 | No |
| Fonts named in `fonts/fonts.json` (fetched by the pack build, not stored here) | [OFL-1.1](https://openfontlicense.org) | No; the font's OFL.txt ships beside each font file |

CC0-1.0 means Qassa's contributors give up all copyright in these items, as far as the law allows. Creators may use them in any video, commercial or not, change them, and need not credit anyone. The rest of the Qassa source stays GPL-3.0-or-later; CC0 here only covers the library items and their data.

The fonts stay under the SIL Open Font License 1.1. They can be bundled with Qassa and used in videos freely, but may not be sold on their own, and a changed font may not use the original's Reserved Font Name.

Licences allowed for any future library item (the CI licence gate in the design): `CC0-1.0`, `CC-BY-4.0`, `CC-BY-SA-4.0`, `OFL-1.1`, `Apache-2.0`, `MIT`, `GPL-3.0-or-later`. Anything else is refused. A CC-BY or CC-BY-SA item must fill `attribution` with its credit line.

## Shapes (21)

| id | Name | Arabic | File | Licence | Author / source |
|---|---|---|---|---|---|
| `shape-rounded-box` | Rounded box | مربع بزوايا دائرية | `shapes/rounded-box.svg` | CC0-1.0 | Qassa contributors |
| `shape-rounded-box-outline` | Rounded box outline | إطار بزوايا دائرية | `shapes/rounded-box-outline.svg` | CC0-1.0 | Qassa contributors |
| `shape-pill` | Pill | كبسولة | `shapes/pill.svg` | CC0-1.0 | Qassa contributors |
| `shape-circle` | Circle | دائرة | `shapes/circle.svg` | CC0-1.0 | Qassa contributors |
| `shape-circle-hand` | Hand-drawn circle | دائرة مرسومة باليد | `shapes/circle-hand.svg` | CC0-1.0 | Qassa contributors |
| `shape-underline-hand` | Hand-drawn underline | خط تحت الكلام | `shapes/underline-hand.svg` | CC0-1.0 | Qassa contributors |
| `shape-highlighter` | Highlighter mark | قلم تظليل | `shapes/highlighter.svg` | CC0-1.0 | Qassa contributors |
| `shape-arrow-straight` | Arrow | سهم | `shapes/arrow-straight.svg` | CC0-1.0 | Qassa contributors |
| `shape-arrow-curved` | Curved arrow | سهم منحني | `shapes/arrow-curved.svg` | CC0-1.0 | Qassa contributors |
| `shape-arrow-bold` | Bold arrow | سهم عريض | `shapes/arrow-bold.svg` | CC0-1.0 | Qassa contributors |
| `shape-speech-bubble-round` | Round speech bubble | فقاعة كلام دائرية | `shapes/speech-bubble-round.svg` | CC0-1.0 | Qassa contributors |
| `shape-speech-bubble-box` | Box speech bubble | فقاعة كلام مربعة | `shapes/speech-bubble-box.svg` | CC0-1.0 | Qassa contributors |
| `shape-thought-bubble` | Thought bubble | فقاعة تفكير | `shapes/thought-bubble.svg` | CC0-1.0 | Qassa contributors |
| `shape-shout-bubble` | Shout bubble | فقاعة صراخ | `shapes/shout-bubble.svg` | CC0-1.0 | Qassa contributors |
| `shape-check` | Check mark | علامة صح | `shapes/check.svg` | CC0-1.0 | Qassa contributors |
| `shape-cross` | Cross | علامة خطأ | `shapes/cross.svg` | CC0-1.0 | Qassa contributors |
| `shape-spotlight` | Spotlight | بقعة ضوء | `shapes/spotlight.svg` | CC0-1.0 | Qassa contributors |
| `shape-sparkle` | Sparkle | لمعة | `shapes/sparkle.svg` | CC0-1.0 | Qassa contributors |
| `shape-heart` | Heart | قلب | `shapes/heart.svg` | CC0-1.0 | Qassa contributors |
| `shape-frame-corners` | Focus corners | زوايا تركيز | `shapes/frame-corners.svg` | CC0-1.0 | Qassa contributors |
| `shape-progress-bar` | Progress bar | شريط تقدم | `shapes/progress-bar.svg` | CC0-1.0 | Qassa contributors |

## Text holders (13)

| id | Name | Arabic | File | Licence | Author / source |
|---|---|---|---|---|---|
| `holder-lower-third-bar` | Lower third: name and role | شريط سفلي: الاسم والصفة | `text-holders/lower-third-bar.svg` | CC0-1.0 | Qassa contributors |
| `holder-lower-third-pill` | Lower third: name and handle | شريط سفلي: الاسم والحساب | `text-holders/lower-third-pill.svg` | CC0-1.0 | Qassa contributors |
| `holder-lower-third-split` | Lower third: title and subtitle | شريط سفلي: عنوان وتفاصيل | `text-holders/lower-third-split.svg` | CC0-1.0 | Qassa contributors |
| `holder-quote-frame` | Quote card | بطاقة اقتباس | `text-holders/quote-frame.svg` | CC0-1.0 | Qassa contributors |
| `holder-number-badge-circle` | Number badge | رقم في دائرة | `text-holders/number-badge-circle.svg` | CC0-1.0 | Qassa contributors |
| `holder-number-badge-square` | Step badge | شارة خطوة | `text-holders/number-badge-square.svg` | CC0-1.0 | Qassa contributors |
| `holder-list-123` | 1-2-3 list | قائمة ١-٢-٣ | `text-holders/list-123.svg` | CC0-1.0 | Qassa contributors |
| `holder-did-you-know` | Did you know? | هل تعلم؟ | `text-holders/did-you-know.svg` | CC0-1.0 | Qassa contributors |
| `holder-question-card` | Question card | بطاقة سؤال | `text-holders/question-card.svg` | CC0-1.0 | Qassa contributors |
| `holder-chapter-title` | Chapter title | عنوان فصل | `text-holders/chapter-title.svg` | CC0-1.0 | Qassa contributors |
| `holder-arabic-frame` | Arabic star frame | إطار عربي بنجمة ثمانية | `text-holders/arabic-frame.svg` | CC0-1.0 | Qassa contributors |
| `holder-counter` | Number counter | عدّاد | `text-holders/counter.svg` | CC0-1.0 | Qassa contributors |
| `holder-label-tag` | Label tag | ملصق | `text-holders/label-tag.svg` | CC0-1.0 | Qassa contributors |

## Time and meme cards (11)

| id | Name | Arabic | File | Licence | Author / source |
|---|---|---|---|---|---|
| `card-time-later-sunny` | Time card: sunny cartoon | بطاقة الوقت: كرتون مشمس | `cards/time-later-sunny.svg` | CC0-1.0 | Qassa contributors |
| `card-time-later-documentary` | Time card: documentary | بطاقة الوقت: وثائقي | `cards/time-later-documentary.svg` | CC0-1.0 | Qassa contributors |
| `card-meanwhile-slate` | Meanwhile card: film slate | بطاقة في هذه الأثناء: لوح تصوير | `cards/meanwhile-slate.svg` | CC0-1.0 | Qassa contributors |
| `card-back-to-story-slate` | Back to the story: film slate | نرجع للقصة: لوح تصوير | `cards/back-to-story-slate.svg` | CC0-1.0 | Qassa contributors |
| `card-next-day-typewriter` | The next day: typewriter | في اليوم التالي: آلة كاتبة | `cards/next-day-typewriter.svg` | CC0-1.0 | Qassa contributors |
| `card-plot-twist-vhs` | Plot twist: VHS | مفاجأة: شريط فيديو قديم | `cards/plot-twist-vhs.svg` | CC0-1.0 | Qassa contributors |
| `card-day-n-vhs` | Day counter: VHS | اليوم كذا: شريط فيديو قديم | `cards/day-n-vhs.svg` | CC0-1.0 | Qassa contributors |
| `card-to-be-continued-chalk` | To be continued: chalk | يتبع: سبورة | `cards/to-be-continued-chalk.svg` | CC0-1.0 | Qassa contributors |
| `card-ad-break` | Ad break | فاصل إعلاني | `cards/ad-break.svg` | CC0-1.0 | Qassa contributors |
| `card-expectation-reality` | Expectation vs reality | التوقع والواقع | `cards/expectation-reality.svg` | CC0-1.0 | Qassa contributors |
| `card-before-after` | Before and after | قبل وبعد | `cards/before-after.svg` | CC0-1.0 | Qassa contributors |

## Calls to action (9)

| id | Name | Arabic | File | Licence | Author / source |
|---|---|---|---|---|---|
| `cta-follow` | Follow | تابعني | `ctas/follow.svg` | CC0-1.0 | Qassa contributors |
| `cta-subscribe` | Subscribe | اشترك | `ctas/subscribe.svg` | CC0-1.0 | Qassa contributors |
| `cta-like` | Like | لايك | `ctas/like.svg` | CC0-1.0 | Qassa contributors |
| `cta-link-in-bio` | Link in bio | الرابط في البايو | `ctas/link-in-bio.svg` | CC0-1.0 | Qassa contributors |
| `cta-comment` | Comment | اكتب تعليق | `ctas/comment.svg` | CC0-1.0 | Qassa contributors |
| `cta-save` | Save this | احفظ الفيديو | `ctas/save.svg` | CC0-1.0 | Qassa contributors |
| `cta-share` | Share | شارك | `ctas/share.svg` | CC0-1.0 | Qassa contributors |
| `cta-shop-now` | Shop now | تسوّق الآن | `ctas/shop-now.svg` | CC0-1.0 | Qassa contributors |
| `cta-swipe-up` | Swipe up | اسحب للأعلى | `ctas/swipe-up.svg` | CC0-1.0 | Qassa contributors |

## Intros (4)

| id | Name | Arabic | File | Licence | Author / source |
|---|---|---|---|---|---|
| `intro-name-handle` | Intro: name and handle | مقدمة: الاسم والحساب | `intros/name-handle.json` | CC0-1.0 | Qassa contributors |
| `intro-logo-reveal` | Intro: logo reveal | مقدمة: ظهور الشعار | `intros/logo-reveal.json` | CC0-1.0 | Qassa contributors |
| `intro-glitch-title` | Intro: glitch title | مقدمة: عنوان متقطع | `intros/glitch-title.json` | CC0-1.0 | Qassa contributors |
| `intro-minimal-underline` | Intro: minimal title | مقدمة: عنوان بسيط | `intros/minimal-underline.json` | CC0-1.0 | Qassa contributors |

## Outros (3)

| id | Name | Arabic | File | Licence | Author / source |
|---|---|---|---|---|---|
| `outro-follow-card` | Outro: follow card | خاتمة: بطاقة متابعة | `outros/follow-card.json` | CC0-1.0 | Qassa contributors |
| `outro-subscribe-next` | Outro: subscribe and watch next | خاتمة: اشترك وشاهد التالي | `outros/subscribe-next.json` | CC0-1.0 | Qassa contributors |
| `outro-thanks-minimal` | Outro: thanks, minimal | خاتمة: شكراً، بسيطة | `outros/thanks-minimal.json` | CC0-1.0 | Qassa contributors |

## Meme transitions (9)

| id | Name | Arabic | File | Licence | Author / source |
|---|---|---|---|---|---|
| `transition-zoom-punch` | Zoom punch | زوم سريع | `transitions/zoom-punch.json` | CC0-1.0 | Qassa contributors |
| `transition-whip-pan` | Whip pan | سحبة سريعة | `transitions/whip-pan.json` | CC0-1.0 | Qassa contributors |
| `transition-glitch` | Glitch | تقطيع رقمي | `transitions/glitch.json` | CC0-1.0 | Qassa contributors |
| `transition-flash` | Flash | وميض | `transitions/flash.json` | CC0-1.0 | Qassa contributors |
| `transition-spin` | Spin | دوران | `transitions/spin.json` | CC0-1.0 | Qassa contributors |
| `transition-shake` | Shake | اهتزاز | `transitions/shake.json` | CC0-1.0 | Qassa contributors |
| `transition-ink-wipe` | Ink wipe | مسحة حبر | `transitions/ink-wipe.json` | CC0-1.0 | Qassa contributors |
| `transition-page-turn` | Page turn | قلب صفحة | `transitions/page-turn.json` | CC0-1.0 | Qassa contributors |
| `transition-freeze-scratch` | Freeze frame with record scratch | تجميد مع خدش أسطوانة | `transitions/freeze-scratch.json` | CC0-1.0 | Qassa contributors |

## Stickers (6)

| id | Name | Arabic | File | Licence | Author / source |
|---|---|---|---|---|---|
| `sticker-crescent` | Crescent and star | هلال ونجمة | `stickers/crescent.svg` | CC0-1.0 | Qassa contributors |
| `sticker-palm` | Palm tree | نخلة | `stickers/palm.svg` | CC0-1.0 | Qassa contributors |
| `sticker-finjan` | Coffee cup (finjan) | فنجال قهوة | `stickers/finjan.svg` | CC0-1.0 | Qassa contributors |
| `sticker-dallah` | Coffee pot (dallah) | دلّة | `stickers/dallah.svg` | CC0-1.0 | Qassa contributors |
| `sticker-lantern` | Lantern (fanous) | فانوس | `stickers/lantern.svg` | CC0-1.0 | Qassa contributors |
| `sticker-burst-wow` | Wow burst | انفجار واو | `stickers/burst-wow.svg` | CC0-1.0 | Qassa contributors |

## Sound effects (48)

| id | Name | Arabic | File | Licence | Author / source |
|---|---|---|---|---|---|
| `sound-applause-burst` | Applause-like burst | تصفيق | `sounds/applause-burst.ogg` | CC0-1.0 | Qassa contributors |
| `sound-bass-drop` | Bass drop | نزلة باس | `sounds/bass-drop.ogg` | CC0-1.0 | Qassa contributors |
| `sound-boing` | Cartoon boing | بوينغ كرتوني | `sounds/boing.ogg` | CC0-1.0 | Qassa contributors |
| `sound-boom` | Boom | بوم | `sounds/boom.ogg` | CC0-1.0 | Qassa contributors |
| `sound-camera-shutter` | Camera shutter | صوت كاميرا | `sounds/camera-shutter.ogg` | CC0-1.0 | Qassa contributors |
| `sound-cash-register` | Cash register | صندوق الكاش | `sounds/cash-register.ogg` | CC0-1.0 | Qassa contributors |
| `sound-chime-up` | Rising chime | رنين صاعد | `sounds/chime-up.ogg` | CC0-1.0 | Qassa contributors |
| `sound-click` | Click | نقرة | `sounds/click.ogg` | CC0-1.0 | Qassa contributors |
| `sound-click-soft` | Soft click | نقرة ناعمة | `sounds/click-soft.ogg` | CC0-1.0 | Qassa contributors |
| `sound-coin` | Coin | عملة | `sounds/coin.ogg` | CC0-1.0 | Qassa contributors |
| `sound-crickets` | Crickets | صراصير الليل | `sounds/crickets.ogg` | CC0-1.0 | Qassa contributors |
| `sound-ding` | Ding | دينغ | `sounds/ding.ogg` | CC0-1.0 | Qassa contributors |
| `sound-ding-high` | High ding | جرس عالي | `sounds/ding-high.ogg` | CC0-1.0 | Qassa contributors |
| `sound-downlifter` | Downlifter | هبوط | `sounds/downlifter.ogg` | CC0-1.0 | Qassa contributors |
| `sound-dramatic-sting` | Dramatic sting | لحظة درامية | `sounds/dramatic-sting.ogg` | CC0-1.0 | Qassa contributors |
| `sound-drum-roll` | Drum roll | قرع طبول | `sounds/drum-roll.ogg` | CC0-1.0 | Qassa contributors |
| `sound-error-buzz` | Error buzz | طنين خطأ | `sounds/error-buzz.ogg` | CC0-1.0 | Qassa contributors |
| `sound-glitch` | Glitch | تشويش رقمي | `sounds/glitch.ogg` | CC0-1.0 | Qassa contributors |
| `sound-glitch-short` | Short glitch | تشويش قصير | `sounds/glitch-short.ogg` | CC0-1.0 | Qassa contributors |
| `sound-heartbeat` | Heartbeat | نبض قلب | `sounds/heartbeat.ogg` | CC0-1.0 | Qassa contributors |
| `sound-hit-punch` | Punch hit | لكمة | `sounds/hit-punch.ogg` | CC0-1.0 | Qassa contributors |
| `sound-impact` | Impact | ضربة | `sounds/impact.ogg` | CC0-1.0 | Qassa contributors |
| `sound-laser` | Laser zap | ليزر | `sounds/laser.ogg` | CC0-1.0 | Qassa contributors |
| `sound-notification` | Notification | تنبيه | `sounds/notification.ogg` | CC0-1.0 | Qassa contributors |
| `sound-pop` | Pop | فرقعة | `sounds/pop.ogg` | CC0-1.0 | Qassa contributors |
| `sound-pop-bubble` | Bubble pop | فقاعة | `sounds/pop-bubble.ogg` | CC0-1.0 | Qassa contributors |
| `sound-pop-double` | Double pop | فرقعتين | `sounds/pop-double.ogg` | CC0-1.0 | Qassa contributors |
| `sound-record-scratch` | Record scratch | خدش أسطوانة | `sounds/record-scratch.ogg` | CC0-1.0 | Qassa contributors |
| `sound-riser` | Riser | تصاعد | `sounds/riser.ogg` | CC0-1.0 | Qassa contributors |
| `sound-riser-short` | Short riser | تصاعد قصير | `sounds/riser-short.ogg` | CC0-1.0 | Qassa contributors |
| `sound-slide-down` | Slide whistle down | صفارة نازلة | `sounds/slide-down.ogg` | CC0-1.0 | Qassa contributors |
| `sound-slide-up` | Slide whistle up | صفارة صاعدة | `sounds/slide-up.ogg` | CC0-1.0 | Qassa contributors |
| `sound-sparkle` | Sparkle | لمعان | `sounds/sparkle.ogg` | CC0-1.0 | Qassa contributors |
| `sound-success` | Success | نجاح | `sounds/success.ogg` | CC0-1.0 | Qassa contributors |
| `sound-swish-air` | Air swish | صوت هواء خفيف | `sounds/swish-air.ogg` | CC0-1.0 | Qassa contributors |
| `sound-swoosh-down` | Swoosh down | صوت نازل | `sounds/swoosh-down.ogg` | CC0-1.0 | Qassa contributors |
| `sound-swoosh-up` | Swoosh up | صوت صاعد | `sounds/swoosh-up.ogg` | CC0-1.0 | Qassa contributors |
| `sound-tada` | Ta-da | تادا | `sounds/tada.ogg` | CC0-1.0 | Qassa contributors |
| `sound-thud` | Thud | خبطة | `sounds/thud.ogg` | CC0-1.0 | Qassa contributors |
| `sound-tick` | Tick | تكة | `sounds/tick.ogg` | CC0-1.0 | Qassa contributors |
| `sound-tick-tock` | Tick tock | تك تك | `sounds/tick-tock.ogg` | CC0-1.0 | Qassa contributors |
| `sound-typewriter` | Typewriter | آلة كاتبة | `sounds/typewriter.ogg` | CC0-1.0 | Qassa contributors |
| `sound-typing` | Typing | كتابة على الكيبورد | `sounds/typing.ogg` | CC0-1.0 | Qassa contributors |
| `sound-water-drop` | Water drop | قطرة ماء | `sounds/water-drop.ogg` | CC0-1.0 | Qassa contributors |
| `sound-whoosh-fast` | Fast whoosh | صوت مرور سريع | `sounds/whoosh-fast.ogg` | CC0-1.0 | Qassa contributors |
| `sound-whoosh-long` | Long whoosh | صوت مرور طويل | `sounds/whoosh-long.ogg` | CC0-1.0 | Qassa contributors |
| `sound-whoosh-soft` | Soft whoosh | صوت مرور ناعم | `sounds/whoosh-soft.ogg` | CC0-1.0 | Qassa contributors |
| `sound-wrong-buzzer` | Wrong buzzer | جرس خطأ | `sounds/wrong-buzzer.ogg` | CC0-1.0 | Qassa contributors |

## Fonts (listed, not stored here) (13)

| id | Name | Arabic | File | Licence | Author / source |
|---|---|---|---|---|---|
| `font-cairo` | Cairo | كايرو | `fonts/fonts.json#cairo` | OFL-1.1 | Mohamed Gaber, Accademia di Belle Arti di Urbino, [Gue3bara/Cairo](https://github.com/Gue3bara/Cairo) |
| `font-tajawal` | Tajawal | تجوّل | `fonts/fonts.json#tajawal` | OFL-1.1 | Boutros Fonts, [google/fonts/tree/main/ofl/tajawal](https://github.com/google/fonts/tree/main/ofl/tajawal) |
| `font-ibm-plex-sans-arabic` | IBM Plex Sans Arabic | آي بي إم بلكس عربي | `fonts/fonts.json#ibm-plex-sans-arabic` | OFL-1.1 | IBM Corp., Bold Monday, [IBM/plex](https://github.com/IBM/plex) |
| `font-noto-kufi-arabic` | Noto Kufi Arabic | نوتو كوفي | `fonts/fonts.json#noto-kufi-arabic` | OFL-1.1 | Google, Noto project, [notofonts/arabic](https://github.com/notofonts/arabic) |
| `font-noto-naskh-arabic` | Noto Naskh Arabic | نوتو نسخ | `fonts/fonts.json#noto-naskh-arabic` | OFL-1.1 | Google, Noto project, [notofonts/arabic](https://github.com/notofonts/arabic) |
| `font-amiri` | Amiri | أميري | `fonts/fonts.json#amiri` | OFL-1.1 | Khaled Hosny, [aliftype/amiri](https://github.com/aliftype/amiri) |
| `font-reem-kufi` | Reem Kufi | ريم كوفي | `fonts/fonts.json#reem-kufi` | OFL-1.1 | Khaled Hosny, Santiago Orozco, [aliftype/reem-kufi](https://github.com/aliftype/reem-kufi) |
| `font-almarai` | Almarai | المراعي | `fonts/fonts.json#almarai` | OFL-1.1 | Boutros Fonts, [google/fonts/tree/main/ofl/almarai](https://github.com/google/fonts/tree/main/ofl/almarai) |
| `font-readex-pro` | Readex Pro | ريدكس برو | `fonts/fonts.json#readex-pro` | OFL-1.1 | Thomas Jockin, Nadine Chahine, [ThomasJockin/readexpro](https://github.com/ThomasJockin/readexpro) |
| `font-lalezar` | Lalezar | لاله‌زار | `fonts/fonts.json#lalezar` | OFL-1.1 | Borna Izadpanah, [BornaIz/Lalezar](https://github.com/BornaIz/Lalezar) |
| `font-inter` | Inter | Inter | `fonts/fonts.json#inter` | OFL-1.1 | Rasmus Andersson, [rsms/inter](https://github.com/rsms/inter) |
| `font-bebas-neue` | Bebas Neue | Bebas Neue | `fonts/fonts.json#bebas-neue` | OFL-1.1 | Dharma Type, [dharmatype/Bebas-Neue](https://github.com/dharmatype/Bebas-Neue) |
| `font-anton` | Anton | Anton | `fonts/fonts.json#anton` | OFL-1.1 | Vernon Adams, [googlefonts/AntonFont](https://github.com/googlefonts/AntonFont) |
