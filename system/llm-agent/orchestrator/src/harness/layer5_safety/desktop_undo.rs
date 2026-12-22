//! Lokaler Desktop-Zustands-Undo-Stapel (Live-Aktionen statt Dateien).
//!
//! Ergänzt den [`ZeroCostUndoManager`](super::ZeroCostUndoManager) (Btrfs-Datei-Snapshots):
//! dieser Stapel sichert **Vorher-Zustände** von Live-Desktop-Fähigkeiten
//! (Helligkeit, Nachtlicht, Audio, Mikrofon, DND, ClickClick, Bluetooth, WLAN/VPN, Szene)
//! und stellt sie bei „rückgängig" exakt wieder her.
//!
//! - Zeitordnung: Einträge tragen `epoch`; der Stufe-0-Undo-Reflex vergleicht sie mit
//!   `UndoTransaction::timestamp_epoch` und macht das jeweils neuere rückgängig.
//! - Kein stilles Scheitern: Liefert eine Fähigkeit keinen messbaren Zustand
//!   (z. B. DND ohne CLI), wird **kein** Eintrag erzeugt.
//! - Rein lokal: `$HOME/.local/share/balonix/state/desktop_undo.json`, 0600, max. 25 Einträge.

use super::state_io;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::harness::resolve_system_bin;

const MAX_ENTRIES: usize = 25;
const CMD_TIMEOUT: Duration = Duration::from_secs(3);
static DU_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DesktopUndoEntry {
    pub id: String,
    pub epoch: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch_ms: Option<u64>,
    pub kind: String,
    pub summary: String,
    pub before: Value,
}

impl DesktopUndoEntry {
    pub fn epoch_millis(&self) -> u64 {
        self.epoch_ms
            .unwrap_or_else(|| self.epoch.saturating_mul(1000))
    }
}

#[derive(Debug, Clone)]
pub struct DesktopUndoStack {
    path: PathBuf,
}

fn run_cmd(cmd: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.take(1024 * 1024).read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + CMD_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return None;
            }
        }
    };
    let buf = reader.join().ok()?;
    if !status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&buf).trim().to_string())
}

impl DesktopUndoStack {
    pub fn new(home_dir: &str) -> Self {
        let dir = PathBuf::from(home_dir).join(".local/share/balonix/state");
        let _ = fs::create_dir_all(&dir);
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
        Self {
            path: dir.join("desktop_undo.json"),
        }
    }

    fn lock_path(&self) -> PathBuf {
        self.path.with_extension("lock")
    }

    fn load_unlocked(&self) -> Vec<DesktopUndoEntry> {
        if fs::symlink_metadata(&self.path).is_err() {
            return Vec::new();
        }
        let Ok(raw) = state_io::read_no_follow(&self.path) else {
            return Vec::new();
        };
        match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => {
                state_io::preserve_corrupt_file(&self.path);
                Vec::new()
            }
        }
    }

    pub fn load(&self) -> Vec<DesktopUndoEntry> {
        self.load_unlocked()
    }

    fn save_unlocked(&self, entries: &[DesktopUndoEntry]) -> Result<(), String> {
        let txt = serde_json::to_string_pretty(entries)
            .map_err(|e| format!("Desktop-Undo serialisieren fehlgeschlagen: {}", e))?;
        state_io::atomic_write_private(&self.path, txt.as_bytes())
    }

    pub fn len(&self) -> usize {
        self.load().len()
    }

    pub fn is_empty(&self) -> bool {
        self.load().is_empty()
    }

    /// Legt den Vorher-Zustand atomar und gesperrt ab (Sekunden-`epoch` + Millisekunden-`epoch_ms`).
    pub fn push(&self, kind: &str, summary: &str, before: Value) -> Result<(), String> {
        state_io::with_file_lock(&self.lock_path(), || {
            let mut entries = self.load_unlocked();
            let ms = state_io::now_epoch_millis();
            let seq = DU_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            entries.push(DesktopUndoEntry {
                id: format!("du_{}_{}", ms, seq),
                epoch: ms / 1000,
                epoch_ms: Some(ms),
                kind: kind.to_string(),
                summary: summary.to_string(),
                before,
            });
            if entries.len() > MAX_ENTRIES {
                let drop = entries.len() - MAX_ENTRIES;
                entries.drain(0..drop);
            }
            self.save_unlocked(&entries)
        })?
    }

    pub fn peek(&self) -> Option<DesktopUndoEntry> {
        self.load().pop()
    }

    pub fn pop_last(&self) -> Option<DesktopUndoEntry> {
        state_io::with_file_lock(&self.lock_path(), || {
            let mut entries = self.load_unlocked();
            let last = entries.pop()?;
            if self.save_unlocked(&entries).is_err() {
                return None;
            }
            Some(last)
        })
        .ok()
        .flatten()
    }
}

