//! Studio, Aesthetics & Live Media Control (Talent: studio_media)

mod brightness;

pub(crate) use brightness::{execute_brightness_with_context, parse_brightness_command};
pub use brightness::{resolve_dynamic_monitor_target, resolve_dynamic_monitor_targets};

mod volume_parse;
use volume_parse::{parse_volume_fraction, parse_volume_number};

use crate::harness::post_verify;
use crate::i18n::{t, t_args};
use std::process::{Command, Stdio};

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
    let mentions_monitor = q.contains("monitor")
        || q.contains("bildschirm")
        || q.contains("display")
        || q.contains("helligkeit")
        || q.contains("brightness")
        || q.contains("dimm");
    if (mentions_monitor || q.contains("heller") || q.contains("dunkler"))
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
    if q.contains("theme")
        || q.contains("wallpaper")
        || q.contains("hintergrund")
        || q.contains("farbschema")
        || q.contains("matugen")
        || q.contains("light mode")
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

/// Execute `StudioMediaTalent` immediately (Zone Green — Live Designer Feedback!).
pub fn execute_studio_media(home_dir: &str, query: &str) -> Result<String, String> {
    let q = query.to_lowercase();
    let mut actions: Vec<String> = Vec::new();

    // 1. Hardware DDC/CI Monitor Brightness via /run/user/$UID/balonix_brightness.sock
    let mentions_monitor = q.contains("monitor")
        || q.contains("bildschirm")
        || q.contains("display")
        || q.contains("helligkeit")
        || q.contains("brightness")
        || q.contains("dimm");

    if mentions_monitor || q.contains("heller") || q.contains("dunkler") {
        if let Some((msg, _ports)) = execute_brightness_with_context(home_dir, &q, &[]) {
            actions.push(msg);
        }
    }

    // 2. Live Audio Volume / Mute via wpctl (PipeWire)
    let mentions_mic =
        q.contains("mikro") || q.contains("microphone") || q.split_whitespace().any(|w| w == "mic");
    let mentions_audio = !mentions_mic
        && (q.contains("lautstärke")
            || q.contains("volume")
            || q.contains("audio")
            || q.contains("sound")
            || q.contains("ton")
            || q.contains("lauter")
            || q.contains("leiser")
            || q.contains("stumm")
            || q.contains("mute"));

    if let Some(mute_action) = classify_audio_mute(&q) {
        let _ = crate::harness::layer5_safety::desktop_undo::record(
            home_dir,
            "audio",
            "Audio-Ausgabe stumm/aktiv geschaltet",
        );
        match mute_action {
            AudioMuteAction::Mute => {
                let _ = Command::new("wpctl")
                    .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "1"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let outcome = match post_verify::probe_wpctl_volume() {
                    Some((_, true)) | None => "✓ Audio-Ausgabe stummgeschaltet".to_string(),
                    Some((pct, false)) => format!(
                        "⚠ Audio-Ausgabe stummgeschaltet\n  ↳ Nachprüfung: Ausgang meldet weiter {} % (nicht stumm)",
                        pct
                    ),
                };
                actions.push(outcome);
            }
            AudioMuteAction::Unmute => {
                let _ = Command::new("wpctl")
                    .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let outcome = match post_verify::probe_wpctl_volume() {
                    Some((_, false)) | None => {
                        "✓ Audio-Ausgabe wieder aktiviert (Unmute)".to_string()
                    }
                    Some((pct, true)) => format!(
                        "⚠ Audio-Ausgabe wieder aktiviert\n  ↳ Nachprüfung: Ausgang meldet weiter {} % [MUTED]",
                        pct
                    ),
                };
                actions.push(outcome);
            }
            AudioMuteAction::Toggle => {
                let before_vol = post_verify::probe_wpctl_volume();
                let _ = Command::new("wpctl")
                    .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let outcome = post_verify::verify_mute_toggle(before_vol);
                actions.push(post_verify::format_verified_action(
                    "✓ Audio-Ausgabe umgeschaltet (Mute/Unmute)",
                    &outcome,
                ));
            }
        }
    } else if mentions_audio {
        let target_pct = parse_volume_fraction(&q).or_else(|| parse_volume_number(&q));
        let is_relative_lower = q.contains("down") || q.contains("leiser") || q.contains('-');
        let is_relative_higher = q.contains("up") || q.contains("lauter") || q.contains('+');
        if target_pct.is_some() || is_relative_lower || is_relative_higher {
            let _ = crate::harness::layer5_safety::desktop_undo::record(
                home_dir,
                "audio",
                "Audio-Lautstärke geändert",
            );
        }

        if let Some(pct) = target_pct {
            let float_val = (pct as f64) / 100.0;
            if is_relative_lower {
                let before_vol = post_verify::probe_wpctl_volume();
                let _ = Command::new("wpctl")
                    .args([
                        "set-volume",
                        "-l",
                        "1.0",
                        "@DEFAULT_AUDIO_SINK@",
                        &format!("{:.2}-", float_val),
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let base = format!("✓ Lautstärke um -{} % gesenkt", pct);
                let outcome = post_verify::verify_volume_delta(before_vol, -1);
                actions.push(post_verify::format_verified_action(&base, &outcome));
            } else if is_relative_higher {
                let before_vol = post_verify::probe_wpctl_volume();
                let _ = Command::new("wpctl")
                    .args([
                        "set-volume",
                        "-l",
                        "1.0",
                        "@DEFAULT_AUDIO_SINK@",
                        &format!("{:.2}+", float_val),
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let base = format!("✓ Lautstärke um +{} % erhöht", pct);
                let outcome = post_verify::verify_volume_delta(before_vol, 1);
                actions.push(post_verify::format_verified_action(&base, &outcome));
            } else {
                let _ = Command::new("wpctl")
                    .args([
                        "set-volume",
                        "-l",
                        "1.0",
                        "@DEFAULT_AUDIO_SINK@",
                        &format!("{:.2}", float_val),
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let base = format!("✓ Lautstärke auf {} % gesetzt", pct);
                let outcome = post_verify::verify_volume_set(pct.min(100) as u8);
                actions.push(post_verify::format_verified_action(&base, &outcome));
            }
        } else if is_relative_lower {
            let before_vol = post_verify::probe_wpctl_volume();
            let _ = Command::new("wpctl")
                .args(["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", "0.10-"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let outcome = post_verify::verify_volume_delta(before_vol, -1);
            actions.push(post_verify::format_verified_action(
                "✓ Lautstärke um -10 % gesenkt",
                &outcome,
            ));
        } else if is_relative_higher {
            let before_vol = post_verify::probe_wpctl_volume();
            let _ = Command::new("wpctl")
                .args(["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", "0.10+"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let outcome = post_verify::verify_volume_delta(before_vol, 1);
            actions.push(post_verify::format_verified_action(
                "✓ Lautstärke um +10 % erhöht",
                &outcome,
            ));
        }
    }

    // 3. Live Color Temperature / Nightlight (wlsunset)
    if let Some(request) = classify_nightlight(&q) {
        let _ = crate::harness::layer5_safety::desktop_undo::record(
            home_dir,
            "nightlight",
            "Nachtlicht/Farbtemperatur geändert",
        );
        let Some(uid_arg) = crate::engine::ipc::current_uid().map(|u| u.to_string()) else {
            return Err("Konnte Benutzer-UID über /proc/self nicht ermitteln".to_string());
        };
        match request {
            NightlightRequest::Off => {
                let status = Command::new("pkill")
                    .args(["-u", &uid_arg, "-x", "wlsunset"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                if status.map(|s| s.success()).unwrap_or(false) {
                    let outcome = post_verify::verify_nightlight(&uid_arg, false);
                    actions.push(post_verify::format_verified_action(
                        "✓ Farbtemperatur auf neutrales Tageslicht (6500 K) zurückgesetzt",
                        &outcome,
                    ));
                } else {
                    actions.push(t("studio.nightlight.already_neutral"));
                }
            }
            NightlightRequest::On(temp) => {
                let _ = Command::new("pkill")
                    .args(["-u", &uid_arg, "-x", "wlsunset"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let high_temp = temp + 1;
                let _ = Command::new("niri")
                    .args([
                        "msg",
                        "action",
                        "spawn",
                        "--",
                        "wlsunset",
                        "-t",
                        &temp.to_string(),
                        "-T",
                        &high_temp.to_string(),
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let base = format!(
                    "✓ Farbtemperatur wärmer gestellt ({} K Blaulichtfilter aktiv)",
                    temp
                );
                let outcome = post_verify::verify_nightlight(&uid_arg, true);
                actions.push(post_verify::format_verified_action(&base, &outcome));
            }
        }
    }

    let repo_root = crate::harness::resolve_balonix_root(home_dir);

    // 4. Live Matugen Theme & Wallpaper switch (scripts/theme_matugen/theme_ctl.sh)
    let theme_script = repo_root.join("scripts/theme_matugen/theme_ctl.sh");
    let is_light_request = q.contains("light mode")
        || q.contains("hellmodus")
        || q.contains("hell modus")
        || q.contains("helles theme")
        || q.contains("white mode")
        || q.contains("weißmodus")
        || q.contains("weiß modus")
        || q.contains("weißes theme")
        || q.contains("theme light")
        || q.contains("theme white")
        || q.contains("theme hell");

    let is_dark_request = q.contains("dark mode")
        || q.contains("dunkelmodus")
        || q.contains("dunkel modus")
        || q.contains("dunkles theme")
        || q.contains("black mode")
        || q.contains("schwarzmodus")
        || q.contains("schwarz modus")
        || q.contains("theme dark")
        || q.contains("theme black")
        || q.contains("theme dunkel");

    // Bloßes Nennen ist kein Auftrag: "ich mag den hintergrund" ändert nichts.
    // Themenwörter und Absichten kommen aus configs/balo/appearance-intent.json.
    let mentions = mentions_appearance(&q);
    let appearance = if mentions {
        classify_appearance_intent(&q)
    } else {
        AppearanceIntent::None
    };

    if appearance == AppearanceIntent::Keep {
        actions.push(t("studio.appearance.keep"));
    } else if appearance == AppearanceIntent::None && mentions {
        // Nur Erwähnung oder Frage: nichts ändern.
    } else if is_light_request || is_dark_request {
        let wants_off = ["aus", "off", "deaktivier", "ausschalten", "ausmachen"]
            .iter()
            .any(|k| {
                q.split(|c: char| !c.is_alphanumeric())
                    .any(|w| w == *k || w.starts_with("deaktivier"))
            });
        let mode = if is_dark_request && wants_off {
            "light"
        } else if is_light_request && wants_off {
            "dark"
        } else if is_light_request {
            "light"
        } else {
            "dark"
        };
        if theme_script.exists() {
            let _ = Command::new("niri")
                .args([
                    "msg",
                    "action",
                    "spawn",
                    "--",
                    "bash",
                    &theme_script.to_string_lossy(),
                    mode,
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        actions.push(t_args("studio.appearance.mode_switched", &[("mode", mode)]));
    } else if q.contains("theme toggle") || q.contains("theme umschalten") {
        if theme_script.exists() {
            let _ = Command::new("niri")
                .args([
                    "msg",
                    "action",
                    "spawn",
                    "--",
                    "bash",
                    &theme_script.to_string_lossy(),
                    "toggle",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        actions.push(t("studio.theme.toggled"));
    } else if q.contains("theme")
        || q.contains("wallpaper")
        || q.contains("hintergrund")
        || q.contains("farbschema")
        || q.contains("matugen")
    {
        if theme_script.exists() {
            let _ = Command::new("niri")
                .args([
                    "msg",
                    "action",
                    "spawn",
                    "--",
                    "bash",
                    &theme_script.to_string_lossy(),
                    "random",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        actions.push(t("studio.appearance.random_wallpaper"));
    }

    // 5. Do Not Disturb (Nicht stören) über AGS4/Astal IPC
    if let Some(dnd_action) = classify_dnd_action(&q) {
        let _ = crate::harness::layer5_safety::desktop_undo::record(
            home_dir,
            "dnd",
            "Nicht-stören-Modus geändert",
        );
        let ipc_script = repo_root.join("configs/astal/astal-ipc.sh");
        let ipc_str = ipc_script.to_string_lossy().into_owned();
        let (args, msg) = match dnd_action {
            "on" => (
                vec![ipc_str, "set-dnd".to_string(), "on".to_string()],
                "✓ Nicht-stören-Modus (DND) aktiviert",
            ),
            "off" => (
                vec![ipc_str, "set-dnd".to_string(), "off".to_string()],
                "✓ Nicht-stören-Modus (DND) deaktiviert",
            ),
            _ => (
                vec![ipc_str, "toggle-dnd".to_string()],
                "✓ Nicht-stören-Modus (DND) umgeschaltet",
            ),
        };
        let _ = Command::new("bash")
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        actions.push(msg.to_string());
    }

    // 6. Audio Output / Microphone Cycle & ClickClick
    if q.contains("audio wechseln")
        || q.contains("ausgabe wechseln")
        || q.contains("kopfhörer")
        || q.contains("lautsprecher wechseln")
    {
        let backend = repo_root.join("scripts/desktop_apps/settings_backend.py");
        let _ = Command::new("niri")
            .args([
                "msg",
                "action",
                "spawn",
                "--",
                "python3",
                &backend.to_string_lossy(),
                "action",
                "audio_cycle_sink",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        actions.push(t("studio.audio.output_switched"));
    }
    if let Some(cc_action) = classify_clickclick_action(&q) {
        let _ = crate::harness::layer5_safety::desktop_undo::record(
            home_dir,
            "clickclick",
            "ClickClick gestartet/gestoppt",
        );
        let cc_script = repo_root.join("scripts/clickclick/clickclick.sh");
        if cc_script.exists() {
            let _ = Command::new("niri")
                .args([
                    "msg",
                    "action",
                    "spawn",
                    "--",
                    "bash",
                    &cc_script.to_string_lossy(),
                    cc_action,
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let msg = match cc_action {
            "start" => "✓ Mechanische Tastatur-Klickgeräusche (ClickClick) aktiviert",
            "stop" => "✓ Mechanische Tastatur-Klickgeräusche (ClickClick) deaktiviert",
            _ => "✓ Mechanische Tastatur-Klickgeräusche (ClickClick) umgeschaltet",
        };
        actions.push(msg.to_string());
    }

    if !actions.is_empty() {
        return Ok(actions.join("\n\n"));
    }

    Err("Keine direkte Studio-Sofortaktion erkannt.".to_string())
}

#[cfg(test)]
pub(crate) use brightness::{
    pick_monitor_targets, pick_monitor_targets_with_context, BrightnessMode, OutputGeometry,
};

#[cfg(test)]
mod tests;
