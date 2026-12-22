//! Studio, Aesthetics & Live Media Control (Talent: studio_media)

mod brightness;
mod classify;
mod volume_parse;

pub(crate) use brightness::{execute_brightness_with_context, parse_brightness_command};
pub use brightness::{resolve_dynamic_monitor_target, resolve_dynamic_monitor_targets};
use classify::mentions_appearance;
#[cfg(test)]
pub(crate) use classify::{classify_appearance_intent, AppearanceIntent};
#[cfg(not(test))]
use classify::{classify_appearance_intent, AppearanceIntent};
pub use classify::{
    classify_audio_mute, classify_clickclick_action, classify_dnd_action, classify_nightlight,
    has_studio_media_match, is_studio_reflex, AudioMuteAction, NightlightRequest,
};
use volume_parse::{parse_volume_fraction, parse_volume_number};

use crate::harness::post_verify;
use crate::i18n::{t, t_args};
use std::process::{Command, Stdio};

/// Execute `StudioMediaTalent` immediately (Zone Green — Live Designer Feedback!).
pub fn execute_studio_media(home_dir: &str, query: &str) -> Result<String, String> {
    let q = query.to_lowercase();
    let mut actions: Vec<String> = Vec::new();
    let mentions = mentions_appearance(&q);

    // 1. Hardware DDC/CI Monitor Brightness via /run/user/$UID/balonix_brightness.sock
    let mentions_monitor = q.contains("monitor")
        || q.contains("bildschirm")
        || q.contains("display")
        || q.contains("helligkeit")
        || q.contains("brightness")
        || q.contains("dimm");

    if mentions_monitor || (!mentions && (q.contains("heller") || q.contains("dunkler"))) {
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
    pick_monitor_targets, pick_monitor_targets_with_context, write_and_ack, BrightnessMode,
    OutputGeometry,
};

#[cfg(test)]
mod tests;
