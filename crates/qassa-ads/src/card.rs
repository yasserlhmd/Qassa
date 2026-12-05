//! The Product card: what Qassa knows about the product, each fact marked
//! with where it came from, so every claim in an ad can be traced.

use crate::text;
use crate::Lang;
use serde::{Deserialize, Serialize};

/// Where a fact came from. The UI shows it as "from the page", "from the
/// photo" or "you said".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    #[default]
    Page,
    Photo,
    User,
}

/// One thing we know, with its source. Facts read from a page or a photo
/// start unconfirmed; what the user types is confirmed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fact {
    pub text: String,
    pub source: Source,
    #[serde(default)]
    pub confirmed: bool,
}

impl Fact {
    pub fn page(text: impl Into<String>) -> Fact {
        Fact { text: text.into(), source: Source::Page, confirmed: false }
    }
    pub fn photo(text: impl Into<String>) -> Fact {
        Fact { text: text.into(), source: Source::Photo, confirmed: false }
    }
    pub fn user(text: impl Into<String>) -> Fact {
        Fact { text: text.into(), source: Source::User, confirmed: true }
    }

    /// Whether an ad may say it. Page facts are traced to the page the
    /// person gave us and what they typed is theirs, so both may be used.
    /// What the vision model thinks a photo shows is only a guess until the
    /// person taps "True" (or rewrites it), so an unconfirmed photo fact
    /// never reaches a script, a caption or the Ad check's known numbers.
    pub fn usable(&self) -> bool {
        self.source != Source::Photo || self.confirmed
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    pub amount: f64,
    /// An ISO code such as "SAR", "AED", "KWD" or "USD"; empty when the
    /// page did not say.
    pub currency: String,
    /// Where it came from: the page, or the person (typed or edited).
    #[serde(default)]
    pub source: Source,
}

impl Price {
    /// A price read from a page.
    pub fn new(amount: f64, currency: String) -> Price {
        Price { amount, currency, source: Source::Page }
    }

    /// "149" or "24.99": no ".00" on whole amounts.
    pub fn amount_text(&self) -> String {
        if (self.amount - self.amount.round()).abs() < 0.005 {
            format!("{}", self.amount.round() as i64)
        } else if (self.amount * 100.0 - (self.amount * 100.0).round()).abs() < 1e-6 {
            format!("{:.2}", self.amount)
        } else {
            format!("{:.3}", self.amount)
        }
    }

