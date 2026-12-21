//! Konnektivitäts-, Audio-Ausgabe- & Energie-Talent (`connectivity_power`)
//!
//! Hardware-agnostische Steuerung von PipeWire-Audio-Ausgängen (`wpctl`),
//! Bluetooth (`bluetoothctl`), Netzwerk/WLAN/VPN (`nmcli`) und Sitzungs-Energie (`loginctl`/`systemctl`).

use crate::harness::layer5_safety::SafetyCage;
use crate::harness::post_verify;
use std::process::Command;

/// Strukturierte Absicht für Geräte-, Verbindungs- und Power-Steuerung (ADR-0014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectivityIntent {
    AudioOutputList,
    AudioOutputNext,
    AudioOutputSet(String),
    AudioSurroundList,
    AudioSurroundSet(String),
    AudioMicSet(bool),
    AudioMicMute,
    BluetoothStatus,
    BluetoothPower(bool),
    BluetoothConnect(String),
    BluetoothDisconnect(String),
    NetworkStatus,
    WifiSet(bool),
    VpnStatus,
    VpnToggle(bool),
    PowerLock,
    PowerSuspend,
    PowerRequestConfirm(String),
    PowerConfirmed(String),
}

impl ConnectivityIntent {
    /// Parst `[ACTION:audio ...]`, `[ACTION:bluetooth ...]`, `[ACTION:network ...]`, `[ACTION:power ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Self> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let parts: Vec<&str> = trimmed.split_whitespace().collect();

        if lower.starts_with("audio output") {
            let arg = trimmed.get("audio output".len()..).unwrap_or("").trim();
            return match arg.to_lowercase().as_str() {
                "" | "list" | "status" => Some(Self::AudioOutputList),
                "next" | "cycle" | "switch" => Some(Self::AudioOutputNext),
                _ => Some(Self::AudioOutputSet(arg.to_string())),
            };
        }
        if lower.starts_with("audio surround") {
            let arg = trimmed.get("audio surround".len()..).unwrap_or("").trim();
            return match arg.to_lowercase().as_str() {
                "" | "list" | "status" => Some(Self::AudioSurroundList),
                _ => Some(Self::AudioSurroundSet(arg.to_string())),
            };
        }
        if lower == "audio mic mute" || lower == "audio mic off" {
            return Some(Self::AudioMicSet(true));
        }
        if lower == "audio mic unmute" || lower == "audio mic on" {
            return Some(Self::AudioMicSet(false));
        }
        if lower == "audio mic toggle" {
            return Some(Self::AudioMicMute);
        }

        if lower == "bluetooth" || lower.starts_with("bluetooth ") {
            let sub = parts.get(1).copied().unwrap_or("status").to_lowercase();
            let arg = parts.get(2..).map(|s| s.join(" ")).unwrap_or_default();
            return match sub.as_str() {
                "status" | "list" | "devices" => Some(Self::BluetoothStatus),
                "on" | "enable" | "an" => Some(Self::BluetoothPower(true)),
                "off" | "disable" | "aus" => Some(Self::BluetoothPower(false)),
                "connect" | "verbinden" if !arg.is_empty() => Some(Self::BluetoothConnect(arg)),
                "disconnect" | "trennen" if !arg.is_empty() => Some(Self::BluetoothDisconnect(arg)),
                _ => None,
            };
        }

        if lower == "network" || lower.starts_with("network ") {
            let sub = parts.get(1).copied().unwrap_or("status").to_lowercase();
            let arg = parts.get(2).copied().unwrap_or("").to_lowercase();
            return match sub.as_str() {
                "status" => Some(Self::NetworkStatus),
                "wifi" => match arg.as_str() {
                    "on" | "enable" | "an" => Some(Self::WifiSet(true)),
                    "off" | "disable" | "aus" => Some(Self::WifiSet(false)),
                    _ => Some(Self::NetworkStatus),
                },
                "vpn" => match arg.as_str() {
                    "on" | "up" | "connect" | "an" => Some(Self::VpnToggle(true)),
                    "off" | "down" | "disconnect" | "aus" => Some(Self::VpnToggle(false)),
                    _ => Some(Self::VpnStatus),
                },
                _ => Some(Self::NetworkStatus),
            };
        }

