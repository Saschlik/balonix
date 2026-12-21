//! ADR-0020 Wave-2 typed slot parsers: Connectivity, Time Tracker, Unit Calc & Read-Only Calendar/Notes.

use crate::harness::layer6_talents::calendar_web::CalendarWebIntent;
use crate::harness::layer6_talents::connectivity::ConnectivityIntent;
use crate::harness::layer6_talents::schedule;
use crate::harness::layer6_talents::time_tracker::TimeTrackerIntent;
use crate::harness::layer6_talents::unit_calc::{self, UnitCalcIntent};

fn split_words_alnum(q_low: &str) -> Vec<&str> {
    q_low
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .filter(|w| !w.is_empty())
        .collect()
}

fn has_enable_verb(words: &[&str]) -> bool {
    words.iter().any(|&w| {
        matches!(
            w,
            "an" | "ein"
                | "on"
                | "up"
                | "enable"
                | "aktiviere"
                | "aktivieren"
                | "anschalten"
                | "einschalten"
                | "anmachen"
        )
    })
}

fn has_disable_verb(words: &[&str]) -> bool {
    words.iter().any(|&w| {
        matches!(
            w,
            "aus"
                | "off"
                | "down"
                | "disable"
                | "deaktiviere"
                | "deaktivieren"
                | "ausschalten"
                | "ausmachen"
                | "trennen"
                | "disconnect"
                | "stop"
                | "stoppen"
        )
    })
}

fn has_status_verb(words: &[&str]) -> bool {
    words.iter().any(|&w| {
        matches!(
            w,
            "status" | "liste" | "list" | "info" | "anzeigen" | "zeig" | "zeige" | "geräte"
        )
    })
}

