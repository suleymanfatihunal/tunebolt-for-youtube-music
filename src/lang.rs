//! Arayüz metinleri. Anahtar İngilizce metnin kendisidir; çeviri bulunamazsa o görünür.

use std::cell::RefCell;
use std::collections::HashMap;

pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    words: &'static str,
}

macro_rules! languages {
    ($($code:literal $name:literal,)*) => {
        &[
            Language { code: "en", name: "English", words: "{}" },
            $(Language { code: $code, name: $name, words: include_str!(concat!("../lang/", $code, ".json")) },)*
        ]
    };
}

/// Her dil kendi adıyla yazılır; sıra adların alfabesine göredir.
pub const LANGUAGES: &[Language] = languages! {
    "id" "Bahasa Indonesia",
    "cs" "Čeština",
    "de" "Deutsch",
    "es" "Español",
    "fr" "Français",
    "it" "Italiano",
    "hu" "Magyar",
    "nl" "Nederlands",
    "pl" "Polski",
    "pt" "Português",
    "ro" "Română",
    "fi" "Suomi",
    "sv" "Svenska",
    "vi" "Tiếng Việt",
    "tr" "Türkçe",
    "el" "Ελληνικά",
    "ru" "Русский",
    "uk" "Українська",
    "ko" "한국어",
    "ja" "日本語",
    "zh-Hans" "简体中文",
    "zh-Hant" "繁體中文",
};

thread_local! {
    static WORDS: RefCell<HashMap<String, String>> = RefCell::default();
}

/// Ayarda dil yoksa sistemin dili. İkincisi ülke kodudur.
pub fn choose(setting: &str) -> (&'static Language, String) {
    let system = sys_locale::get_locale().unwrap_or_default();
    let country = system.split(['-', '_', '.']).skip(1).find(|part| part.len() == 2);
    let country = country.map_or_else(|| "US".to_owned(), str::to_uppercase);
    (closest(if setting.is_empty() { &system } else { setting }), country)
}

/// "pt-BR", "zh_TW.UTF-8" ya da "zh-Hant-HK" gibi bir addan elimizdeki dil. Bilinmeyen dil İngilizcedir.
fn closest(locale: &str) -> &'static Language {
    let parts: Vec<String> = locale.split(['-', '_', '.', '@']).map(str::to_lowercase).collect();
    let traditional = ["hant", "tw", "hk", "mo"].iter().any(|part| parts.iter().any(|own| own == part));
    let code = match parts.first().map_or("", String::as_str) {
        "zh" if traditional => "zh-Hant",
        "zh" => "zh-Hans",
        other => other,
    };
    LANGUAGES.iter().find(|language| language.code == code).unwrap_or(&LANGUAGES[0])
}

impl Language {
    /// YouTube ve Google Çeviri Çinceyi ülkeyle ayırır.
    pub fn at_google(&self) -> &'static str {
        match self.code {
            "zh-Hans" => "zh-CN",
            "zh-Hant" => "zh-TW",
            other => other,
        }
    }
}

pub fn load(language: &Language) {
    let words = serde_json::from_str(language.words).unwrap_or_default();
    WORDS.with(|held| *held.borrow_mut() = words);
}

pub fn t(key: &str) -> String {
    WORDS.with(|words| words.borrow().get(key).cloned()).unwrap_or_else(|| key.to_owned())
}

/// macOS'ta Ctrl'nin işini ⌘ görür.
pub fn keys(text: &str) -> String {
    if cfg!(target_os = "macos") { text.replace("Ctrl", "⌘").replace("Strg", "⌘") } else { text.to_owned() }
}

pub fn with(key: &str, value: &str) -> String {
    t(key).replace("{0}", value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kaynakta kullanılan her metnin çevirisi olmalı.
    #[test]
    fn every_text_is_translated() {
        let turkish = closest("tr");
        let words: HashMap<String, String> = serde_json::from_str(turkish.words).unwrap_or_default();
        let sources = [
            include_str!("../ui/app.slint"),
            include_str!("../ui/player.slint"),
            include_str!("../ui/blocks.slint"),
            include_str!("../ui/settings.slint"),
            include_str!("../ui/mini.slint"),
            include_str!("../ui/finder.slint"),
            include_str!("../ui/account.slint"),
            include_str!("../ui/import.slint"),
            include_str!("../ui/together.slint"),
            include_str!("../ui/themes.slint"),
            include_str!("app/gallery.rs"),
            include_str!("app/lists.rs"),
            include_str!("app/account.rs"),
            include_str!("app/words.rs"),
            include_str!("app/timer.rs"),
            include_str!("app/listened.rs"),
            include_str!("app/hotkeys.rs"),
            include_str!("app/import.rs"),
            include_str!("app/together.rs"),
            include_str!("app/finder.rs"),
            include_str!("app/mini.rs"),
            include_str!("app/clip.rs"),
            include_str!("app/mod.rs"),
            include_str!("app/pages.rs"),
            include_str!("app/playback.rs"),
            include_str!("app/prefs.rs"),
            include_str!("app/updates.rs"),
        ];
        for source in sources {
            for start in ["Lang.t(\"", "Lang.with(\"", "lang::t(\"", "lang::with(\""] {
                for text in source.split(start).skip(1).filter_map(|rest| rest.split("\")").next()) {
                    let text = text.split("\",").next().unwrap_or_default();
                    assert!(words.contains_key(text), "çevirisi yok: {text}");
                }
            }
        }
    }

    /// Bütün diller aynı metinleri taşır; {0} hepsinde yerindedir.
    #[test]
    fn languages_hold_the_same_texts() {
        let read = |language: &Language| -> std::collections::BTreeMap<String, String> {
            serde_json::from_str(language.words).unwrap_or_default()
        };
        let turkish = read(closest("tr"));
        assert_eq!(LANGUAGES.len(), 23);
        for language in &LANGUAGES[1..] {
            let words = read(language);
            assert!(words.keys().eq(turkish.keys()), "{}: metinler eksik ya da fazla", language.code);
            for (key, text) in &words {
                let same = key.matches("{0}").count() == text.matches("{0}").count();
                assert!(same && !text.trim().is_empty(), "{}: {key} -> {text}", language.code);
            }
        }
    }

    #[test]
    fn system_names_lead_to_a_language() {
        let code = |locale| closest(locale).code;
        assert_eq!((code("tr-TR"), code("pt_BR.UTF-8"), code("de")), ("tr", "pt", "de"));
        assert_eq!((code("zh-CN"), code("zh-TW"), code("zh-Hant-HK")), ("zh-Hans", "zh-Hant", "zh-Hant"));
        assert_eq!((code("xx"), code("")), ("en", "en"));
        assert_eq!(choose("ja").0.code, "ja");
        load(closest("tr"));
        assert_eq!((t("Home").as_str(), t("yok").as_str()), ("Ana Sayfa", "yok"));
    }
}
