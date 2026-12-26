//! Metinlerin çevirisi. Anahtar, İngilizce metnin kendisidir; dosya arayüzle ortaktır.

use std::collections::HashMap;
use std::sync::LazyLock;

const TURKISH: &str = include_str!("../../src/locales/tr.json");

/// Uygulama Windows'un dilinde açılır; çevirisi olmayan dilde İngilizce görünür.
static TEXTS: LazyLock<HashMap<String, String>> = LazyLock::new(|| match sys_locale::get_locale() {
    Some(locale) if locale.starts_with("tr") => serde_json::from_str(TURKISH).unwrap_or_default(),
    _ => HashMap::new(),
});

pub fn t(text: &'static str) -> &'static str {
    TEXTS.get(text).map_or(text, String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Arayüzdeki anahtarları TypeScript denetler; buradakileri kaynak kodda arayan bu deneme denetler.
    #[test]
    fn every_text_is_translated() {
        let texts: HashMap<String, String> = serde_json::from_str(TURKISH).unwrap_or_default();
        let sources = [
            include_str!("error.rs"),
            include_str!("engine/mod.rs"),
            include_str!("desktop/mod.rs"),
            include_str!("desktop/notify.rs"),
            include_str!("desktop/shortcuts.rs"),
            include_str!("desktop/tray.rs"),
        ];
        let used: Vec<&str> = sources
            .iter()
            .flat_map(|source| source.split(" t(\"").skip(1))
            .filter_map(|rest| rest.split('"').next())
            .collect();
        assert!(used.len() > 25);
        for text in used {
            assert!(texts.contains_key(text), "çevirisi yok: {text}");
        }
    }
}
