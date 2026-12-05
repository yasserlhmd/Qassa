//! The page reader on saved shop pages, written to look like what Shopify,
//! Salla, Zid and Amazon send, plus pages with no product data at all.

use qassa_ads::{read_page, Lang, ProductCard, Source};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn benefits(card: &ProductCard) -> Vec<&str> {
    card.benefits.iter().map(|b| b.text.as_str()).collect()
}

#[test]
fn shopify_json_ld() {
    let c = read_page(&fixture("shopify.html"), Some("https://acme-outdoors.example/products/hydro-bottle"));
    assert!(!c.empty());
    let name = c.name.as_ref().unwrap();
    assert_eq!(name.text, "Hydro Bottle 750ml");
    assert_eq!((name.source, name.confirmed), (Source::Page, false));
    assert_eq!(c.brand.as_ref().unwrap().text, "Acme");
    let p = c.price.as_ref().unwrap();
    assert_eq!((p.amount, p.currency.as_str()), (129.0, "USD"));
    let r = c.rating.as_ref().unwrap();
    assert_eq!((r.value, r.count), (4.8, Some(312)));
    assert_eq!(c.description.as_ref().unwrap().text, "Double-wall steel keeps drinks cold for 24 hours. Leak-proof lid & powder coat.");
    assert_eq!(benefits(&c), vec!["Keeps drinks cold for 24 hours", "Leak-proof lid", "Fits most car cup holders"]);
    assert_eq!(c.images[0], "https://acme-outdoors.example/cdn/shop/files/bottle-front.jpg");
    assert_eq!(c.images[1], "https://acme-outdoors.example/cdn/shop/files/bottle-side.jpg");
    assert!(c.images.iter().all(|i| i.starts_with("http") && !i.contains("logo")));
    assert_eq!(c.language, Lang::En);
    assert_eq!(c.url.as_deref(), Some("https://acme-outdoors.example/products/hydro-bottle"));
}

#[test]
fn salla_open_graph_in_arabic() {
    let c = read_page(&fixture("salla.html"), Some("https://alward.salla.sa/p/oud"));
    assert_eq!(c.name.as_ref().unwrap().text, "عطر العود الملكي");
    assert_eq!(c.brand.as_ref().unwrap().text, "الورد");
    let p = c.price.as_ref().unwrap();
    assert_eq!((p.amount, p.currency.as_str()), (149.0, "SAR"));
    assert_eq!(benefits(&c), vec!["ثبات يدوم ١٢ ساعة", "تغليف هدية مجاني", "حجم ١٠٠ مل"]);
    assert!(c.description.as_ref().unwrap().text.starts_with("عطر شرقي فاخر"));
    assert_eq!(c.images, vec!["https://cdn.salla.sa/abc/oud-main.jpg", "https://alward.salla.sa/abc/oud-gallery-2.jpg"]);
    assert_eq!(c.language, Lang::Ar);
    assert_eq!(c.currency_hint, "SAR");
    assert_eq!(p.source, qassa_ads::Source::Page);
}

#[test]
fn the_shops_currency_is_kept_for_a_typed_price() {
    // A shop in the Emirates whose page shows no price: a typed number
    // takes the dirham, not a riyal guessed from the Arabic.
    let html = r#"<html lang="ar-AE"><head><meta property="og:title" content="عطر"></head><body><h1>عطر</h1></body></html>"#;
    let mut c = read_page(html, Some("https://shop.example/p/1"));
    assert!(c.price.is_none());
    assert_eq!(c.currency_hint, "AED");
    let mut brief = qassa_ads::AdBrief::default();
    qassa_ads::answer(&mut brief, &mut c, "price", "٢٥٠");
    let p = c.price.as_ref().unwrap();
    assert_eq!((p.amount, p.currency.as_str(), p.source), (250.0, "AED", qassa_ads::Source::User));
}

