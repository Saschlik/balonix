//! Propriozeption / Post-Action-Verify (ADR-0019, Phase 2).
//!
//! Deterministic sensor readback after mutating Takt-1/2 actions (`wpctl`, `wlsunset`,
//! `balonix_brightness.json`, PipeWire default sinks). Runs strictly at 0% GPU / 0% LLM
//! and downgrades blind `"✓ ..."` claims to `"⚠ ..."` with diagnostic details whenever
//! the real OS/hardware state diverges from the requested outcome.

use crate::harness::layer6_talents::connectivity::{parse_wpctl_sinks, AudioSinkEntry};
use crate::i18n::{t, t_args};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

const TOLERANCE_PCT: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyStatus {
    Verified,
    Mismatch,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyOutcome {
    pub sensor: String,
    pub status: VerifyStatus,
    pub expected: String,
    pub observed: String,
    pub note_de: String,
}

impl VerifyOutcome {
    fn verified(
        sensor: &str,
        expected: impl Into<String>,
        observed: impl Into<String>,
        note_de: impl Into<String>,
    ) -> Self {
        Self {
            sensor: sensor.to_string(),
            status: VerifyStatus::Verified,
            expected: expected.into(),
            observed: observed.into(),
            note_de: note_de.into(),
        }
    }

    fn mismatch(
        sensor: &str,
        expected: impl Into<String>,
        observed: impl Into<String>,
        note_de: impl Into<String>,
    ) -> Self {
        Self {
            sensor: sensor.to_string(),
            status: VerifyStatus::Mismatch,
            expected: expected.into(),
            observed: observed.into(),
            note_de: note_de.into(),
        }
    }

    fn unavailable(sensor: &str, expected: impl Into<String>) -> Self {
        Self {
            sensor: sensor.to_string(),
            status: VerifyStatus::Unavailable,
            expected: expected.into(),
            observed: "unavailable".to_string(),
            note_de: String::new(),
        }
    }
}

fn poll_until_verified<F>(
    initial_delay_ms: u64,
    retry_delays_ms: &[u64],
    mut eval: F,
) -> VerifyOutcome
where
    F: FnMut() -> VerifyOutcome,
{
    if std::env::var_os("BALONIX_SKIP_VERIFY_SLEEP").is_some() {
        return eval();
    }
    if initial_delay_ms > 0 {
        thread::sleep(Duration::from_millis(initial_delay_ms));
    }
    let mut outcome = eval();
    if outcome.status != VerifyStatus::Mismatch {
        return outcome;
    }
    for &delay_ms in retry_delays_ms {
        thread::sleep(Duration::from_millis(delay_ms));
        outcome = eval();
        if outcome.status != VerifyStatus::Mismatch {
            break;
        }
    }
    outcome
}

/// Parses `wpctl get-volume @DEFAULT_AUDIO_SINK@` output (e.g. `Volume: 0.65 [MUTED]`).
pub fn parse_wpctl_volume(stdout: &str) -> Option<(u8, bool)> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return None;
    }
    let is_muted = trimmed.contains("[MUTED]");
    let after_prefix = trimmed.strip_prefix("Volume:")?.trim();
    let num_token = after_prefix.split_whitespace().next()?;
    let raw: f64 = num_token.parse().ok()?;
    if !raw.is_finite() || raw < 0.0 {
        return None;
    }
    let pct = (raw * 100.0).round().clamp(0.0, 150.0) as u8;
    Some((pct, is_muted))
}

/// Evaluates an absolute volume target against a `wpctl` sensor reading (`±2%` tolerance).
pub fn evaluate_volume_set(expected_pct: u8, observed: Option<(u8, bool)>) -> VerifyOutcome {
    let expected = format!("{}%", expected_pct);
    let Some((obs_pct, is_muted)) = observed else {
        return VerifyOutcome::unavailable("wpctl_volume", expected);
    };
    let obs_str = if is_muted {
        format!("{}% [MUTED]", obs_pct)
    } else {
        format!("{}%", obs_pct)
    };
    let diff = obs_pct.abs_diff(expected_pct);
    if diff <= TOLERANCE_PCT {
        if is_muted && expected_pct > 0 {
            return VerifyOutcome::verified(
                "wpctl_volume",
                expected,
                obs_str,
                format!(
                    "Pegel {} % aktiv, Ausgang ist aber stummgeschaltet",
                    obs_pct
                ),
            );
        }
        return VerifyOutcome::verified("wpctl_volume", expected, obs_str, "");
    }
    VerifyOutcome::mismatch(
        "wpctl_volume",
        expected,
        obs_str,
        format!(
            "Ziel {} % erwartet, PipeWire meldet {} %",
            expected_pct, obs_pct
        ),
    )
}