/// Parses connectivity, audio-output switching, mic-mute, and safe lock/suspend intents.
/// Destructive power verbs (`reboot`/`poweroff`) NEVER auto-dispatch here.
pub(super) fn parse_connectivity_clause(
    clause: &str,
    _semantic_favored: bool,
) -> Option<ConnectivityIntent> {
    let q_low = clause.trim().to_lowercase();
    if q_low.is_empty() || schedule::has_temporal_schedule_cue(&q_low) {
        return None;
    }

    let words = split_words_alnum(&q_low);
    if words.is_empty() {
        return None;
    }

    // Hard safety wall: never auto-execute reboot/shutdown directly.
    if words.iter().any(|&w| {
        matches!(
            w,
            "reboot" | "poweroff" | "shutdown" | "neustart" | "neustarten" | "herunterfahren"
        )
    }) {
        return None;
    }

    // 1. Safe session power actions (lock / standby only)
    if words.contains(&"sperrbildschirm")
        || ((words.contains(&"bildschirm")
            || words.contains(&"screen")
            || words.contains(&"sitzung"))
            && words
                .iter()
                .any(|&w| matches!(w, "sperren" | "sperre" | "sperr" | "lock")))
    {
        return Some(ConnectivityIntent::PowerLock);
    }
    if words
        .iter()
        .any(|&w| matches!(w, "standby" | "suspend" | "ruhezustand" | "sleep"))
        && !words
            .iter()
            .any(|&w| matches!(w, "timer" | "bildschirm" | "monitor" | "einstellung"))
    {
        return Some(ConnectivityIntent::PowerSuspend);
    }

    // 2. Microphone mute / unmute / toggle (explicit polarity before generic toggle)
    if words
        .iter()
        .any(|&w| matches!(w, "mikro" | "mikrofon" | "microphone" | "mic"))
    {
        let has_toggle = words.iter().any(|&w| matches!(w, "toggle" | "umschalten"));
        let has_mute = words.iter().any(|&w| {
            matches!(
                w,
                "stumm" | "stummschalten" | "stummschaltung" | "mute" | "muten"
            )
        });
        let has_unmute = words.iter().any(|&w| {
            matches!(w, "unmute" | "entstummen" | "freischalten" | "aufheben")
                || w.starts_with("entstumm")
        });
        let has_enable = has_enable_verb(&words);
        let has_disable = has_disable_verb(&words);

        if has_mute && has_toggle {
            return Some(ConnectivityIntent::AudioMicMute);
        }
        if has_unmute || (has_mute && has_disable) {
            return Some(ConnectivityIntent::AudioMicSet(false));
        }
        if has_enable && !has_mute && !has_disable {
            return Some(ConnectivityIntent::AudioMicSet(false));
        }
        if has_mute || (has_disable && !has_enable) {
            return Some(ConnectivityIntent::AudioMicSet(true));
        }
        if has_toggle {
            return Some(ConnectivityIntent::AudioMicMute);
        }
    }

    // 3. Bluetooth power / status
    if words.iter().any(|&w| matches!(w, "bluetooth" | "bt")) {
        if has_disable_verb(&words) && !has_enable_verb(&words) {
            return Some(ConnectivityIntent::BluetoothPower(false));
        }
        if has_enable_verb(&words) && !has_disable_verb(&words) {
            return Some(ConnectivityIntent::BluetoothPower(true));
        }
        if has_status_verb(&words) || words.len() == 1 {
            return Some(ConnectivityIntent::BluetoothStatus);
        }
    }

    // 4. WLAN / WiFi
    if words
        .iter()
        .any(|&w| matches!(w, "wlan" | "wifi" | "wi-fi"))
    {
        if has_disable_verb(&words) && !has_enable_verb(&words) {
            return Some(ConnectivityIntent::WifiSet(false));
        }
        if has_enable_verb(&words) && !has_disable_verb(&words) {
            return Some(ConnectivityIntent::WifiSet(true));
        }
        if has_status_verb(&words) || words.len() == 1 {
            return Some(ConnectivityIntent::NetworkStatus);
        }
    }

    // 5. VPN / WireGuard
    if words.iter().any(|&w| matches!(w, "vpn" | "wireguard")) {
        if has_disable_verb(&words) && !has_enable_verb(&words) {
            return Some(ConnectivityIntent::VpnToggle(false));
        }
        if has_enable_verb(&words) && !has_disable_verb(&words) {
            return Some(ConnectivityIntent::VpnToggle(true));
        }
        if has_status_verb(&words) || words.len() == 1 {
            return Some(ConnectivityIntent::VpnStatus);
        }
    }

    // 6. Audio output sink switch/list — never intercept volume adjustments!
    let has_volume_cue = words.iter().any(|&w| {
        matches!(
            w,
            "lauter" | "leiser" | "lautstärke" | "lautstaerke" | "volume" | "prozent"
        )
    }) || q_low.contains('%');
    let has_output_noun = words.iter().any(|&w| {
        matches!(
            w,
            "audioausgang"
                | "ausgang"
                | "ausgabe"
                | "output"
                | "sink"
                | "sinks"
                | "audiogerät"
                | "wiedergabegerät"
        )
    }) || (words
        .iter()
        .any(|&w| matches!(w, "audio" | "ton" | "sound"))
        && words.iter().any(|&w| {
            matches!(
                w,
                "wechseln" | "wechsel" | "umschalten" | "nächster" | "nächste" | "next" | "switch"
            )
        }));

    if has_output_noun && !has_volume_cue {
        if words.iter().any(|&w| {
            matches!(
                w,
                "wechseln"
                    | "wechsel"
                    | "umschalten"
                    | "nächster"
                    | "nächste"
                    | "next"
                    | "switch"
                    | "cycle"
            )
        }) {
            return Some(ConnectivityIntent::AudioOutputNext);
        }
        if has_status_verb(&words) {
            return Some(ConnectivityIntent::AudioOutputList);
        }
    }

    None
}

