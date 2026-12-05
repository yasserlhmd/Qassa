//! Reads a product page into a Product card.
//!
//! The app fetches the user's link (only that link, with a time and size
//! cap) and hands the HTML here. We look in this order and keep the first
//! answer for each field:
//! 1. schema.org Product data in JSON-LD (also inside "@graph" and lists),
//!    with its Offer and AggregateRating;
//! 2. Open Graph and product price tags;
//! 3. the page itself: the h1, the title, the meta description, the bullet
//!    list nearest the product, a price written in a "price" element, and
//!    the largest images.
//!
//! When nothing useful is found (a page built in JavaScript, a "checking
//! your browser" wall) the card comes back empty and the UI asks for pasted
//! text or a screenshot instead.

use crate::card::{Fact, Price, ProductCard, Rating};
use crate::text::{self, clean, cut, find_price, parse_amount};
use crate::Lang;
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use std::sync::LazyLock;

const MAX_BENEFITS: usize = 6;
const MAX_IMAGES: usize = 8;

fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("valid selector")
}

/// Reads a product page. `url` is the page's address, used to make image
/// links absolute and to guess the currency when the page does not say.
pub fn read_page(html: &str, url: Option<&str>) -> ProductCard {
    let doc = Html::parse_document(html);
    let base = url.and_then(|u| url::Url::parse(u).ok());
    let mut card = ProductCard { url: url.map(str::to_owned), ..ProductCard::default() };
    let mut images: Vec<String> = Vec::new();
    let mut currency_hint: Option<String> = None;

    // 1. JSON-LD.
    let blocks: Vec<Value> = doc.select(&sel(r#"script[type*="ld+json"]"#)).filter_map(|s| parse_json_ld(&s.text().collect::<String>())).collect();
    let mut products = Vec::new();
    for v in &blocks {
        find_products(v, &mut products);
    }
    if let Some(p) = products.first() {
        read_product(p, &mut card, &mut images, &mut currency_hint);
    }

    // 2. Open Graph and price tags.
    let meta = |names: &[&str]| -> Option<String> {
        for name in names {
            for attr in ["property", "name", "itemprop"] {
                let s = sel(&format!(r#"meta[{attr}="{name}"]"#));
                if let Some(v) = doc.select(&s).filter_map(|m| m.value().attr("content")).map(clean).find(|v| !v.is_empty()) {
                    return Some(v);
                }
            }
        }
        None
    };
    if card.name.is_none() {
        card.name = meta(&["og:title", "twitter:title"]).map(|t| strip_shop_name(&t, false)).filter(|t| !t.is_empty()).map(Fact::page);
    }
    if card.brand.is_none() {
        card.brand = meta(&["product:brand", "og:brand", "brand"]).map(Fact::page);
    }
    if card.description.is_none() {
        card.description = meta(&["og:description", "twitter:description"]).map(|d| Fact::page(cut(&d, 500)));
    }
    if card.price.is_none() {
        if let Some(amount) = meta(&["product:price:amount", "og:price:amount", "price"]).and_then(|a| parse_amount(&a)) {
            let currency = meta(&["product:price:currency", "og:price:currency", "priceCurrency"]).unwrap_or_default();
            card.price = Some(Price::new(amount, text::currency_code(&currency)));
        }
    }
    for s in ["meta[property=\"og:image\"]", "meta[property=\"og:image:secure_url\"]", "meta[name=\"twitter:image\"]"] {
        images.extend(doc.select(&sel(s)).filter_map(|m| m.value().attr("content")).map(str::to_owned));
    }

    // 3. The page itself.
    let h1 = doc.select(&sel("h1")).map(|e| clean(&e.text().collect::<String>())).find(|t| t.chars().count() >= 2);
    let title = doc.select(&sel("title")).map(|e| clean(&e.text().collect::<String>())).next().unwrap_or_default();
    if card.name.is_none() {
        card.name = h1.clone().or_else(|| Some(strip_shop_name(&title, true)).filter(|t| t.chars().count() >= 2)).map(Fact::page);
    }
    if card.description.is_none() {
        card.description = doc
            .select(&sel(r#"meta[name="description"]"#))
            .filter_map(|m| m.value().attr("content"))
            .map(clean)
            .find(|d| d.chars().count() >= 10)
            .map(|d| Fact::page(cut(&d, 500)));
    }
    if card.description.is_none() {
        card.description = doc
            .select(&sel("p"))
            .filter(|p| !in_site_frame(p))
            .map(|p| clean(&p.text().collect::<String>()))
            .find(|t| t.chars().count() >= 40 && find_price(t).is_none())
            .map(|d| Fact::page(cut(&d, 500)));
    }
    if card.benefits.is_empty() {
        card.benefits = bullets_near_product(&doc);
    }
    if card.benefits.is_empty() {
        if let Some(d) = &card.description {
            card.benefits = bullet_lines(&d.text).into_iter().map(Fact::page).collect();
        }
    }
    if card.price.is_none() {
        card.price = price_in_page(&doc);
    }
    if card.rating.is_none() {
        card.rating = rating_in_page(&doc);
    }
    images.extend(largest_images(&doc));

    // Language: the page's own lang attribute, else the text found.
    card.guess_language();
    if let Some(lang) = doc.select(&sel("html")).next().and_then(|h| h.value().attr("lang")) {
        card.language = if lang.to_lowercase().starts_with("ar") { Lang::Ar } else { card.language };
    }

    let shop_currency = currency_hint.as_deref().map(text::currency_code).filter(|c| !c.is_empty()).or_else(|| guess_currency(&doc, url));
    if let Some(p) = card.price.as_mut() {
        if p.currency.is_empty() {
            p.currency = shop_currency.clone().unwrap_or_default();
        }
    }
    card.currency_hint = card.price.as_ref().map(|p| p.currency.clone()).filter(|c| !c.is_empty()).or(shop_currency).unwrap_or_default();

    // Images: absolute, no duplicates, best first.
    let mut seen = std::collections::HashSet::new();
    card.images = images.iter().filter_map(|i| absolute(i, base.as_ref())).filter(|i| seen.insert(i.clone())).take(MAX_IMAGES).collect();

    // A page with no product data, no h1 and almost no text is a shell
    // built in JavaScript or a bot wall: say so instead of naming the
    // product after the tab title.
    let body_text: String = doc.select(&sel("body")).flat_map(|b| b.text()).collect::<String>();
    let thin = clean(&body_text).chars().count() < 120;
    let structured = !products.is_empty() || meta(&["og:title"]).is_some();
    let shell = !structured && h1.is_none() && thin && card.price.is_none() && card.benefits.is_empty();
    if shell || is_wall(&title) {
        card.name = None;
        card.description = None;
    }
    card
}

/// Reads text the user pasted from a product page: the name is the first
/// line, the price is found in Arabic or English, bullets are lines that
/// start with "-", "•" or "*", and the description is the first long line.
pub fn read_text(pasted: &str) -> ProductCard {
    let lines: Vec<&str> = pasted.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut card = ProductCard { price: find_price(pasted), benefits: bullet_lines(pasted).into_iter().map(Fact::page).collect(), ..ProductCard::default() };
    let plain: Vec<&str> = lines.iter().copied().filter(|l| strip_bullet(l).is_none()).collect();
    let is_price_only = |l: &str| find_price(l).is_some() && l.chars().filter(|c| c.is_alphabetic()).count() < 12;
    if let Some(at) = plain.iter().position(|l| !is_price_only(l)) {
        card.name = Some(Fact::page(cut(plain[at], 120)));
        card.description = plain[at + 1..].iter().find(|l| l.chars().count() >= 30).map(|l| Fact::page(cut(l, 500)));
    }
    card.currency_hint = card.price.as_ref().map(|p| p.currency.clone()).unwrap_or_default();
    card.guess_language();
    card
}

// ---- JSON-LD ----

/// Parses a JSON-LD block, forgiving the usual mistakes: HTML comments,
/// CDATA wrappers and raw line breaks inside strings.
fn parse_json_ld(raw: &str) -> Option<Value> {
    let trimmed = raw.trim().trim_start_matches("<!--").trim_end_matches("-->").trim();
    let trimmed = trimmed.trim_start_matches("//<![CDATA[").trim_end_matches("//]]>").trim();
    serde_json::from_str(trimmed).ok().or_else(|| {
        let flat: String = trimmed.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        serde_json::from_str(&flat).ok()
    })
}

fn has_type(v: &Value, wanted: &[&str]) -> bool {
    let matches = |t: &str| {
        let t = t.rsplit('/').next().unwrap_or(t);
        wanted.contains(&t)
    };
    match v.get("@type") {
        Some(Value::String(t)) => matches(t),
        Some(Value::Array(ts)) => ts.iter().filter_map(Value::as_str).any(matches),
        _ => false,
    }
}

/// Collects every Product object, looking through lists and "@graph".
fn find_products<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    match v {
        Value::Array(items) => items.iter().for_each(|i| find_products(i, out)),
        Value::Object(map) => {
            if has_type(v, &["Product", "ProductGroup", "IndividualProduct", "ProductModel"]) {
                out.push(v);
            } else {
                for key in ["@graph", "mainEntity", "itemListElement", "item"] {
                    if let Some(inner) = map.get(key) {
                        find_products(inner, out);
                    }
                }
            }
        }
        _ => {}
    }
}

fn str_of(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(clean(s)).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        Value::Object(m) => str_of(m.get("name")),
        Value::Array(a) => a.iter().find_map(|x| str_of(Some(x))),
        _ => None,
    }
}

fn num_of(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => parse_amount(s),
        _ => None,
    }
}

fn image_urls(v: Option<&Value>, out: &mut Vec<String>) {
    match v {
        Some(Value::String(s)) => out.push(s.trim().to_owned()),
        Some(Value::Array(a)) => a.iter().for_each(|x| image_urls(Some(x), out)),
        Some(Value::Object(m)) => image_urls(m.get("url").or_else(|| m.get("contentUrl")), out),
        _ => {}
    }
}

/// The price and currency of an offer: a plain Offer, an AggregateOffer
/// (its low price), a price specification, or the first of a list.
fn offer_price(v: Option<&Value>) -> Option<(f64, Option<String>)> {
    match v? {
        Value::Array(a) => a.iter().find_map(|x| offer_price(Some(x))),
        o @ Value::Object(m) => {
            let currency = str_of(m.get("priceCurrency"));
            let amount = num_of(m.get("price")).or_else(|| num_of(m.get("lowPrice"))).filter(|a| *a > 0.0);
            match amount {
                Some(a) => Some((a, currency)),
                None => offer_price(o.get("priceSpecification")).map(|(a, c)| (a, c.or(currency))).or_else(|| offer_price(o.get("offers"))),
            }
        }
        _ => None,
    }
}

fn read_product(p: &Value, card: &mut ProductCard, images: &mut Vec<String>, currency_hint: &mut Option<String>) {
    card.name = str_of(p.get("name")).map(Fact::page);
    card.brand = str_of(p.get("brand")).or_else(|| str_of(p.get("manufacturer"))).map(Fact::page);
    card.description = str_of(p.get("description")).map(|d| Fact::page(cut(&d, 500)));
    image_urls(p.get("image"), images);
    let offer = offer_price(p.get("offers"))
        .or_else(|| p.get("hasVariant").and_then(|v| offer_price(v.as_array().and_then(|a| a.first()).and_then(|f| f.get("offers")))));
    if let Some((amount, currency)) = offer {
        *currency_hint = currency.clone();
        card.price = Some(Price::new(amount, currency.map(|c| text::currency_code(&c)).unwrap_or_default()));
    }
    if let Some(r) = p.get("aggregateRating") {
        if let Some(value) = num_of(r.get("ratingValue")) {
            let count = num_of(r.get("reviewCount")).or_else(|| num_of(r.get("ratingCount"))).map(|c| c as u64);
            card.rating = Some(Rating { value, count });
        }
    }
}

// ---- The page itself ----

/// "Product name | Shop" or "Product name - Shop" becomes "Product name".
/// The plain " - " is only cut in the tab title, where it almost always
/// comes before the shop name.
fn strip_shop_name(title: &str, dash_too: bool) -> String {
    let mut seps = vec![" | ", " – ", " — ", " :: "];
    if dash_too {
        seps.push(" - ");
    }
    let mut end = title.len();
    for sep in seps {
        if let Some(i) = title.find(sep) {
            if i >= 2 {
                end = end.min(i);
            }
        }
    }
    title[..end].trim().to_owned()
}

/// Tab titles of bot walls and error pages.
fn is_wall(title: &str) -> bool {
    let t = title.to_lowercase();
    [
        "just a moment",
        "attention required",
        "access denied",
        "robot check",
        "are you a robot",
        "captcha",
        "page not found",
        "404 not found",
        "error 404",
        "403 forbidden",
    ]
    .iter()
    .any(|w| t.contains(w))
}

fn marks(el: &ElementRef) -> String {
    let v = el.value();
    format!("{} {} {} {}", v.name(), v.attr("class").unwrap_or(""), v.attr("id").unwrap_or(""), v.attr("itemprop").unwrap_or("")).to_lowercase()
}

/// True when the element sits in the site's frame: menus, header, footer.
fn in_site_frame(el: &ElementRef) -> bool {
    std::iter::once(*el).chain(el.ancestors().filter_map(ElementRef::wrap)).any(|a| {
        let m = marks(&a);
        let name = a.value().name();
        matches!(name, "nav" | "header" | "footer" | "aside" | "form" | "select")
            || ["menu", "navbar", "breadcrumb", "footer", "header", "cart", "sidebar", "related", "recommend", "carousel", "similar", "reviews"]
                .iter()
                .any(|w| m.contains(w))
    })
}

fn near_product(el: &ElementRef) -> bool {
    el.ancestors().filter_map(ElementRef::wrap).take(8).any(|a| {
        let m = marks(&a);
        ["product", "description", "desc", "feature", "detail", "benefit", "highlight", "spec", "about", "مميزات", "وصف"].iter().any(|w| m.contains(w))
    })
}

/// The bullet list that best looks like the product's features.
fn bullets_near_product(doc: &Html) -> Vec<Fact> {
    let li = sel("li");
    let a = sel("a");
    let mut best: Option<(i32, Vec<String>)> = None;
    for list in doc.select(&sel("ul, ol")) {
        if in_site_frame(&list) {
            continue;
        }
        let items: Vec<ElementRef> = list.children().filter_map(ElementRef::wrap).filter(|c| li.matches(c)).collect();
        if !(2..=12).contains(&items.len()) {
            continue;
        }
        let links = items.iter().filter(|i| i.select(&a).next().is_some()).count();
        if links * 2 > items.len() {
            continue;
        }
        let texts: Vec<String> =
            items.iter().map(|i| clean(&i.text().collect::<String>())).filter(|t| (3..=220).contains(&t.chars().count()) && !looks_like_chrome(t)).collect();
        if texts.len() < 2 {
            continue;
        }
        let score = if near_product(&list) { 3 } else { 1 } + texts.len().min(5) as i32;
        if best.as_ref().is_none_or(|(s, _)| score > *s) {
            best = Some((score, texts));
        }
    }
    let mut out: Vec<String> = Vec::new();
    for t in best.map(|(_, t)| t).unwrap_or_default() {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out.into_iter().take(MAX_BENEFITS).map(Fact::page).collect()
}

/// Shop buttons and labels, not product facts.
fn looks_like_chrome(t: &str) -> bool {
    let l = t.to_lowercase();
    ["add to cart", "add to bag", "buy now", "sign in", "log in", "checkout", "أضف للسلة", "أضف إلى السلة", "اضافة للسلة", "تسجيل الدخول", "اشتر الآن"]
        .iter()
        .any(|w| l.contains(w))
        || find_price(t).is_some_and(|_| t.chars().filter(|c| c.is_alphabetic()).count() < 6)
}

fn strip_bullet(line: &str) -> Option<&str> {
    let l = line.trim_start();
    for mark in ["- ", "• ", "* ", "· ", "✓ ", "✔ ", "▪ ", "-", "•", "*", "✓", "✔", "▪"] {
        if let Some(rest) = l.strip_prefix(mark) {
            let rest = rest.trim();
            return (!rest.is_empty()).then_some(rest);
        }
    }
    None
}

/// Lines that start with a bullet mark, without the mark.
fn bullet_lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // Bullets glued into one line ("• Light • Strong") count too.
    let spread = text.replace(" • ", "\n• ");
    for line in spread.lines() {
        if let Some(b) = strip_bullet(line) {
            let b = cut(b, 220);
            if !out.contains(&b) {
                out.push(b);
            }
        }
    }
    out.truncate(MAX_BENEFITS);
    out
}

/// A price written in an element whose class or id says "price", skipping
/// old and crossed-out prices.
fn price_in_page(doc: &Html) -> Option<Price> {
    for el in doc.select(&sel(r#"[class*="price"], [id*="price"], [class*="Price"], [id*="Price"], [itemprop="price"]"#)) {
        let m = marks(&el);
        if ["old", "compare", "was", "before", "strike", "regular", "original"].iter().any(|w| m.contains(w)) || in_site_frame(&el) {
            continue;
        }
        if let Some(content) = el.value().attr("content").and_then(parse_amount) {
            return Some(Price::new(content, String::new()));
        }
        let t: String = el.text().collect();
        if let Some(p) = find_price(&t) {
            return Some(p);
        }
    }
    // Last, a short line of text with a price in it ("Price: 65 AED").
    doc.select(&sel("p, span, strong, b, dd, td"))
        .filter(|el| !in_site_frame(el) && el.ancestors().filter_map(ElementRef::wrap).all(|a| !matches!(a.value().name(), "del" | "s" | "strike")))
        .map(|el| clean(&el.text().collect::<String>()))
        .filter(|t| t.chars().count() <= 60)
        .find_map(|t| find_price(&t))
}

static OUT_OF_5: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d(?:[.,]\d)?)\s*(?:out of|of|من)\s*5").unwrap());
static RATING_COUNT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(\d[\d,.]*)\s*(?:global\s+)?(?:ratings?|reviews?|تقييمات|تقييم|مراجعات|مراجعة)").unwrap());

/// A star rating written on the page ("4.6 out of 5", "2,345 ratings").
fn rating_in_page(doc: &Html) -> Option<Rating> {
    let mut value = None;
    let mut count = None;
    for el in doc.select(&sel(r#"[class*="rating"], [id*="rating"], [class*="review"], [id*="review"], [class*="star"], [id*="Review"], [id*="Rating"]"#)) {
        let t = text::normalize_digits(&el.text().collect::<String>());
        if value.is_none() {
            value = OUT_OF_5.captures(&t).and_then(|c| parse_amount(&c[1])).filter(|v| *v <= 5.0);
        }
        if count.is_none() {
            count = RATING_COUNT.captures(&t).and_then(|c| parse_amount(&c[1])).map(|c| c as u64);
        }
    }
    value.map(|value| Rating { value, count })
}

/// Product images on the page, largest first. Logos, icons, tracking pixels
/// and tiny images are skipped.
fn largest_images(doc: &Html) -> Vec<String> {
    let mut found: Vec<(u64, usize, String)> = Vec::new();
    for (i, img) in doc.select(&sel("img")).enumerate() {
        let v = img.value();
        let src = ["data-old-hires", "data-zoom-image", "data-large", "data-src", "src"]
            .iter()
            .filter_map(|a| v.attr(a))
            .map(str::trim)
            .find(|s| !s.is_empty() && !s.starts_with("data:"))
            .map(str::to_owned)
            .or_else(|| v.attr("srcset").or(v.attr("data-srcset")).and_then(largest_in_srcset));
        let Some(src) = src else { continue };
        let lower = format!("{} {} {}", src, v.attr("class").unwrap_or(""), v.attr("alt").unwrap_or("")).to_lowercase();
        if lower.contains(".svg")
            || ["logo", "icon", "sprite", "pixel", "avatar", "badge", "payment", "flag", "spinner", "placeholder"].iter().any(|w| lower.contains(w))
        {
            continue;
        }
        if in_site_frame(&img) && !near_product(&img) {
            continue;
        }
        let w: u64 = v.attr("width").and_then(|x| x.trim_end_matches("px").parse().ok()).unwrap_or(0);
        let h: u64 = v.attr("height").and_then(|x| x.trim_end_matches("px").parse().ok()).unwrap_or(0);
        if (w > 0 && w < 100) || (h > 0 && h < 100) {
            continue;
        }
        let mut area = w * h;
        if area == 0 {
            // No size given: guess from where it sits.
            area = if near_product(&img) || v.attr("id").is_some_and(|id| id.contains("landing") || id.contains("main")) { 400 * 400 } else { 150 * 150 };
        }
        found.push((area, i, src));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.into_iter().map(|(_, _, s)| s).collect()
}

fn largest_in_srcset(srcset: &str) -> Option<String> {
    srcset
        .split(',')
        .filter_map(|part| {
            let mut bits = part.split_whitespace();
            let url = bits.next()?;
            let w = bits.next().and_then(|d| d.trim_end_matches(['w', 'x']).parse::<f64>().ok()).unwrap_or(1.0);
            Some((w, url.to_owned()))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, u)| u)
}

/// An absolute http(s) address, or nothing when it cannot be made one.
fn absolute(src: &str, base: Option<&url::Url>) -> Option<String> {
    let src = src.trim();
    if src.is_empty() || src.starts_with("data:") || src.starts_with("javascript:") {
        return None;
    }
    let joined = match base {
        Some(b) => b.join(src).ok()?,
        None if src.starts_with("//") => url::Url::parse(&format!("https:{src}")).ok()?,
        None => url::Url::parse(src).ok()?,
    };
    matches!(joined.scheme(), "http" | "https").then(|| joined.to_string())
}

/// The shop's currency when the price has none: from the site's country.
fn guess_currency(doc: &Html, url: Option<&str>) -> Option<String> {
    let host = url.and_then(|u| url::Url::parse(u).ok()).and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
    let lang = doc.select(&sel("html")).next().and_then(|h| h.value().attr("lang")).unwrap_or("").to_lowercase();
    let code = if host.ends_with(".sa") || lang.ends_with("-sa") {
        "SAR"
    } else if host.ends_with(".ae") || lang.ends_with("-ae") {
        "AED"
    } else if host.ends_with(".kw") || lang.ends_with("-kw") {
        "KWD"
    } else if host.ends_with(".qa") || lang.ends_with("-qa") {
        "QAR"
    } else if host.ends_with(".bh") || lang.ends_with("-bh") {
        "BHD"
    } else if host.ends_with(".om") || lang.ends_with("-om") {
        "OMR"
    } else {
        return None;
    };
    Some(code.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_ld_with_line_breaks_in_strings() {
        let raw = "{\"@type\":\"Product\",\"name\":\"Mug\",\"description\":\"Line one\nline two\"}";
        let v = parse_json_ld(raw).unwrap();
        assert_eq!(v["name"], "Mug");
    }

    #[test]
    fn shop_name_is_cut_from_titles() {
        assert_eq!(strip_shop_name("Hydro Bottle | Acme", false), "Hydro Bottle");
        assert_eq!(strip_shop_name("Bottle - 750ml", false), "Bottle - 750ml");
        assert_eq!(strip_shop_name("عطر العود - متجر الورد", true), "عطر العود");
    }

    #[test]
    fn srcset_and_absolute_links() {
        assert_eq!(largest_in_srcset("a.jpg 300w, b.jpg 1200w, c.jpg 600w").as_deref(), Some("b.jpg"));
        let base = url::Url::parse("https://shop.example/products/mug").unwrap();
        assert_eq!(absolute("/img/a.jpg", Some(&base)).as_deref(), Some("https://shop.example/img/a.jpg"));
        assert_eq!(absolute("//cdn.example/a.jpg", None).as_deref(), Some("https://cdn.example/a.jpg"));
        assert_eq!(absolute("img/a.jpg", None), None);
    }

    #[test]
    fn pasted_text_in_english() {
        let c = read_text("Hydro Bottle 750ml\nPrice: $24.99\nKeeps your water cold all day long, at home or at work.\n- Keeps drinks cold for 24 hours\n• Leak-proof lid\n* Fits car cup holders\n");
        assert_eq!(c.name.unwrap().text, "Hydro Bottle 750ml");
        let p = c.price.unwrap();
        assert_eq!((p.amount, p.currency.as_str()), (24.99, "USD"));
        assert_eq!(c.benefits.len(), 3);
        assert_eq!(c.benefits[1].text, "Leak-proof lid");
        assert!(c.description.unwrap().text.starts_with("Keeps your water cold"));
        assert_eq!(c.language, Lang::En);
    }

    #[test]
    fn pasted_text_in_arabic() {
        let c = read_text("١٤٩ ر.س\nعطر العود الملكي\nعطر شرقي فاخر يدوم معك طول اليوم، مناسب للمناسبات والدوام.\n- ثبات عالي\n• تغليف هدية مجاني\n");
        assert_eq!(c.name.unwrap().text, "عطر العود الملكي");
        let p = c.price.unwrap();
        assert_eq!((p.amount, p.currency.as_str()), (149.0, "SAR"));
        assert_eq!(c.benefits.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(), vec!["ثبات عالي", "تغليف هدية مجاني"]);
        assert_eq!(c.language, Lang::Ar);
        assert!(read_text("   \n  ").empty());
    }
}