#[test]
fn zid_list_of_json_ld_and_arabic_price_text() {
    let c = read_page(&fixture("zid.html"), Some("https://nakhla.zid.store/products/sukkari"));
    assert_eq!(c.name.as_ref().unwrap().text, "تمر سكري فاخر");
    let p = c.price.as_ref().unwrap();
    assert_eq!((p.amount, p.currency.as_str()), (85.5, "SAR"));
    assert_eq!(benefits(&c), vec!["من مزارع القصيم", "علبة ١ كيلو", "مناسب للضيافة والهدايا"]);
    assert_eq!(c.description.as_ref().unwrap().text, "تمر سكري من القصيم، معبأ في علبة فاخرة.");
    assert_eq!(c.images[0], "https://media.zid.store/nakhla/sukkari-box.jpg");
    assert!(c.images.contains(&"https://media.zid.store/nakhla/sukkari-open.jpg".to_owned()));
    assert!(!c.images.iter().any(|i| i.contains("logo")));
    assert_eq!(c.language, Lang::Ar);
}

#[test]
fn amazon_like_page_without_json_ld() {
    let c = read_page(&fixture("amazon.html"), Some("https://www.amazon.example/dp/B0TEST"));
    assert_eq!(c.name.as_ref().unwrap().text, "SoundPods Wireless Earbuds, 30H Playtime");
    let p = c.price.as_ref().unwrap();
    assert_eq!((p.amount, p.currency.as_str()), (24.99, "USD"));
    assert_eq!(benefits(&c).len(), 4);
    assert_eq!(benefits(&c)[0], "30 hours of playtime with the charging case");
    let r = c.rating.as_ref().unwrap();
    assert_eq!((r.value, r.count), (4.4, Some(2345)));
    assert_eq!(c.images[0], "https://m.media-amazon.example/images/I/71large.jpg");
    assert_eq!(c.short_name().as_deref(), Some("SoundPods Wireless Earbuds"));
}

#[test]
fn page_with_no_structured_data() {
    let c = read_page(&fixture("plain.html"), Some("https://noor.example/shop/mug"));
    assert_eq!(c.name.as_ref().unwrap().text, "Handmade Clay Mug");
    let p = c.price.as_ref().unwrap();
    assert_eq!((p.amount, p.currency.as_str()), (65.0, "AED"));
    assert_eq!(benefits(&c), vec!["Holds 350 ml", "Dishwasher safe glaze", "Every mug is a little different"]);
    assert_eq!(c.description.as_ref().unwrap().text, "Each mug is shaped and glazed by hand in our studio in Dubai.");
    assert_eq!(c.images, vec!["https://noor.example/shop/images/mug-big.jpg"]);
    // Without the page address, relative images can't be used.
    assert!(read_page(&fixture("plain.html"), None).images.is_empty());
}

#[test]
fn json_ld_graph_with_aggregate_offer() {
    let c = read_page(&fixture("graph.html"), Some("https://beans.example/p/cardamom"));
    assert_eq!(c.name.as_ref().unwrap().text, "Cardamom Coffee Blend");
    assert_eq!(c.brand.as_ref().unwrap().text, "Beans");
    let p = c.price.as_ref().unwrap();
    assert_eq!((p.amount, p.currency.as_str()), (4.5, "KWD"));
    let r = c.rating.as_ref().unwrap();
    assert_eq!((r.value, r.count), (4.6, Some(58)));
    assert_eq!(c.images, vec!["https://beans.example/img/cardamom.jpg"]);
}

#[test]
fn javascript_shell_and_bot_wall_come_back_empty() {
    let shell = read_page(&fixture("shell.html"), Some("https://alward.salla.sa/p/oud"));
    assert!(shell.empty(), "{shell:?}");
    let wall = read_page(&fixture("wall.html"), Some("https://shop.example/p/1"));
    assert!(wall.empty(), "{wall:?}");
    assert!(read_page("", None).empty());
    assert!(read_page("<html><body>", None).empty());
}

#[test]
fn card_round_trips_as_camel_case_json() {
    let c = read_page(&fixture("salla.html"), Some("https://alward.salla.sa/p/oud"));
    let json = serde_json::to_string(&c).unwrap();
    assert!(json.contains("\"language\":\"ar\"") && json.contains("\"source\":\"page\"") && json.contains("\"confirmed\":false"), "{json}");
    let back: ProductCard = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);
}