// ── Zustände lesen ──────────────────────────────────────────────────────────

pub(crate) fn parse_wpctl_volume(raw: &str) -> Option<(f64, bool)> {
    // "Volume: 0.50 [MUTED]"
    let rest = raw.trim().strip_prefix("Volume:")?;
    let muted = rest.contains("[MUTED]");
    let vol = rest.split_whitespace().next()?.parse::<f64>().ok()?;
    Some((vol, muted))
}

pub(crate) fn parse_powered(raw: &str) -> Option<bool> {
    // bluetoothctl show: "Powered: yes"
    raw.lines().find_map(|l| {
        l.trim()
            .strip_prefix("Powered:")
            .map(|v| v.trim().eq_ignore_ascii_case("yes"))
    })
}

pub(crate) fn parse_nmcli_radio(raw: &str) -> Option<bool> {
    match raw.trim().to_lowercase().as_str() {
        "enabled" | "on" | "yes" => Some(true),
        "disabled" | "off" | "no" => Some(false),
        _ => None,
    }
}

pub(crate) fn parse_active_vpns(raw: &str) -> Vec<String> {
    raw.lines()
        .filter_map(|l| {
            let mut it = l.split(':');
            let name = it.next()?.trim();
            let ctype = it.next()?.trim();
            let state = it.next()?.trim();
            (matches!(ctype, "vpn" | "wireguard") && state == "activated").then(|| name.to_string())
        })
        .collect()
}

pub(crate) fn parse_nightlight_cmdline(cmdline: &str) -> Option<u16> {
    let parts: Vec<&str> = cmdline.split('\0').filter(|p| !p.is_empty()).collect();
    let idx = parts.iter().position(|p| *p == "-t")?;
    parts.get(idx + 1)?.parse::<u16>().ok()
}

fn capture_wpctl(target: &str) -> Option<Value> {
    let raw = run_cmd(&resolve_system_bin("wpctl"), &["get-volume", target])?;
    let (volume, muted) = parse_wpctl_volume(&raw)?;
    Some(json!({"target": target, "volume": volume, "muted": muted}))
}

fn capture_brightness() -> Option<Value> {
    let path = std::path::Path::new(&crate::harness::get_user_runtime_dir())
        .join("balonix_brightness.json");
    let raw = fs::read_to_string(path).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let mut ports = Map::new();
    for (port, info) in v.as_object()? {
        if info
            .get("supported")
            .and_then(Value::as_bool)
            .unwrap_or(true)
        {
            if let Some(target) = info.get("target").and_then(Value::as_u64) {
                ports.insert(port.clone(), json!(target));
            }
        }
    }
    if ports.is_empty() {
        return None;
    }
    Some(json!({"ports": ports}))
}

fn capture_nightlight() -> Value {
    match run_cmd(&resolve_system_bin("pgrep"), &["-x", "wlsunset"]) {
        Some(pids) => {
            let pid = pids.lines().next().unwrap_or("").trim().to_string();
            let temp = fs::read(format!("/proc/{}/cmdline", pid))
                .ok()
                .and_then(|raw| parse_nightlight_cmdline(&String::from_utf8_lossy(&raw)));
            json!({"active": true, "temp": temp})
        }
        None => json!({"active": false, "temp": null}),
    }
}