/// Parses project `time_tracker` commands without colliding with `clock_app` kitchen timers.
pub(super) fn parse_time_tracker_clause(
    clause: &str,
    semantic_favored: bool,
) -> Option<TimeTrackerIntent> {
    let q_low = clause.trim().to_lowercase();
    if q_low.is_empty() || schedule::has_temporal_schedule_cue(&q_low) {
        return None;
    }

    let has_explicit_tracker = q_low.contains("zeiterfassung")
        || q_low.contains("zeit erfassung")
        || q_low.contains("projekt-timer")
        || q_low.contains("projekttimer")
        || q_low.contains("projekt timer")
        || q_low.contains("arbeitszeit")
        || q_low.contains("arbeits zeit")
        || q_low.contains("stempeluhr")
        || q_low.contains("stempel uhr")
        || q_low.contains("time tracker")
        || q_low.contains("time-tracker");

    let words = split_words_alnum(&q_low);
    let has_project_semantic = semantic_favored && words.contains(&"projekt");
    if !has_explicit_tracker && !has_project_semantic {
        return None;
    }

    if words.iter().any(|&w| {
        matches!(
            w,
            "stop" | "stopp" | "stoppe" | "stoppen" | "beende" | "beenden" | "anhalten"
        )
    }) {
        return Some(TimeTrackerIntent::Stop);
    }

    if words.iter().any(|&w| {
        matches!(
            w,
            "bericht" | "report" | "auswertung" | "übersicht" | "stunden" | "export"
        )
    }) {
        return Some(TimeTrackerIntent::Report {
            project_filter: None,
        });
    }

    if words
        .iter()
        .any(|&w| matches!(w, "status" | "läuft" | "laeuft" | "aktiv"))
    {
        return Some(TimeTrackerIntent::Status);
    }

    let has_start = words.iter().any(|&w| {
        matches!(
            w,
            "start" | "starte" | "starten" | "begin" | "beginne" | "beginnen" | "erfasse"
        )
    });
    if !has_start {
        return None;
    }

    let orig_tokens: Vec<&str> = clause.split_whitespace().collect();
    let mut target_minutes: Option<u32> = None;
    let enable_focus = words.iter().any(|&w| matches!(w, "fokus" | "focus"));

    let mut project_tokens: Vec<&str> = Vec::new();
    let mut skip_next = false;
    for (idx, &tok) in orig_tokens.iter().enumerate() {
        if skip_next {
            skip_next = false;
            continue;
        }
        let clean = tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
        let low = clean.to_lowercase();
        if low.is_empty() {
            continue;
        }
        if let Ok(mins) = low.parse::<u32>() {
            let next_low = orig_tokens
                .get(idx + 1)
                .map(|n| n.trim_end_matches('.').to_lowercase())
                .unwrap_or_default();
            if matches!(next_low.as_str(), "m" | "min" | "minute" | "minuten") && mins > 0 {
                target_minutes = Some(mins);
                skip_next = true;
                continue;
            }
        }
        let is_boilerplate = matches!(
            low.as_str(),
            "zeiterfassung"
                | "projekt-timer"
                | "projekttimer"
                | "arbeitszeit"
                | "stempeluhr"
                | "time"
                | "tracker"
                | "time-tracker"
                | "start"
                | "starte"
                | "starten"
                | "begin"
                | "beginne"
                | "beginnen"
                | "für"
                | "fuer"
                | "for"
                | "projekt"
                | "project"
                | "auf"
                | "mit"
                | "fokus"
                | "focus"
                | "bitte"
                | "mal"
                | "den"
                | "die"
                | "das"
        );
        if !is_boilerplate {
            project_tokens.push(clean);
        }
    }

    let project = project_tokens.join(" ");
    if project.is_empty() {
        return None;
    }

    Some(TimeTrackerIntent::Start {
        project,
        target_minutes,
        enable_focus,
    })
}

mod unit_calc_parse;
pub(super) use unit_calc_parse::{
    parse_calendar_clause, parse_desktop_vector_os_clause, parse_display_power_off_clause,
    parse_media_playback_clause, parse_unit_calc_clause,
};
