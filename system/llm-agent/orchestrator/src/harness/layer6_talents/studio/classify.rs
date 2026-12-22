//! Reine Studio-Klassifikatoren (seiteneffektfrei, aus `studio/mod.rs` extrahiert, R-01).

use super::brightness::parse_brightness_command;
use super::volume_parse::{parse_volume_fraction, parse_volume_number};

/// Was der Nutzer beim Nachtlicht will — die **reine** Entscheidung, ohne Seiteneffekt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NightlightRequest {
    Off,
    On(u32),
}

/// Was der Nutzer bei der Audio-Ausgabe-Stummschaltung will (idempotent statt blindes Toggle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioMuteAction {
    Mute,
    Unmute,
    Toggle,
}

fn studio_words(q: &str) -> Vec<&str> {
    q.split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|w| !w.is_empty())
        .collect()
}

fn has_studio_enable_word(words: &[&str]) -> bool {
    words.iter().any(|&w| {
        matches!(
            w,
            "an" | "ein" | "on" | "einschalten" | "anmachen" | "aktivieren" | "aktiviere"
        )
    })
}

fn has_studio_disable_word(words: &[&str]) -> bool {
    words.iter().any(|&w| {
        matches!(
            w,
            "aus"
                | "off"
                | "ausschalten"
                | "ausmachen"
                | "deaktivieren"
                | "deaktiviere"
                | "beenden"
                | "stop"
                | "stoppen"
        )
    })
}

/// Reine Klassifizierung für Audio-Ausgabe Mute / Unmute / Toggle (schließt Mikrofon & Sink-Wechsel aus).
pub fn classify_audio_mute(query: &str) -> Option<AudioMuteAction> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    let words = studio_words(&q);
    if words
        .iter()
        .any(|&w| w == "mic" || w.starts_with("mikro") || w.starts_with("microphone"))
    {
        return None;
    }
    let has_output_or_settings = words.iter().any(|&w| {
        matches!(
            w,
            "wechseln"
                | "wechsel"
                | "ausgang"
                | "ausgabe"
                | "kopfhörer"
                | "kopfhoerer"
                | "lautsprecher"
                | "output"
                | "sink"
                | "sinks"
                | "einstellung"
                | "einstellungen"
                | "settings"
        )
    });
    if has_output_or_settings {
        return None;
    }

    let has_mute_word = words.iter().any(|&w| {
        matches!(
            w,
            "stumm" | "stummschalten" | "stummschaltung" | "mute" | "muten"
        )
    });
    let has_unmute_word = words
        .iter()
        .any(|&w| w == "unmute" || w.starts_with("entstumm"));
    let has_toggle_word = words.iter().any(|&w| matches!(w, "toggle" | "umschalten"));
    let has_audio_noun = words
        .iter()
        .any(|&w| matches!(w, "ton" | "sound" | "audio"));

    let has_volume_cue = parse_volume_fraction(&q).is_some()
        || parse_volume_number(&q).is_some()
        || words.iter().any(|&w| {
            matches!(
                w,
                "lauter" | "leiser" | "lautstärke" | "volume" | "up" | "down"
            )
        })
        || q.contains('+')
        || q.contains('-');

    let has_enable = has_studio_enable_word(&words);
    let has_disable = has_studio_disable_word(&words);

    if has_unmute_word {
        return Some(AudioMuteAction::Unmute);
    }
    if has_mute_word && has_toggle_word {
        return Some(AudioMuteAction::Toggle);
    }
    if has_mute_word && (has_disable || words.iter().any(|&w| matches!(w, "aufheben" | "wieder"))) {
        return Some(AudioMuteAction::Unmute);
    }
    if has_mute_word {
        return Some(AudioMuteAction::Mute);
    }
    if has_audio_noun && !has_volume_cue {
        if has_disable && !has_enable {
            return Some(AudioMuteAction::Mute);
        }
        if has_enable && !has_disable {
            return Some(AudioMuteAction::Unmute);
        }
        if words.contains(&"laut")
            && words
                .iter()
                .any(|&w| matches!(w, "schalten" | "machen" | "stellen"))
        {
            return Some(AudioMuteAction::Unmute);
        }
    }
    None
}

