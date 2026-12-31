// Copyright (c) 2026 Nember developers
// Distributed under the MIT software license, see the accompanying
// file LICENSE or http://www.opensource.org/licenses/mit-license.php.

//! Translations. Each language is one file in `lang/<code>.toml`, built into
//! the program. A translator can test a change without building anything: put
//! the edited file in a `lang` folder next to the program and it is used instead.
//! A missing text falls back to English.

use std::collections::HashMap;
use std::path::Path;

pub struct LangInfo {
    pub code: &'static str,
    /// Name in its own language.
    pub name: &'static str,
    /// Checked by a native speaker? Otherwise the menu shows "(beta)".
    pub reviewed: bool,
    source: &'static str,
}

pub const LANGS: &[LangInfo] = &[
    LangInfo { code: "en", name: "English", reviewed: true, source: include_str!("../lang/en.toml") },
    LangInfo { code: "et", name: "Eesti", reviewed: false, source: include_str!("../lang/et.toml") },
    LangInfo { code: "ru", name: "Русский", reviewed: false, source: include_str!("../lang/ru.toml") },
    LangInfo { code: "de", name: "Deutsch", reviewed: false, source: include_str!("../lang/de.toml") },
    LangInfo { code: "uk", name: "Українська", reviewed: false, source: include_str!("../lang/uk.toml") },
    LangInfo { code: "pl", name: "Polski", reviewed: false, source: include_str!("../lang/pl.toml") },
    LangInfo { code: "es", name: "Español", reviewed: false, source: include_str!("../lang/es.toml") },
    LangInfo { code: "fr", name: "Français", reviewed: false, source: include_str!("../lang/fr.toml") },
];

#[derive(Default)]
pub struct Tr {
    pub code: String,
    map: HashMap<String, String>,
    en: HashMap<String, String>,
}

fn parse(src: &str) -> HashMap<String, String> {
    toml::from_str::<HashMap<String, String>>(src).unwrap_or_default()
}

impl Tr {
    pub fn load(code: &str, dir: &Path) -> Tr {
        let info = LANGS.iter().find(|l| l.code == code).unwrap_or(&LANGS[0]);
        let override_file = dir.join("lang").join(format!("{}.toml", info.code));
        let map = std::fs::read_to_string(&override_file).ok().map(|s| parse(&s)).filter(|m| !m.is_empty()).unwrap_or_else(|| parse(info.source));
        Tr { code: info.code.to_string(), map, en: parse(LANGS[0].source) }
    }

    pub fn t(&self, key: &str) -> String {
        self.map.get(key).or_else(|| self.en.get(key)).cloned().unwrap_or_else(|| key.to_string())
    }

    /// `t` with `{name}` placeholders filled in.
    pub fn f(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut s = self.t(key);
        for (k, v) in args {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_english_key() {
        let en = parse(LANGS[0].source);
        assert!(en.len() > 40, "English file looks empty");
        for l in LANGS {
            let m = parse(l.source);
            assert!(!m.is_empty(), "{} does not parse", l.code);
            let missing: Vec<_> = en.keys().filter(|k| !m.contains_key(*k)).collect();
            assert!(missing.is_empty(), "{} is missing {:?}", l.code, missing);
            let extra: Vec<_> = m.keys().filter(|k| !en.contains_key(*k)).collect();
            assert!(extra.is_empty(), "{} has unknown keys {:?}", l.code, extra);
            // the same placeholders as English
            for (k, v) in &en {
                for ph in v.split('{').skip(1).filter_map(|p| p.split('}').next()) {
                    assert!(m[k].contains(&format!("{{{ph}}}")), "{} {k} lacks {{{ph}}}", l.code);
                }
            }
        }
    }

    #[test]
    fn no_money_words() {
        // No price, profit or income of the coin anywhere. The electricity price of the
        // user's own Home Assistant is the one exception, in the texts named after it.
        for l in LANGS {
            let texts = parse(l.source);
            let about_power = |k: &str| ["when_price", "price_", "ev_price_", "ha_under"].iter().any(|p| k.starts_with(p));
            for (k, v) in texts.iter().filter(|(k, _)| about_power(k)) {
                let v = v.to_lowercase();
                for w in ["€", "$", "usd", "nemb", "profit", "cheap", "save", "odav", "kasum", "günstig", "barat", "tani", "дешев", "bon marché"] {
                    assert!(!v.contains(w), "{} {k} contains {w}", l.code);
                }
            }
            let all: String = texts.iter().filter(|(k, _)| !about_power(k)).map(|(_, v)| v.to_lowercase() + "\n").collect();
            for w in [
                "€", "$", "usd", "profit", "price", "kasum", "hind", "прибыл", "цена", "прибут", "ціна", "gewinn", "preis", "ganancia", "precio",
                "bénéfice", "rentab",
            ] {
                assert!(!all.contains(w), "{} contains {w}", l.code);
            }
            // by word: French has "ordinateur", Polish "odzyskiwania" (recovery)
            for w in all.split(|c: char| !c.is_alphabetic()) {
                assert!(!["eur", "prix", "cena"].contains(&w) && !w.starts_with("zysk"), "{} contains {w}", l.code);
            }
        }
    }

    #[test]
    fn fallback_and_placeholders() {
        let tr = Tr::load("xx", Path::new("/nonexistent"));
        assert_eq!(tr.code, "en");
        assert_eq!(tr.t("no.such.key"), "no.such.key");
        assert!(tr.f("update_new", &[("version", "9.9.9")]).contains("9.9.9"));
    }
}