fn capture_dnd(home_dir: &str) -> Option<Value> {
    let script = crate::harness::resolve_balonix_root(home_dir).join("configs/astal/astal-ipc.sh");
    if !script.exists() {
        return None;
    }
    let raw = run_cmd("bash", &[script.to_string_lossy().as_ref(), "get-dnd"])?;
    Some(json!({"raw": raw}))
}

fn capture_clickclick() -> Value {
    let running = run_cmd(&resolve_system_bin("pgrep"), &["-f", "clickclickd"]).is_some();
    json!({"running": running})
}

fn capture_bluetooth() -> Option<Value> {
    let raw = run_cmd(&resolve_system_bin("bluetoothctl"), &["show"])?;
    Some(json!({"powered": parse_powered(&raw)?}))
}

fn capture_wifi() -> Option<Value> {
    let raw = run_cmd(&resolve_system_bin("nmcli"), &["radio", "wifi"])?;
    Some(json!({"enabled": parse_nmcli_radio(&raw)?}))
}

fn capture_vpn() -> Option<Value> {
    let raw = run_cmd(
        &resolve_system_bin("nmcli"),
        &[
            "-t",
            "-f",
            "NAME,TYPE,STATE",
            "connection",
            "show",
            "--active",
        ],
    )?;
    Some(json!({"active": parse_active_vpns(&raw)}))
}

const SCENE_PARTS: [&str; 5] = ["audio", "mic", "brightness", "nightlight", "dnd"];

/// Liest den aktuellen Zustand einer Fähigkeit. `None` = nicht messbar.
pub fn capture(home_dir: &str, kind: &str) -> Option<Value> {
    match kind {
        "audio" => capture_wpctl("@DEFAULT_SINK@"),
        "mic" => capture_wpctl("@DEFAULT_AUDIO_SOURCE@"),
        "brightness" => capture_brightness(),
        "nightlight" => Some(capture_nightlight()),
        "dnd" => capture_dnd(home_dir),
        "clickclick" => Some(capture_clickclick()),
        "bluetooth" => capture_bluetooth(),
        "wifi" => capture_wifi(),
        "vpn" => capture_vpn(),
        "scene" => {
            let mut parts = Map::new();
            for part in SCENE_PARTS {
                if let Some(v) = capture(home_dir, part) {
                    parts.insert(part.to_string(), v);
                }
            }
            (!parts.is_empty()).then(|| json!({"parts": parts}))
        }
        _ => None,
    }
}

/// Sichert den Vorher-Zustand (falls messbar) vor einer Live-Aktion.
pub fn record(home_dir: &str, kind: &str, summary: &str) -> bool {
    match capture(home_dir, kind) {
        Some(before) => DesktopUndoStack::new(home_dir)
            .push(kind, summary, before)
            .is_ok(),
        None => false,
    }
}

/// Wie [`record`], leitet das Home aus `$HOME` ab (für Stellen ohne `home_dir`-Parameter).
pub fn record_for_user(kind: &str, summary: &str) -> bool {
    let home = std::env::var("HOME").unwrap_or_default();
    if home.is_empty() {
        return false;
    }
    record(&home, kind, summary)
}

// ── Zustände wiederherstellen ───────────────────────────────────────────────

fn send_brightness(port: &str, pct: u64) -> Result<String, String> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    let sock = format!(
        "{}/balonix_brightness.sock",
        crate::harness::get_user_runtime_dir()
    );
    let mut stream = UnixStream::connect(&sock)
        .map_err(|e| format!("Helligkeits-Daemon nicht erreichbar ({}): {}", sock, e))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(500)));
    stream
        .write_all(format!("SET {} {}\n", port, pct).as_bytes())
        .map_err(|e| e.to_string())?;
    let mut buf = [0u8; 64];
    let n = stream
        .read(&mut buf)
        .map_err(|e| format!("Helligkeits-Antwort konnte nicht gelesen werden: {}", e))?;
    if n == 0 {
        return Err("Helligkeits-Daemon schloss die Verbindung ohne Antwort (EOF).".to_string());
    }
    let resp = String::from_utf8_lossy(&buf[..n]).trim().to_string();
    if !resp.starts_with("OK") {
        return Err(format!("Helligkeits-Daemon lehnte ab: {}", resp));
    }
    Ok(format!("{} auf {} %", port, pct))
}