        if lower.starts_with("power ") {
            let sub = parts.get(1).copied().unwrap_or("").to_lowercase();
            return match sub.as_str() {
                "lock" | "sperren" => Some(Self::PowerLock),
                "suspend" | "sleep" | "standby" => Some(Self::PowerSuspend),
                "reboot" | "poweroff" => Some(Self::PowerRequestConfirm(sub)),
                "confirm" => {
                    let target = parts.get(2).copied().unwrap_or("").to_lowercase();
                    if target == "reboot" || target == "poweroff" {
                        Some(Self::PowerConfirmed(target))
                    } else {
                        None
                    }
                }
                _ => None,
            };
        }

        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSinkEntry {
    pub id: u32,
    pub name: String,
    pub is_default: bool,
}

/// Parst die `Sinks:`-Sektion aus `wpctl status` rein deterministisch.
pub fn parse_wpctl_sinks(wpctl_stdout: &str) -> Vec<AudioSinkEntry> {
    let mut in_audio = false;
    let mut in_sinks = false;
    let mut sinks = Vec::new();

    for raw in wpctl_stdout.lines() {
        let trimmed = raw.trim();
        if trimmed == "Audio" {
            in_audio = true;
            in_sinks = false;
            continue;
        }
        if in_audio && (trimmed == "Video" || trimmed == "Settings") {
            break;
        }
        if !in_audio {
            continue;
        }
        if trimmed.ends_with("Sinks:") {
            in_sinks = true;
            continue;
        }
        if in_sinks
            && (trimmed.ends_with("Sources:")
                || trimmed.ends_with("Filters:")
                || trimmed.ends_with("Streams:"))
        {
            break;
        }
        if !in_sinks {
            continue;
        }
        let cleaned = trimmed
            .trim_start_matches('│')
            .trim_start_matches('├')
            .trim_start_matches('└')
            .trim_start_matches('─')
            .trim();
        let is_default = cleaned.starts_with('*');
        let body = cleaned.trim_start_matches('*').trim();
        if let Some((id_str, rest)) = body.split_once('.') {
            if let Ok(id) = id_str.trim().parse::<u32>() {
                let name = rest
                    .split("[vol:")
                    .next()
                    .unwrap_or(rest)
                    .trim()
                    .to_string();
                if !name.is_empty() {
                    sinks.push(AudioSinkEntry {
                        id,
                        name,
                        is_default,
                    });
                }
            }
        }
    }

    sinks
}

/// Parst VPN-/WireGuard-Verbindungen aus `nmcli -t -f NAME,TYPE,STATE connection show`.
pub fn parse_nmcli_vpns(nmcli_out: &str) -> Vec<(String, String, bool)> {
    let mut vpns = Vec::new();
    for line in nmcli_out.lines() {
        let cols: Vec<&str> = line.split(':').collect();
        if cols.len() >= 3 {
            let name = cols[0].trim();
            let ctype = cols[1].trim().to_lowercase();
            let state = cols[2].trim().to_lowercase();
            if ctype == "vpn" || ctype == "wireguard" {
                vpns.push((name.to_string(), ctype, state == "activated"));
            }
        }
    }
    vpns
}

/// Parst `bluetoothctl devices` Zeilen (`Device AA:BB:CC:DD:EE:FF Name`).
pub fn parse_bluetooth_devices(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Device ") {
            if let Some((mac, name)) = rest.split_once(' ') {
                out.push((mac.trim().to_string(), name.trim().to_string()));
            }
        }
    }
    out
}