/// Was will der Nutzer mit dem Erscheinungsbild (Hintergrund/Theme/Farbschema)?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppearanceIntent {
    /// Ausdrücklicher Wunsch zu ändern ("wechseln", "neu", "hasse ich")
    Change,
    /// Kompliment oder "behalten" - nichts ändern
    Keep,
    /// Nur Erwähnung oder Frage - nichts tun
    None,
}

/// Sprach-Vokabular kommt aus Daten, nicht aus Code:
/// `configs/balo/appearance-intent.json` (pro Sprache Themen, Absichten, Negation).
#[derive(serde::Deserialize)]
struct AppearanceLexicon {
    languages: std::collections::BTreeMap<String, LanguageWords>,
}

#[derive(serde::Deserialize, Default)]
struct LanguageWords {
    #[serde(default)]
    topics: Vec<String>,
    #[serde(default)]
    keep: Vec<String>,
    #[serde(default)]
    like: Vec<String>,
    #[serde(default)]
    dislike: Vec<String>,
    #[serde(default)]
    change: Vec<String>,
    #[serde(default)]
    negation: Vec<String>,
}

fn appearance_lexicon() -> &'static AppearanceLexicon {
    static LEXICON: std::sync::OnceLock<AppearanceLexicon> = std::sync::OnceLock::new();
    LEXICON.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../../../../configs/balo/appearance-intent.json"
        ))
        .expect("appearance-intent.json ist ungültig")
    })
}

fn appearance_words(query: &str) -> Vec<&str> {
    query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Wird überhaupt über das Erscheinungsbild gesprochen? (Themenwörter je Sprache)
pub(crate) fn mentions_appearance(q: &str) -> bool {
    appearance_lexicon()
        .languages
        .values()
        .any(|lang| lang.topics.iter().any(|t| q.contains(t.as_str())))
}

/// Strukturelle Absichtserkennung, sprachfrei: Der Code kennt keine Wörter,
/// nur Kategorien (behalten/mögen/nicht mögen/ändern) aus dem Lexikon.
/// Unbekannte Sprache oder bloße Erwähnung -> `None` (nichts ändern).
pub(crate) fn classify_appearance_intent(q: &str) -> AppearanceIntent {
    let lex = appearance_lexicon();
    let words = appearance_words(q);
    let starts = |w: &str, list: &[String]| list.iter().any(|p| w.starts_with(p.as_str()));

    let mut intent = AppearanceIntent::None;
    for lang in lex.languages.values() {
        let negated = words
            .iter()
            .any(|w| lang.negation.iter().any(|n| w.starts_with(n.as_str())));
        for w in &words {
            if starts(w, &lang.keep) {
                return AppearanceIntent::Keep;
            }
            if starts(w, &lang.dislike) {
                intent = AppearanceIntent::Change;
            } else if starts(w, &lang.change) {
                intent = if negated {
                    AppearanceIntent::Keep
                } else {
                    AppearanceIntent::Change
                };
            } else if starts(w, &lang.like) {
                intent = if negated {
                    AppearanceIntent::Change
                } else {
                    AppearanceIntent::Keep
                };
            }
        }
    }
    intent
}

/// Reine Klassifizierung für Nicht-stören / DND / Ruhemodus (`"on"`, `"off"`, `"toggle"`).
pub fn classify_dnd_action(query: &str) -> Option<&'static str> {
    let q = query.trim().to_lowercase();
    let words = studio_words(&q);
    let mentions_dnd = q.contains("nicht stören")
        || q.contains("nicht stoeren")
        || q.contains("do not disturb")
        || q.contains("ruhemodus")
        || q.contains("ruhe modus")
        || words.contains(&"dnd");
    if !mentions_dnd {
        return None;
    }
    let has_enable = has_studio_enable_word(&words);
    let has_disable = has_studio_disable_word(&words);
    if has_disable && !has_enable {
        Some("off")
    } else if has_enable && !has_disable {
        Some("on")
    } else {
        Some("toggle")
    }
}