fn restore_brightness(before: &Value) -> Result<String, String> {
    let ports = before
        .get("ports")
        .and_then(Value::as_object)
        .ok_or_else(|| "Kein Helligkeits-Zustand gesichert.".to_string())?;
    let mut done = Vec::new();
    for (port, target) in ports {
        let pct = target.as_u64().unwrap_or(0);
        done.push(send_brightness(port, pct)?);
    }
    Ok(format!("Helligkeit zurück: {}", done.join(", ")))
}

/// Führt Kommandos aus (testbar durch einen Fake-Runner ersetzbar).
/// Sammelt fehlgeschlagene Kommandos: kein stiller Erfolg mehr.
pub(crate) fn restore_commands_with<F>(
    home_dir: &str,
    entry: &DesktopUndoEntry,
    run: &mut F,
) -> Result<String, String>
where
    F: FnMut(&str, &[&str]) -> Option<String>,
{
    let mut failures: Vec<String> = Vec::new();
    let mut tracked = |cmd: &str, args: &[&str]| -> Option<String> {
        let res = run(cmd, args);
        if res.is_none() {
            failures.push(format!("{} {}", cmd, args.join(" ")));
        }
        res
    };
    match restore_commands_inner(home_dir, entry, &mut tracked) {
        Ok(msg) if failures.is_empty() => Ok(msg),
        Ok(msg) => Err(format!(
            "{} - aber fehlgeschlagen: {}",
            msg,
            failures.join(", ")
        )),
        Err(e) => Err(e),
    }
}