/// Führt `ConnectivityIntent` aus.
pub fn execute_connectivity_intent(
    home_dir: &str,
    intent: &ConnectivityIntent,
) -> Result<String, String> {
    let root = crate::harness::resolve_balonix_root(home_dir);
    let py = crate::harness::resolve_system_bin("python3");
    let py_engine = root.join("system/llm-agent");

    match intent {
        ConnectivityIntent::AudioSurroundList => {
            let out = Command::new(&py)
                .args(["-m", "balo_engine.cli", "audio", "surround", "list"])
                .env("PYTHONPATH", &py_engine)
                .env("HOME", home_dir)
                .output()
                .map_err(|e| format!("3D-Surround-Liste fehlgeschlagen: {}", e))?;
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(format!("🎧 **Verfügbare 3D-HRTF-Profile:**\n{}", text))
        }
        ConnectivityIntent::AudioSurroundSet(profile) => {
            let arg = profile.trim();
            let args: Vec<&str> = if arg.eq_ignore_ascii_case("toggle") {
                vec!["-m", "balo_engine.cli", "audio", "surround", "toggle"]
            } else {
                vec!["-m", "balo_engine.cli", "audio", "surround", "set", arg]
            };
            let status = Command::new(&py)
                .args(&args)
                .env("PYTHONPATH", &py_engine)
                .env("HOME", home_dir)
                .status()
                .map_err(|e| format!("3D-Surround-Wechsel fehlgeschlagen: {}", e))?;
            if !status.success() {
                return Err(format!(
                    "Surround-Profil `{}` konnte nicht gesetzt werden.",
                    arg
                ));
            }
            Ok(format!(
                "✓ 🎧 3D-HRTF-Surround auf **{}** eingestellt.",
                arg
            ))
        }
        ConnectivityIntent::AudioMicSet(muted) => {
            let wpctl = crate::harness::resolve_system_bin("wpctl");
            let arg = if *muted { "1" } else { "0" };
            let status = Command::new(&wpctl)
                .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", arg])
                .status()
                .map_err(|e| format!("Mikrofon-Mute fehlgeschlagen: {}", e))?;
            if !status.success() {
                return Err("Mikrofon-Stummschaltung fehlgeschlagen.".to_string());
            }
            if *muted {
                Ok("✓ 🎙️ Mikrofon stummgeschaltet.".to_string())
            } else {
                Ok("✓ 🎙️ Mikrofon wieder aktiviert.".to_string())
            }
        }
        ConnectivityIntent::AudioMicMute => {
            let wpctl = crate::harness::resolve_system_bin("wpctl");
            let status = Command::new(&wpctl)
                .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
                .status()
                .map_err(|e| format!("Mikrofon-Mute fehlgeschlagen: {}", e))?;
            if !status.success() {
                return Err("Mikrofon-Stummschaltung fehlgeschlagen.".to_string());
            }
            Ok("✓ 🎙️ Mikrofon-Stummschaltung umgeschaltet.".to_string())
        }
        ConnectivityIntent::AudioOutputList => {
            let wpctl = crate::harness::resolve_system_bin("wpctl");
            let out = Command::new(&wpctl)
                .args(["status"])
                .output()
                .map_err(|e| format!("`wpctl` fehlgeschlagen: {}", e))?;
            let sinks = parse_wpctl_sinks(&String::from_utf8_lossy(&out.stdout));
            if sinks.is_empty() {
                return Ok("🔊 Keine aktiven Audio-Ausgabegeräte gefunden.".to_string());
            }
            let lines: Vec<String> = sinks
                .iter()
                .map(|s| {
                    if s.is_default {
                        format!("• **{}** (ID {}, aktiv)", s.name, s.id)
                    } else {
                        format!("• {} (ID {})", s.name, s.id)
                    }
                })
                .collect();
            Ok(format!(
                "🔊 **Verfügbare Audio-Ausgänge:**\n{}",
                lines.join("\n")
            ))
        }
        ConnectivityIntent::AudioOutputNext => {
            let wpctl = crate::harness::resolve_system_bin("wpctl");
            let out = Command::new(&wpctl)
                .args(["status"])
                .output()
                .map_err(|e| format!("`wpctl` fehlgeschlagen: {}", e))?;
            let sinks = parse_wpctl_sinks(&String::from_utf8_lossy(&out.stdout));
            if sinks.len() < 2 {
                return Err("Weniger als zwei Audio-Ausgänge verfügbar.".to_string());
            }
            let cur_idx = sinks.iter().position(|s| s.is_default).unwrap_or(0);
            let next = &sinks[(cur_idx + 1) % sinks.len()];
            let status = Command::new(&wpctl)
                .args(["set-default", &next.id.to_string()])
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("Audio-Ausgang konnte nicht umgeschaltet werden.".to_string());
            }
            let base = format!("✓ 🔊 Audio-Ausgang gewechselt auf **{}**.", next.name);
            let outcome = post_verify::verify_sink_switch(next.id, &next.name);
            Ok(post_verify::format_verified_action(&base, &outcome))
        }
        ConnectivityIntent::AudioOutputSet(query) => {
            let wpctl = crate::harness::resolve_system_bin("wpctl");
            let out = Command::new(&wpctl)
                .args(["status"])
                .output()
                .map_err(|e| format!("`wpctl` fehlgeschlagen: {}", e))?;
            let sinks = parse_wpctl_sinks(&String::from_utf8_lossy(&out.stdout));
            let q_low = query.trim().to_lowercase();
            let matched = sinks
                .iter()
                .find(|s| s.id.to_string() == q_low || s.name.to_lowercase().contains(&q_low))
                .ok_or_else(|| format!("Kein passendes Audio-Gerät für »{}« gefunden.", query))?;
            let status = Command::new(&wpctl)
                .args(["set-default", &matched.id.to_string()])
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("Audio-Ausgang konnte nicht gesetzt werden.".to_string());
            }
            let base = format!("✓ 🔊 Audio-Ausgang auf **{}** umgestellt.", matched.name);
            let outcome = post_verify::verify_sink_switch(matched.id, &matched.name);
            Ok(post_verify::format_verified_action(&base, &outcome))
        }
        ConnectivityIntent::BluetoothStatus => {
            let bt = crate::harness::resolve_system_bin("bluetoothctl");
            let show = Command::new(&bt).args(["show"]).output();
            let devs = Command::new(&bt).args(["devices"]).output();
            let powered = show
                .as_ref()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).contains("Powered: yes"))
                .unwrap_or(false);
            let list = devs
                .ok()
                .map(|o| parse_bluetooth_devices(&String::from_utf8_lossy(&o.stdout)))
                .unwrap_or_default();
            let dev_str = if list.is_empty() {
                "Keine gekoppelten Geräte".to_string()
            } else {
                list.iter()
                    .map(|(mac, name)| format!("• **{}** (`{}`)", name, mac))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Ok(format!(
                "ᛒ **Bluetooth:** {}\n{}",
                if powered { "Aktiviert" } else { "Aus" },
                dev_str
            ))
        }
        ConnectivityIntent::BluetoothPower(on) => {
            let _ = crate::harness::layer5_safety::desktop_undo::record(
                home_dir,
                "bluetooth",
                "Bluetooth ein/aus",
            );
            let bt = crate::harness::resolve_system_bin("bluetoothctl");
            let arg = if *on { "on" } else { "off" };
            let status = Command::new(&bt)
                .args(["power", arg])
                .status()
                .map_err(|e| format!("`bluetoothctl` fehlgeschlagen: {}", e))?;
            if !status.success() {
                return Err(format!("Bluetooth `{}` fehlgeschlagen.", arg));
            }
            Ok(format!(
                "✓ ᛒ Bluetooth wurde **{}**.",
                if *on {
                    "eingeschaltet"
                } else {
                    "ausgeschaltet"
                }
            ))
        }
        ConnectivityIntent::BluetoothConnect(query)
        | ConnectivityIntent::BluetoothDisconnect(query) => {
            let connect = matches!(intent, ConnectivityIntent::BluetoothConnect(_));
            let bt = crate::harness::resolve_system_bin("bluetoothctl");
            let devs = Command::new(&bt)
                .args(["devices"])
                .output()
                .map_err(|e| format!("`bluetoothctl` fehlgeschlagen: {}", e))?;
            let list = parse_bluetooth_devices(&String::from_utf8_lossy(&devs.stdout));
            let q_low = query.trim().to_lowercase();
            let (mac, name) = list
                .into_iter()
                .find(|(m, n)| m.eq_ignore_ascii_case(&q_low) || n.to_lowercase().contains(&q_low))
                .ok_or_else(|| format!("Kein Bluetooth-Gerät passend zu »{}« gefunden.", query))?;
            let sub = if connect { "connect" } else { "disconnect" };
            let status = Command::new(&bt)
                .args([sub, &mac])
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err(format!(
                    "Bluetooth-Aktion `{}` für **{}** fehlgeschlagen.",
                    sub, name
                ));
            }
            Ok(format!(
                "✓ ᛒ **{}** ({}) wurde **{}**.",
                name,
                mac,
                if connect { "verbunden" } else { "getrennt" }
            ))
        }
        ConnectivityIntent::NetworkStatus => {
            let nm = crate::harness::resolve_system_bin("nmcli");
            let out = Command::new(&nm)
                .args([
                    "-t",
                    "-f",
                    "DEVICE,TYPE,STATE,CONNECTION",
                    "device",
                    "status",
                ])
                .output()
                .map_err(|e| format!("`nmcli` fehlgeschlagen: {}", e))?;
            let lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| format!("• `{}`", l.replace(':', " · ")))
                .collect();
            Ok(format!(
                "🌐 **Netzwerkstatus:**\n{}",
                if lines.is_empty() {
                    "Keine Schnittstellen gefunden.".to_string()
                } else {
                    lines.join("\n")
                }
            ))
        }
        ConnectivityIntent::WifiSet(on) => {
            let _ = crate::harness::layer5_safety::desktop_undo::record(
                home_dir,
                "wifi",
                "WLAN ein/aus",
            );
            let nm = crate::harness::resolve_system_bin("nmcli");
            let arg = if *on { "on" } else { "off" };
            let status = Command::new(&nm)
                .args(["radio", "wifi", arg])
                .status()
                .map_err(|e| format!("`nmcli` fehlgeschlagen: {}", e))?;
            if !status.success() {
                return Err(format!("WLAN `{}` fehlgeschlagen.", arg));
            }
            Ok(format!(
                "✓ 📶 WLAN wurde **{}**.",
                if *on { "aktiviert" } else { "deaktiviert" }
            ))
        }
        ConnectivityIntent::VpnStatus | ConnectivityIntent::VpnToggle(_) => {
            let nm = crate::harness::resolve_system_bin("nmcli");
            let out = Command::new(&nm)
                .args(["-t", "-f", "NAME,TYPE,STATE", "connection", "show"])
                .output()
                .map_err(|e| format!("`nmcli` fehlgeschlagen: {}", e))?;
            let vpns = parse_nmcli_vpns(&String::from_utf8_lossy(&out.stdout));
            if let ConnectivityIntent::VpnToggle(_) = intent {
                let _ = crate::harness::layer5_safety::desktop_undo::record(
                    home_dir,
                    "vpn",
                    "VPN umgeschaltet",
                );
            }
            if let ConnectivityIntent::VpnStatus = intent {
                if vpns.is_empty() {
                    return Ok(
                        "🔒 Keine VPN-/WireGuard-Verbindungen in NetworkManager konfiguriert."
                            .to_string(),
                    );
                }
                let lines: Vec<String> = vpns
                    .iter()
                    .map(|(n, t, active)| {
                        format!(
                            "• **{}** (`{}`): {}",
                            n,
                            t,
                            if *active { "🟢 Aktiv" } else { "⚪ Inaktiv" }
                        )
                    })
                    .collect();
                return Ok(format!("🔒 **VPN-Status:**\n{}", lines.join("\n")));
            }
            let enable = matches!(intent, ConnectivityIntent::VpnToggle(true));
            let (target_name, _, _) = vpns
                .into_iter()
                .find(|(_, _, active)| if enable { !*active } else { *active })
                .ok_or_else(|| {
                    if enable {
                        "Kein inaktives VPN-Profil zum Aktivieren gefunden.".to_string()
                    } else {
                        "Kein aktives VPN-Profil zum Trennen gefunden.".to_string()
                    }
                })?;
            let sub = if enable { "up" } else { "down" };
            let status = Command::new(&nm)
                .args(["connection", sub, &target_name])
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err(format!(
                    "VPN `{}` für **{}** fehlgeschlagen.",
                    sub, target_name
                ));
            }
            Ok(format!(
                "✓ 🔒 VPN **{}** wurde **{}**.",
                target_name,
                if enable { "verbunden" } else { "getrennt" }
            ))
        }
        ConnectivityIntent::PowerLock => {
            let loginctl = crate::harness::resolve_system_bin("loginctl");
            Command::new(&loginctl)
                .args(["lock-session"])
                .status()
                .map_err(|e| format!("`loginctl lock-session` fehlgeschlagen: {}", e))?;
            Ok("✓ 🔒 Sitzung wurde gesperrt.".to_string())
        }
        ConnectivityIntent::PowerSuspend => {
            let systemctl = crate::harness::resolve_system_bin("systemctl");
            Command::new(&systemctl)
                .args(["suspend"])
                .status()
                .map_err(|e| format!("`systemctl suspend` fehlgeschlagen: {}", e))?;
            Ok("✓ 💤 System wechselt in den Energiesparmodus (Suspend).".to_string())
        }
        ConnectivityIntent::PowerRequestConfirm(action) => {
            SafetyCage::issue_power_confirm_token(home_dir, action);
            Ok(format!(
                "⚠️ **Sicherheits-Bestätigung erforderlich (`power {}`):**\n\
                 Bestätigungs-Token ist 60 Sekunden aktiv. Führe zum Auslösen `[ACTION:power confirm {}]` aus \
                 oder plane über `[ACTION:schedule add \"in 1m\" | power {}]`.",
                action, action, action
            ))
        }
        ConnectivityIntent::PowerConfirmed(action) => {
            SafetyCage::consume_power_confirm_token(home_dir, action)?;
            let systemctl = crate::harness::resolve_system_bin("systemctl");
            let verb = if action == "reboot" {
                "reboot"
            } else {
                "poweroff"
            };
            Command::new(&systemctl)
                .arg(verb)
                .status()
                .map_err(|e| format!("`systemctl {}` fehlgeschlagen: {}", verb, e))?;
            Ok(format!("✓ ⏻ System führt jetzt `{}` aus.", verb))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_sinks_cleanly() {
        let sample = "\
Audio
 ├─ Devices:
 ├─ Sinks:
 │  *   70. JBL Box                           [vol: 0.35]
 │      71. Built-in Audio Analog Stereo     [vol: 0.80]
 ├─ Sources:
 │  *   52. USB Mic Mono                      [vol: 0.76]
Video
";
        let sinks = parse_wpctl_sinks(sample);
        assert_eq!(sinks.len(), 2);
        assert_eq!(sinks[0].id, 70);
        assert!(sinks[0].is_default);
        assert_eq!(sinks[1].name, "Built-in Audio Analog Stereo");
        assert!(!sinks[1].is_default);
    }

    #[test]
    fn parses_nmcli_vpns_and_bluetooth_devices() {
        let nm = "HomeWifi:802-11-wireless:activated\nWorkWG:wireguard:activated\nOfficeVPN:vpn:disconnected\n";
        let vpns = parse_nmcli_vpns(nm);
        assert_eq!(vpns.len(), 2);
        assert!(vpns[0].2);
        assert!(!vpns[1].2);

        let bt = "Device AA:BB:CC:11:22:33 Studio Headphones\nDevice 11:22:33:44:55:66 Mouse\n";
        let devs = parse_bluetooth_devices(bt);
        assert_eq!(devs.len(), 2);
        assert_eq!(devs[0].1, "Studio Headphones");
    }

    #[test]
    fn gates_poweroff_and_reboot_behind_confirmation() {
        assert_eq!(
            ConnectivityIntent::parse_tool("power poweroff"),
            Some(ConnectivityIntent::PowerRequestConfirm("poweroff".into()))
        );
        assert_eq!(
            ConnectivityIntent::parse_tool("power confirm reboot"),
            Some(ConnectivityIntent::PowerConfirmed("reboot".into()))
        );
        assert_eq!(
            ConnectivityIntent::parse_tool("power lock"),
            Some(ConnectivityIntent::PowerLock)
        );
    }
}