/// Reine Klassifizierung für ClickClick (`"start"`, `"stop"`, `"toggle"`).
pub fn classify_clickclick_action(query: &str) -> Option<&'static str> {
    let q = query.trim().to_lowercase();
    let mentions_cc = q.contains("clickclick")
        || q.contains("click click")
        || q.contains("klickgeräusche")
        || q.contains("klick geräusche")
        || q.contains("tastatursound")
        || q.contains("tastatur sound");
    if !mentions_cc {
        return None;
    }
    let words = studio_words(&q);
    let has_enable = has_studio_enable_word(&words);
    let has_disable = has_studio_disable_word(&words);
    if has_disable && !has_enable {
        Some("stop")
    } else if has_enable && !has_disable {
        Some("start")
    } else {
        Some("toggle")
    }
}

/// Studio-Reflex: erkennt Bildschirm-, Theme- und Audio-Anweisungen ohne Modell.
pub fn is_studio_reflex(q_lower: &str, is_question: bool) -> bool {
    let ambiguous_bild = q_lower
        .split_whitespace()
        .any(|w| w == "bild" || w == "foto");
    let mentions_mic = q_lower.contains("mikro")
        || q_lower.contains("microphone")
        || q_lower.split_whitespace().any(|w| w == "mic");
    if is_question || ambiguous_bild || mentions_mic {
        return false;
    }
    let kw = |k: &str| -> bool {
        if k.contains(' ') {
            q_lower.contains(k)
        } else {
            q_lower
                .split(|c: char| !c.is_alphanumeric() && c != '-')
                .any(|w| w == k || (k.len() >= 5 && w.starts_with(k)))
        }
    };
    if classify_audio_mute(q_lower).is_some()
        || classify_dnd_action(q_lower).is_some()
        || classify_clickclick_action(q_lower).is_some()
    {
        return true;
    }
    [
        "nachtlicht",
        "nacht licht",
        "nachtmodus",
        "nacht modus",
        "nightlight",
        "night light",
        "blaulicht",
        "wärmer",
        "kälter",
        "tageslicht",
        "monitor",
        "bildschirm",
        "helligkeit",
        "brightness",
        "heller",
        "dunkler",
        "dimm",
        "dimme",
        "dimmen",
        "theme",
        "wallpaper",
        "hintergrund",
        "farbschema",
        "matugen",
        "dark mode",
        "dunkelmodus",
        "dunkel modus",
        "night mode",
        "light mode",
        "hellmodus",
        "hell modus",
        "weiß modus",
        "schwarz modus",
        "audio wechseln",
        "ausgabe wechseln",
        "kopfhörer",
        "lauter",
        "leiser",
        "lautstärke",
        "volume",
        "ton",
        "stumm",
        "mute",
    ]
    .iter()
    .any(|k| kw(k))
}