fn restore_commands_inner<F>(
    home_dir: &str,
    entry: &DesktopUndoEntry,
    run: &mut F,
) -> Result<String, String>
where
    F: FnMut(&str, &[&str]) -> Option<String>,
{
    let b = &entry.before;
    let repo = crate::harness::resolve_balonix_root(home_dir);
    match entry.kind.as_str() {
        "audio" | "mic" => {
            let target = b
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or("@DEFAULT_SINK@");
            let volume = b.get("volume").and_then(Value::as_f64).unwrap_or(1.0);
            let muted = b.get("muted").and_then(Value::as_bool).unwrap_or(false);
            let wpctl = resolve_system_bin("wpctl");
            run(&wpctl, &["set-mute", target, if muted { "1" } else { "0" }]);
            run(
                &wpctl,
                &["set-volume", "-l", "1.0", target, &format!("{:.2}", volume)],
            );
            Ok(format!(
                "{} zurück (Lautstärke {:.0} %, {})",
                target,
                volume * 100.0,
                if muted { "stumm" } else { "laut" }
            ))
        }
        "nightlight" => {
            let active = b.get("active").and_then(Value::as_bool).unwrap_or(false);
            let temp = b.get("temp").and_then(Value::as_u64);
            if active && temp.is_none() {
                // Nicht killen, was wir nicht wiederherstellen können.
                return Err(
                    "Nachtlicht lief, aber die Temperatur war nicht lesbar - nichts geändert."
                        .to_string(),
                );
            }
            let uid = crate::engine::ipc::current_uid()
                .ok_or_else(|| "Benutzer-UID nicht ermittelbar.".to_string())?
                .to_string();
            if active {
                let pkill = resolve_system_bin("pkill");
                run(&pkill, &["-u", uid.as_str(), "-x", "wlsunset"]);
                let temp = temp.unwrap_or(3200);
                let temp_s = temp.to_string();
                let hi_s = (temp + 1).to_string();
                run(
                    &resolve_system_bin("niri"),
                    &[
                        "msg",
                        "action",
                        "spawn",
                        "--",
                        "wlsunset",
                        "-t",
                        temp_s.as_str(),
                        "-T",
                        hi_s.as_str(),
                    ],
                );
                Ok(format!("Nachtlicht wiederhergestellt ({} K)", temp))
            } else {
                Ok("Nachtlicht war vorher aus - nichts zu tun".to_string())
            }
        }
        "dnd" => {
            let raw = b
                .get("raw")
                .and_then(Value::as_str)
                .unwrap_or("off")
                .to_lowercase();
            let on = matches!(raw.as_str(), "on" | "true" | "1" | "yes");
            let script = repo.join("configs/astal/astal-ipc.sh");
            run(
                "bash",
                &[
                    script.to_string_lossy().as_ref(),
                    "set-dnd",
                    if on { "on" } else { "off" },
                ],
            );
            Ok(format!(
                "Nicht-stören zurückgesetzt ({})",
                if on { "an" } else { "aus" }
            ))
        }
        "clickclick" => {
            let running = b.get("running").and_then(Value::as_bool).unwrap_or(false);
            let script = repo.join("scripts/clickclick/clickclick.sh");
            run(
                "bash",
                &[
                    script.to_string_lossy().as_ref(),
                    if running { "start" } else { "stop" },
                ],
            );
            Ok(format!(
                "ClickClick {}",
                if running { "gestartet" } else { "gestoppt" }
            ))
        }
        "bluetooth" => {
            let on = b.get("powered").and_then(Value::as_bool).unwrap_or(false);
            let bt = resolve_system_bin("bluetoothctl");
            run(&bt, &["power", if on { "on" } else { "off" }]);
            Ok(format!("Bluetooth {}", if on { "an" } else { "aus" }))
        }
        "wifi" => {
            let on = b.get("enabled").and_then(Value::as_bool).unwrap_or(true);
            let nm = resolve_system_bin("nmcli");
            run(&nm, &["radio", "wifi", if on { "on" } else { "off" }]);
            Ok(format!("WLAN-Funk {}", if on { "an" } else { "aus" }))
        }
        "vpn" => {
            let nm = resolve_system_bin("nmcli");
            let wanted: Vec<String> = b
                .get("active")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let now = run(
                &nm,
                &[
                    "-t",
                    "-f",
                    "NAME,TYPE,STATE",
                    "connection",
                    "show",
                    "--active",
                ],
            )
            .map(|s| parse_active_vpns(&s))
            .unwrap_or_default();
            for name in &now {
                if !wanted.contains(name) {
                    run(&nm, &["connection", "down", name]);
                }
            }
            for name in &wanted {
                run(&nm, &["connection", "up", name]);
            }
            Ok(format!("VPN-Zustand zurück ({} aktiv)", wanted.len()))
        }
        "scene" => {
            let parts = b
                .get("parts")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let mut msgs = Vec::new();
            let mut errs = Vec::new();
            for (kind, before) in parts {
                let sub = DesktopUndoEntry {
                    id: entry.id.clone(),
                    epoch: entry.epoch,
                    epoch_ms: entry.epoch_ms,
                    kind: kind.clone(),
                    summary: entry.summary.clone(),
                    before,
                };
                // Best-effort: alle Teile versuchen, Fehler aggregiert melden.
                match restore_with(home_dir, &sub) {
                    Ok(m) => msgs.push(m),
                    Err(e) => errs.push(format!("{}: {}", kind, e)),
                }
            }
            if errs.is_empty() {
                Ok(format!("Szene zurück ({} Teile)", msgs.len()))
            } else {
                Err(format!(
                    "Szene teilweise zurück ({} ok, {} fehlgeschlagen): {}",
                    msgs.len(),
                    errs.len(),
                    errs.join("; ")
                ))
            }
        }
        other => Err(format!("Unbekannte Undo-Art: {}", other)),
    }
}

/// Stellt den gesicherten Zustand wieder her (echte Kommandos).
pub fn restore_with(home_dir: &str, entry: &DesktopUndoEntry) -> Result<String, String> {
    if entry.kind == "brightness" {
        return restore_brightness(&entry.before);
    }
    restore_commands_with(home_dir, entry, &mut run_cmd)
}

