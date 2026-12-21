//! Sprache ist Daten, nie Code.
//!
//! Alle Nutzertexte kommen aus Katalogen (`configs/balo/i18n/<sprache>.json`);
//! der Code kennt nur Schlüssel. Neue Sprache = neue JSON-Datei, kein Rust.
//! `en`/`de` sind einkompiliert (Boot-Fallback ohne `/etc/balonix`); alle
//! weiteren Sprachen werden zur Laufzeit geladen - zuerst aus
//! `~/.config/balonix/i18n/`, dann aus `/etc/balonix/configs/balo/i18n/`.
//! Locale-Auswahl über die POSIX-Variablen (LC_ALL > LC_MESSAGES > LANG),
//! Fallback-Kette: gewünschte Sprache -> `en` -> Schlüssel selbst.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

const EN: &str = include_str!("../../../../configs/balo/i18n/en.json");
const DE: &str = include_str!("../../../../configs/balo/i18n/de.json");

type Catalog = BTreeMap<String, String>;

fn parse(raw: &str) -> Catalog {
    serde_json::from_str(raw).expect("i18n-Katalog ist ungültig")
}

/// Laufzeit-Verzeichnisse, Priorität: Nutzer zuerst, dann das OS.
fn runtime_catalog_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(std::path::Path::new(&home).join(".config/balonix/i18n"));
    }
    dirs.push(PathBuf::from("/etc/balonix/configs/balo/i18n"));
    dirs
}

/// Merged `*.json`-Kataloge aus Verzeichnissen in `catalogs`.
/// Ungültige Dateien werden laut verworfen statt still zu verschwinden.
fn merge_catalog_dirs(catalogs: &mut BTreeMap<String, Catalog>, dirs: &[PathBuf]) {
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e != "json").unwrap_or(true) {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            match serde_json::from_str::<Catalog>(&raw) {
                Ok(cat) => {
                    catalogs.insert(stem.to_lowercase(), cat);
                }
                Err(e) => eprintln!("i18n: {}: {e}", path.display()),
            }
        }
    }
}

fn catalogs() -> &'static BTreeMap<String, Catalog> {
    static CATALOGS: OnceLock<BTreeMap<String, Catalog>> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        let mut m = BTreeMap::new();
        m.insert("en".to_string(), parse(EN));
        m.insert("de".to_string(), parse(DE));
        merge_catalog_dirs(&mut m, &runtime_catalog_dirs());
        m
    })
}

/// "de_DE.UTF-8" -> "de"; "C"/"POSIX"/leer -> "en".
fn language_from_locale(value: &str) -> String {
    let lang: String = value
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    if lang.is_empty() || lang.eq_ignore_ascii_case("c") || lang.eq_ignore_ascii_case("posix") {
        "en".to_string()
    } else {
        lang.to_lowercase()
    }
}

/// Aktuelle Sprache aus der POSIX-Locale (LC_ALL > LC_MESSAGES > LANG).
pub fn locale_language() -> String {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(var) {
            let lang = language_from_locale(&value);
            if lang != "en" || !value.is_empty() {
                return lang;
            }
        }
    }
    "en".to_string()
}

/// Übersetzt einen Schlüssel in die aktuelle Locale.
pub fn t(key: &str) -> String {
    t_in(&locale_language(), key)
}

/// Übersetzt einen Schlüssel in eine bestimmte Sprache.
pub fn t_in(lang: &str, key: &str) -> String {
    let cats = catalogs();
    cats.get(lang)
        .and_then(|c| c.get(key))
        .or_else(|| cats.get("en").and_then(|c| c.get(key)))
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

/// Wie [`t`], ersetzt aber `{name}`-Platzhalter aus `args`.
pub fn t_args(key: &str, args: &[(&str, &str)]) -> String {
    t_in_args(&locale_language(), key, args)
}

/// Wie [`t_in`], mit Platzhalter-Ersetzung.
pub fn t_in_args(lang: &str, key: &str, args: &[(&str, &str)]) -> String {
    let mut text = t_in(lang, key);
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_key_exists_in_english_base() {
        let cats = catalogs();
        let en = &cats["en"];
        for (lang, cat) in cats {
            for key in cat.keys() {
                assert!(
                    en.contains_key(key),
                    "{lang}: Schlüssel '{key}' fehlt in en"
                );
            }
        }
    }

    #[test]
    fn translates_and_falls_back_to_english() {
        assert_eq!(
            t_in("de", "studio.appearance.keep"),
            "✓ Bleibt so - Erscheinungsbild unverändert."
        );
        assert!(t_in("en", "studio.appearance.keep").starts_with("✓ Keeping"));
        // unbekannte Sprache -> en-Fallback statt Deutsch oder Panik
        assert!(t_in("xx", "studio.appearance.keep").starts_with("✓ Keeping"));
        // unbekannter Schlüssel bleibt sichtbar
        assert_eq!(t_in("de", "does.not.exist"), "does.not.exist");
    }

    #[test]
    fn args_are_substituted() {
        let text = t_in_args("de", "studio.appearance.mode_switched", &[("mode", "dark")]);
        assert!(text.contains("dark"));
        assert!(!text.contains("{mode}"));
    }

    #[test]
    fn language_comes_from_posix_locale() {
        assert_eq!(language_from_locale("de_DE.UTF-8"), "de");
        assert_eq!(language_from_locale("ru_RU.UTF-8"), "ru");
        assert_eq!(language_from_locale("ja_JP.UTF-8"), "ja");
        assert_eq!(language_from_locale("C"), "en");
        assert_eq!(language_from_locale(""), "en");
    }

    #[test]
    fn runtime_catalog_files_extend_embedded_languages() {
        let dir = std::env::temp_dir().join(format!("i18n-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("xx.json"),
            r#"{"studio.appearance.keep":"xx text"}"#,
        )
        .unwrap();
        std::fs::write(dir.join("kaputt.json"), "{nicht json").unwrap();
        std::fs::write(dir.join("ignored.txt"), "nope").unwrap();

        let mut m = BTreeMap::new();
        merge_catalog_dirs(&mut m, std::slice::from_ref(&dir));
        assert_eq!(
            m.get("xx").unwrap().get("studio.appearance.keep").unwrap(),
            "xx text"
        );
        // Ungültiges JSON und fremde Endungen werden nicht zu Sprachen.
        assert!(!m.contains_key("kaputt"));
        assert!(!m.contains_key("ignored"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