/// Evaluates a relative volume step (`delta_sign > 0` louder, `< 0` quieter).
pub fn evaluate_volume_delta(
    before: Option<(u8, bool)>,
    delta_sign: i8,
    after: Option<(u8, bool)>,
) -> VerifyOutcome {
    let expected = if delta_sign >= 0 {
        "volume_increased"
    } else {
        "volume_decreased"
    };
    let Some((after_pct, _)) = after else {
        return VerifyOutcome::unavailable("wpctl_volume", expected);
    };
    let Some((before_pct, _)) = before else {
        return VerifyOutcome::verified("wpctl_volume", expected, format!("{}%", after_pct), "");
    };

    let ok = if delta_sign > 0 {
        after_pct > before_pct || (before_pct >= 100 && after_pct >= 100)
    } else if delta_sign < 0 {
        after_pct < before_pct || (before_pct == 0 && after_pct == 0)
    } else {
        true
    };

    if ok {
        VerifyOutcome::verified(
            "wpctl_volume",
            expected,
            format!("{}% -> {}%", before_pct, after_pct),
            "",
        )
    } else {
        VerifyOutcome::mismatch(
            "wpctl_volume",
            expected,
            format!("{}% -> {}%", before_pct, after_pct),
            t_args(
                "verify.volume.unchanged",
                &[
                    ("after", &after_pct.to_string()),
                    ("before", &before_pct.to_string()),
                ],
            ),
        )
    }
}

/// Evaluates a mute toggle by comparing before/after mute state.
pub fn evaluate_mute_toggle(
    before: Option<(u8, bool)>,
    after: Option<(u8, bool)>,
) -> VerifyOutcome {
    let Some((after_pct, after_muted)) = after else {
        return VerifyOutcome::unavailable("wpctl_mute", "mute_toggled");
    };
    let pct = after_pct.to_string();
    let state_label = if after_muted {
        t_args("verify.mute.state_muted", &[("pct", &pct)])
    } else {
        t_args("verify.mute.state_audible", &[("pct", &pct)])
    };
    if let Some((_, before_muted)) = before {
        if before_muted == after_muted {
            return VerifyOutcome::mismatch(
                "wpctl_mute",
                format!("muted={}", !before_muted),
                format!("muted={}", after_muted),
                t_args("verify.mute.unchanged", &[("state", &state_label)]),
            );
        }
    }
    VerifyOutcome::verified(
        "wpctl_mute",
        "mute_toggled",
        state_label.clone(),
        t_args("verify.mute.now", &[("state", &state_label)]),
    )
}

/// Evaluates whether the expected PipeWire sink became the active default sink.
pub fn evaluate_sink_switch(
    expected_id: u32,
    expected_name: &str,
    sinks_after: Option<&[AudioSinkEntry]>,
) -> VerifyOutcome {
    let Some(sinks) = sinks_after else {
        return VerifyOutcome::unavailable("wpctl_sink", expected_name);
    };
    if let Some(active) = sinks.iter().find(|s| s.is_default) {
        if active.id == expected_id || active.name == expected_name {
            return VerifyOutcome::verified("wpctl_sink", expected_name, &active.name, "");
        }
        return VerifyOutcome::mismatch(
            "wpctl_sink",
            expected_name,
            &active.name,
            format!(
                "Erwartet »{}«, aktiver Ausgang ist weiter »{}«",
                expected_name, active.name
            ),
        );
    }
    VerifyOutcome::mismatch(
        "wpctl_sink",
        expected_name,
        "none",
        "Kein aktiver Standard-Ausgang in PipeWire gefunden",
    )
}

/// Evaluates whether `wlsunset` matches the requested nightlight state.
pub fn evaluate_nightlight(expected_active: bool, observed_running: Option<bool>) -> VerifyOutcome {
    let expected = if expected_active {
        "wlsunset_running"
    } else {
        "wlsunset_stopped"
    };
    let Some(running) = observed_running else {
        return VerifyOutcome::unavailable("wlsunset", expected);
    };
    if running == expected_active {
        VerifyOutcome::verified("wlsunset", expected, expected, "")
    } else if expected_active {
        VerifyOutcome::mismatch(
            "wlsunset",
            expected,
            "stopped",
            t("verify.nightlight.not_running"),
        )
    } else {
        VerifyOutcome::mismatch(
            "wlsunset",
            expected,
            "running",
            t("verify.nightlight.still_running"),
        )
    }
}

/// Parses `balonix_brightness.json` written by `brightness_daemon.py`.
/// Schema: `{ "<PORT>": { "display_id": 1, "name": "...", "target": 50, "supported": true } }`.
pub fn parse_brightness_state(
    json_str: &str,
    target_ports: &[String],
) -> Option<Vec<(String, u8)>> {
    let parsed: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let obj = parsed.as_object()?;
    let want_all = target_ports.is_empty() || target_ports.iter().any(|p| p == "all");

    let mut out = Vec::new();
    for (port, info) in obj {
        if !want_all && !target_ports.iter().any(|t| t == port) {
            continue;
        }
        if let Some(target) = info.get("target").and_then(|v| v.as_u64()) {
            out.push((port.clone(), target.min(100) as u8));
        }
    }
    if out.is_empty() {
        None
    } else {
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Some(out)
    }
}