/// Macht den letzten Desktop-Eintrag rückgängig.
/// Der Eintrag wird erst NACH erfolgreichem Restore entfernt (kein verlorener Undo-Punkt).
pub fn undo_last(home_dir: &str) -> Result<String, String> {
    let stack = DesktopUndoStack::new(home_dir);
    let entry = stack
        .peek()
        .ok_or_else(|| "Kein Desktop-Rückgängig-Punkt auf dem Stapel.".to_string())?;
    let what = restore_with(home_dir, &entry)?;
    stack.pop_last();
    Ok(format!("↺ Rückgängig: »{}« - {}", entry.summary, what))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: &str, before: Value) -> DesktopUndoEntry {
        DesktopUndoEntry {
            id: "t".into(),
            epoch: 1,
            epoch_ms: Some(1000),
            kind: kind.into(),
            summary: "test".into(),
            before,
        }
    }

    #[test]
    fn parses_external_state() {
        assert_eq!(
            parse_wpctl_volume("Volume: 0.50 [MUTED]"),
            Some((0.5, true))
        );
        assert_eq!(parse_wpctl_volume("Volume: 0.15"), Some((0.15, false)));
        assert_eq!(parse_wpctl_volume("kaputt"), None);
        assert_eq!(parse_powered("Powered: yes\nDiscoverable: no"), Some(true));
        assert_eq!(parse_powered("Powered: no"), Some(false));
        assert_eq!(parse_nmcli_radio("enabled"), Some(true));
        assert_eq!(parse_nmcli_radio("disabled"), Some(false));
        assert_eq!(
            parse_active_vpns(
                "Arbeit:vpn:activated\nWG:wireguard:activated\nLAN:ethernet:activated"
            ),
            vec!["Arbeit".to_string(), "WG".to_string()]
        );
        assert_eq!(
            parse_nightlight_cmdline("/bin/wlsunset\u{0}-t\u{0}3200\u{0}-T\u{0}3201\u{0}"),
            Some(3200)
        );
        assert_eq!(
            parse_nightlight_cmdline("/bin/wlsunset\u{0}-T\u{0}6500\u{0}"),
            None
        );
    }

    #[test]
    fn stack_is_lifo_and_bounded() {
        let tmp = std::env::temp_dir().join(format!("desktop-undo-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let home = tmp.to_string_lossy().to_string();
        let stack = DesktopUndoStack::new(&home);
        assert!(stack.peek().is_none());
        for i in 0..30 {
            stack
                .push("audio", &format!("a{}", i), json!({"i": i}))
                .unwrap();
        }
        assert_eq!(stack.len(), MAX_ENTRIES);
        let last = stack.pop_last().unwrap();
        assert_eq!(last.before["i"], 29);
        assert_eq!(stack.len(), MAX_ENTRIES - 1);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn failed_restore_keeps_the_undo_entry() {
        let tmp = std::env::temp_dir().join(format!("desktop-undo-retain-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let home = tmp.to_string_lossy().to_string();
        let stack = DesktopUndoStack::new(&home);
        stack
            .push("unbekannte-art", "kaputt", json!({"x": 1}))
            .unwrap();
        assert!(undo_last(&home).is_err());
        assert_eq!(
            stack.len(),
            1,
            "Eintrag darf bei Fehlschlag nicht verloren gehen"
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn restore_reports_failed_commands_instead_of_success() {
        let mut failing = |_cmd: &str, _args: &[&str]| None;
        let err = restore_commands_with(
            "/tmp",
            &entry("bluetooth", json!({"powered": true})),
            &mut failing,
        )
        .unwrap_err();
        assert!(err.contains("fehlgeschlagen"), "{}", err);
    }

    #[test]
    fn restore_emits_exact_inverse_commands() {
        let mut calls: Vec<(String, Vec<String>)> = Vec::new();
        {
            let mut fake = |cmd: &str, args: &[&str]| {
                calls.push((
                    cmd.to_string(),
                    args.iter().map(|s| s.to_string()).collect(),
                ));
                Some(String::new())
            };
            restore_commands_with(
                "/home/user",
                &entry(
                    "audio",
                    json!({"target": "@DEFAULT_SINK@", "volume": 0.5, "muted": true}),
                ),
                &mut fake,
            )
            .unwrap();
        }
        let wpctl = resolve_system_bin("wpctl");
        assert_eq!(
            calls[0],
            (
                wpctl.clone(),
                vec!["set-mute".into(), "@DEFAULT_SINK@".into(), "1".into()]
            )
        );
        assert_eq!(calls[1].0, wpctl);
        assert_eq!(
            calls[1].1,
            vec!["set-volume", "-l", "1.0", "@DEFAULT_SINK@", "0.50"]
        );

        calls.clear();
        {
            let mut fake = |cmd: &str, args: &[&str]| {
                calls.push((
                    cmd.to_string(),
                    args.iter().map(|s| s.to_string()).collect(),
                ));
                Some(String::new())
            };
            restore_commands_with(
                "/home/user",
                &entry("bluetooth", json!({"powered": false})),
                &mut fake,
            )
            .unwrap();
        }
        assert_eq!(calls[0].1, vec!["power", "off"]);
    }
}

/// Property-based regression tests for restore honesty (fixes 4b8c4738,
/// 323f9b0a): a restore may only report success when every command succeeded,
/// and it must never kill a service it cannot bring back.
#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::prelude::*;

    fn entry(kind: &str, before: Value) -> DesktopUndoEntry {
        DesktopUndoEntry {
            id: "prop".into(),
            epoch: 0,
            epoch_ms: Some(0),
            kind: kind.into(),
            summary: "prop".into(),
            before,
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// For an arbitrary success/failure pattern of the underlying commands:
        /// Err iff at least one executed command failed, and the error names it.
        #[test]
        fn prop_restore_reports_any_failed_command(outcomes in prop::collection::vec(any::<bool>(), 1..8)) {
            let mut calls = 0usize;
            let mut results = outcomes.clone().into_iter();
            let mut run = |_cmd: &str, _args: &[&str]| -> Option<String> {
                let ok = results.next().unwrap_or(true);
                calls += 1;
                if ok { Some("ok".into()) } else { None }
            };
            let res = restore_commands_with(
                "/tmp",
                &entry("bluetooth", json!({"powered": true})),
                &mut run,
            );
            let any_fail = outcomes.iter().take(calls).any(|ok| !ok);
            prop_assert_eq!(res.is_err(), any_fail, "res={:?} outcomes={:?}", res, outcomes);
            if let Err(e) = res {
                prop_assert!(e.contains("fehlgeschlagen"), "{}", e);
            }
        }

        /// Nightlight: if it was active but the temperature is unreadable, do
        /// NOT kill it (nothing may be run). Otherwise restore exactly when it
        /// was active.
        #[test]
        fn prop_nightlight_never_kills_what_it_cannot_restore(
            active in any::<bool>(),
            temp in prop::option::of(1u64..=6500u64),
        ) {
            let mut calls: Vec<String> = Vec::new();
            {
                let mut run = |cmd: &str, args: &[&str]| -> Option<String> {
                    calls.push(format!("{} {}", cmd, args.join(" ")));
                    Some("ok".into())
                };
                let mut before = json!({"active": active});
                if let Some(t) = temp { before["temp"] = json!(t); }
                let res = restore_commands_with("/tmp", &entry("nightlight", before), &mut run);
                if active && temp.is_none() {
                    prop_assert!(res.is_err());
                    prop_assert!(calls.is_empty(), "killed nightlight without restore value: {:?}", calls);
                } else if active {
                    prop_assert!(res.is_ok());
                    prop_assert!(!calls.is_empty());
                } else {
                    prop_assert!(res.is_ok());
                    prop_assert!(calls.is_empty());
                }
            }
        }
    }
}