    /// The price as people say it: "149 ريال", "SAR 149", "$24.99".
    pub fn display(&self, lang: Lang) -> String {
        let n = self.amount_text();
        match lang {
            Lang::Ar => {
                let unit = match self.currency.as_str() {
                    "SAR" => "ريال",
                    "AED" => "درهم",
                    "KWD" | "BHD" => "دينار",
                    "QAR" | "OMR" => "ريال",
                    "USD" => "دولار",
                    "EUR" => "يورو",
                    "GBP" => "جنيه",
                    other => other,
                };
                format!("{n} {unit}").trim().to_owned()
            }
            Lang::En => match self.currency.as_str() {
                "USD" => format!("${n}"),
                "EUR" => format!("€{n}"),
                "GBP" => format!("£{n}"),
                "" => n,
                other => format!("{other} {n}"),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rating {
    /// Usually out of 5.
    pub value: f64,
    /// How many ratings or reviews, when the page says.
    pub count: Option<u64>,
}

/// Everything known about the product.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductCard {
    pub name: Option<Fact>,
    pub brand: Option<Fact>,
    pub price: Option<Price>,
    pub description: Option<Fact>,
    /// Bullet points: features and benefits, as written.
    #[serde(default)]
    pub benefits: Vec<Fact>,
    /// The page's product image addresses, best first (never local files:
    /// photos the person adds stay on their computer and off the card).
    #[serde(default)]
    pub images: Vec<String>,
    pub rating: Option<Rating>,
    /// The language the page or text is written in.
    #[serde(default)]
    pub language: Lang,
    pub url: Option<String>,
    /// The shop's currency as the page shows it (its price, or its
    /// country), for a price the person types without one. Empty when
    /// unknown: then a typed number stays without a currency.
    #[serde(default)]
    pub currency_hint: String,
}

impl ProductCard {
    /// Nothing useful was found: the UI asks for pasted text or a screenshot.
    pub fn empty(&self) -> bool {
        self.name.is_none() && self.price.is_none() && self.description.is_none() && self.benefits.is_empty()
    }

    pub fn set_name(&mut self, text: &str) {
        self.name = user_fact(text);
    }
    pub fn set_brand(&mut self, text: &str) {
        self.brand = user_fact(text);
    }
    pub fn set_description(&mut self, text: &str) {
        self.description = user_fact(text);
    }
    pub fn set_price(&mut self, amount: f64, currency: &str) {
        self.price = Some(Price { amount, currency: currency.trim().to_uppercase(), source: Source::User });
    }
    /// Adds a benefit the user typed (ignored when empty or already there).
    pub fn add_benefit(&mut self, text: &str) {
        let text = text.trim();
        if !text.is_empty() && !self.benefits.iter().any(|b| b.text == text) {
            self.benefits.push(Fact::user(text));
        }
    }
    /// Replaces benefit `index` with what the user typed; empty removes it.
    pub fn edit_benefit(&mut self, index: usize, text: &str) {
        if index >= self.benefits.len() {
            return self.add_benefit(text);
        }
        match user_fact(text) {
            Some(f) => self.benefits[index] = f,
            None => {
                self.benefits.remove(index);
            }
        }
    }
    /// The user looked at the card and said it is right.
    pub fn confirm_all(&mut self) {
        for f in self.facts_mut() {
            f.confirmed = true;
        }
    }

    /// The product's name as said in an ad: the part before " - ", " | " or
    /// a bracket, at most six words.
    /// An unconfirmed name read from a photo is not used.
    pub fn short_name(&self) -> Option<String> {
        let name = self.name.as_ref().filter(|n| n.usable())?.text.trim();
        let mut cut_at = name.len();
        for sep in [" | ", " - ", " – ", " — ", " (", "(", "، ", ", "] {
            if let Some(i) = name.find(sep) {
                if i >= 3 {
                    cut_at = cut_at.min(i);
                }
            }
        }
        let short: Vec<&str> = name[..cut_at].split_whitespace().take(6).collect();
        (!short.is_empty()).then(|| short.join(" "))
    }

    /// All usable fact texts, plus the price and rating written out: what a
    /// number in a script has to be found in.
    pub fn fact_texts(&self) -> Vec<String> {
        let mut out: Vec<String> = self.usable_facts().map(|f| f.text.clone()).collect();
        if let Some(p) = &self.price {
            out.push(p.amount_text());
        }
        if let Some(r) = &self.rating {
            out.push(format!("{}", r.value));
            if let Some(c) = r.count {
                out.push(c.to_string());
            }
        }
        out
    }

    pub(crate) fn facts(&self) -> impl Iterator<Item = &Fact> {
        self.name.iter().chain(&self.brand).chain(&self.description).chain(&self.benefits)
    }

    /// The facts an ad may use (see [`Fact::usable`]).
    pub fn usable_facts(&self) -> impl Iterator<Item = &Fact> {
        self.facts().filter(|f| f.usable())
    }

    /// The benefits an ad may use, in order.
    pub fn usable_benefits(&self) -> impl Iterator<Item = &Fact> {
        self.benefits.iter().filter(|f| f.usable())
    }

    /// Takes the price off the card (it was wrong or out of date).
    pub fn remove_price(&mut self) {
        self.price = None;
    }

    fn facts_mut(&mut self) -> impl Iterator<Item = &mut Fact> {
        self.name.iter_mut().chain(&mut self.brand).chain(&mut self.description).chain(&mut self.benefits)
    }

    /// Sets the language from the text found.
    pub(crate) fn guess_language(&mut self) {
        let all: String = self.facts().map(|f| f.text.as_str()).collect::<Vec<_>>().join(" ");
        self.language = text::detect_lang(&all);
    }
}

fn user_fact(text: &str) -> Option<Fact> {
    let t = text.trim();
    (!t.is_empty()).then(|| Fact::user(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_facts_are_confirmed() {
        let mut c = ProductCard::default();
        assert!(c.empty());
        c.set_name("  Travel cube set ");
        let n = c.name.as_ref().unwrap();
        assert_eq!((n.text.as_str(), n.source, n.confirmed), ("Travel cube set", Source::User, true));
        c.benefits.push(Fact::page("Water resistant"));
        c.add_benefit("Fits carry-on bags");
        c.add_benefit("Fits carry-on bags");
        assert_eq!(c.benefits.len(), 2);
        c.edit_benefit(0, "");
        assert_eq!(c.benefits[0].text, "Fits carry-on bags");
        assert!(!c.empty());
        c.benefits.push(Fact::page("Light"));
        c.confirm_all();
        assert!(c.benefits.iter().all(|b| b.confirmed));
    }

    #[test]
    fn photo_facts_need_confirming_but_page_facts_do_not() {
        let mut c = ProductCard {
            name: Some(Fact::photo("a steel bottle")),
            benefits: vec![Fact::page("Cold for 24 hours"), Fact::photo("KEEP COLD 48H")],
            ..ProductCard::default()
        };
        assert_eq!(c.short_name(), None, "an unconfirmed photo name is not said");
        assert_eq!(c.usable_benefits().map(|b| b.text.as_str()).collect::<Vec<_>>(), vec!["Cold for 24 hours"]);
        assert!(c.fact_texts().iter().all(|t| !t.contains("48")));
        c.confirm_all();
        assert_eq!(c.short_name().as_deref(), Some("a steel bottle"));
        assert!(c.fact_texts().iter().any(|t| t.contains("48")));
        c.set_price(12.0, "kwd");
        assert_eq!(c.price.as_ref().map(|p| (p.currency.as_str(), p.source)), Some(("KWD", Source::User)));
        c.remove_price();
        assert!(c.price.is_none());
    }

    #[test]
    fn short_names_and_prices() {
        let mut c = ProductCard { name: Some(Fact::page("Hydro Bottle 750ml - Matte Black | Acme Store")), ..ProductCard::default() };
        assert_eq!(c.short_name().as_deref(), Some("Hydro Bottle 750ml"));
        c.name = Some(Fact::page("عطر العود الملكي (100 مل)"));
        assert_eq!(c.short_name().as_deref(), Some("عطر العود الملكي"));
        let p = Price::new(149.0, "SAR".into());
        assert_eq!(p.display(Lang::En), "SAR 149");
        assert_eq!(p.display(Lang::Ar), "149 ريال");
        assert_eq!(Price::new(24.99, "USD".into()).display(Lang::En), "$24.99");
        assert_eq!(Price::new(12.5, "KWD".into()).amount_text(), "12.50");
    }
}