pub fn classify_nightlight(q: &str) -> Option<NightlightRequest> {
    let q = q.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| q.contains(w));

    let is_hardware_or_env_temp = any(&[
        "cpu",
        "gpu",
        "akku",
        "prozessor",
        "hardware",
        "temperatur",
        "grad",
        "wetter",
        "lüfter",
        "fan",
    ]);
    let is_explicit_nightlight = any(&[
        "nachtlicht",
        "nacht licht",
        "nachtmodus",
        "nacht modus",
        "nightlight",
        "night light",
        "night mode",
        "blaulicht",
        "farbtemperatur",
    ]);
    let has_display_context = any(&[
        "bild",
        "bildschirm",
        "monitor",
        "display",
        "licht",
        "farb",
        "screen",
        "farbtemperatur",
    ]);
    let overrides_hardware = is_explicit_nightlight;

    if is_hardware_or_env_temp && !overrides_hardware {
        return None;
    }

    let is_relative_warmth = any(&["wärmer", "kälter", "tageslicht"])
        && (has_display_context || !is_hardware_or_env_temp);

    if !(is_explicit_nightlight || is_relative_warmth) {
        return None;
    }

    // Wortgrenzen statt Substring: "maus" oder "office" dürfen kein Off auslösen.
    let has_word = |words: &[&str]| {
        q.split(|c: char| !c.is_alphanumeric())
            .any(|tok| words.contains(&tok))
    };
    if has_word(&["aus", "off"])
        || any(&[
            "deaktivier",
            "kälter",
            "tageslicht",
            "6500",
            "ausschalt",
            "ausmach",
        ])
    {
        return Some(NightlightRequest::Off);
    }

    let explicit_temp = q
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|t| t.parse::<u32>().ok())
        .find(|n| (2500..=6500).contains(n));

    let temp = explicit_temp.unwrap_or_else(|| {
        if any(&["sehr warm", "extrem warm"]) {
            3200
        } else if any(&["wärmer"]) {
            3800
        } else {
            4200
        }
    });

    Some(NightlightRequest::On(temp))
}

/// Pure classifier checking whether `query` resolves to any studio media action (R-05).
pub fn has_studio_media_match(query: &str) -> bool {
    let q = query.to_lowercase();
    let mentions_appearance_topic = mentions_appearance(&q);
    let mentions_monitor = q.contains("monitor")
        || q.contains("bildschirm")
        || q.contains("display")
        || q.contains("helligkeit")
        || q.contains("brightness")
        || q.contains("dimm");
    if (mentions_monitor
        || (!mentions_appearance_topic && (q.contains("heller") || q.contains("dunkler"))))
        && parse_brightness_command(&q, &[]).is_some()
    {
        return true;
    }
    if classify_audio_mute(&q).is_some()
        || classify_dnd_action(&q).is_some()
        || classify_clickclick_action(&q).is_some()
    {
        return true;
    }
    let mentions_mic =
        q.contains("mikro") || q.contains("microphone") || q.split_whitespace().any(|w| w == "mic");
    let mentions_audio = !mentions_mic
        && (q.contains("lautstärke")
            || q.contains("volume")
            || q.contains("audio")
            || q.contains("sound")
            || q.contains("ton")
            || q.contains("lauter")
            || q.contains("leiser"));
    if mentions_audio
        && (parse_volume_fraction(&q).is_some()
            || parse_volume_number(&q).is_some()
            || q.contains("down")
            || q.contains("leiser")
            || q.contains('-')
            || q.contains("up")
            || q.contains("lauter")
            || q.contains('+'))
    {
        return true;
    }
    if classify_nightlight(&q).is_some() {
        return true;
    }
    if mentions_appearance_topic && classify_appearance_intent(&q) == AppearanceIntent::Change {
        return true;
    }
    if q.contains("light mode")
        || q.contains("hellmodus")
        || q.contains("hell modus")
        || q.contains("helles theme")
        || q.contains("white mode")
        || q.contains("weißmodus")
        || q.contains("weiß modus")
        || q.contains("weißes theme")
        || q.contains("dark mode")
        || q.contains("dunkelmodus")
        || q.contains("dunkel modus")
        || q.contains("dunkles theme")
        || q.contains("black mode")
        || q.contains("schwarzmodus")
        || q.contains("schwarz modus")
    {
        return true;
    }
    q.contains("audio wechseln")
        || q.contains("ausgabe wechseln")
        || q.contains("kopfhörer")
        || q.contains("lautsprecher wechseln")
}