/// Evaluates monitor brightness targets against `balonix_brightness.json`.
pub fn evaluate_brightness_set(
    expected_pct: u8,
    observed: Option<Vec<(String, u8)>>,
) -> VerifyOutcome {
    let expected = format!("{}%", expected_pct);
    let Some(ports) = observed else {
        return VerifyOutcome::unavailable("brightness_state", expected);
    };
    let mismatches: Vec<String> = ports
        .iter()
        .filter(|(_, val)| val.abs_diff(expected_pct) > TOLERANCE_PCT)
        .map(|(port, val)| format!("{}={} %", port, val))
        .collect();
    if mismatches.is_empty() {
        let obs = ports
            .iter()
            .map(|(p, v)| format!("{}={}%", p, v))
            .collect::<Vec<_>>()
            .join(", ");
        VerifyOutcome::verified("brightness_state", expected, obs, "")
    } else {
        VerifyOutcome::mismatch("brightness_state", expected, mismatches.join(", "), {
            let values = mismatches.join(", ");
            let expected = expected_pct.to_string();
            t_args(
                "verify.brightness.mismatch",
                &[("values", &values), ("expected", &expected)],
            )
        })
    }
}

/// Formats an action confirmation line with the verification outcome.
pub fn format_verified_action(base_msg: &str, outcome: &VerifyOutcome) -> String {
    match outcome.status {
        VerifyStatus::Mismatch => {
            let trimmed = base_msg.strip_prefix("✓ ").unwrap_or(base_msg);
            t_args(
                "verify.action.check",
                &[("action", trimmed), ("note", &outcome.note_de)],
            )
        }
        VerifyStatus::Verified if !outcome.note_de.is_empty() => {
            format!("{} ({})", base_msg, outcome.note_de)
        }
        _ => base_msg.to_string(),
    }
}

pub fn probe_wpctl_volume() -> Option<(u8, bool)> {
    let wpctl = crate::harness::resolve_system_bin("wpctl");
    let out = Command::new(&wpctl)
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_wpctl_volume(&String::from_utf8_lossy(&out.stdout))
}

pub fn probe_wpctl_sinks() -> Option<Vec<AudioSinkEntry>> {
    let wpctl = crate::harness::resolve_system_bin("wpctl");
    let out = Command::new(&wpctl)
        .args(["status"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(parse_wpctl_sinks(&String::from_utf8_lossy(&out.stdout)))
}

pub fn probe_wlsunset_running(uid: &str) -> Option<bool> {
    let pgrep = crate::harness::resolve_system_bin("pgrep");
    let status = Command::new(&pgrep)
        .args(["-u", uid, "-x", "wlsunset"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    Some(status.success())
}

pub fn probe_brightness_state(
    runtime_dir: &str,
    target_ports: &[String],
) -> Option<Vec<(String, u8)>> {
    let state_path = Path::new(runtime_dir).join("balonix_brightness.json");
    let raw = fs::read_to_string(state_path).ok()?;
    parse_brightness_state(&raw, target_ports)
}

pub fn verify_volume_set(expected_pct: u8) -> VerifyOutcome {
    poll_until_verified(10, &[20, 50, 70], || {
        evaluate_volume_set(expected_pct, probe_wpctl_volume())
    })
}

pub fn verify_volume_delta(before: Option<(u8, bool)>, delta_sign: i8) -> VerifyOutcome {
    poll_until_verified(10, &[20, 50, 70], || {
        evaluate_volume_delta(before, delta_sign, probe_wpctl_volume())
    })
}

pub fn verify_mute_toggle(before: Option<(u8, bool)>) -> VerifyOutcome {
    poll_until_verified(10, &[20, 50, 70], || {
        evaluate_mute_toggle(before, probe_wpctl_volume())
    })
}

pub fn verify_sink_switch(expected_id: u32, expected_name: &str) -> VerifyOutcome {
    poll_until_verified(10, &[20, 50, 70], || {
        let sinks = probe_wpctl_sinks();
        evaluate_sink_switch(expected_id, expected_name, sinks.as_deref())
    })
}

pub fn verify_nightlight(uid: &str, expected_active: bool) -> VerifyOutcome {
    poll_until_verified(10, &[20, 50, 70], || {
        evaluate_nightlight(expected_active, probe_wlsunset_running(uid))
    })
}

pub fn verify_brightness_set_acked(
    runtime_dir: &str,
    target_ports: &[String],
    expected_pct: u8,
    socket_acked: bool,
) -> VerifyOutcome {
    let initial_delay_ms = if socket_acked { 0 } else { 15 };
    poll_until_verified(initial_delay_ms, &[15, 40, 80], || {
        evaluate_brightness_set(
            expected_pct,
            probe_brightness_state(runtime_dir, target_ports),
        )
    })
}

pub fn verify_brightness_set(
    runtime_dir: &str,
    target_ports: &[String],
    expected_pct: u8,
) -> VerifyOutcome {
    verify_brightness_set_acked(runtime_dir, target_ports, expected_pct, false)
}
