//! Zeit- und Ziel-Parser für `[ACTION:schedule ...]` (`scheduler` Talent).

use crate::harness::layer6_talents::apps;
use serde::{Deserialize, Serialize};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalClock {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl LocalClock {
    pub fn secs_since_midnight(self) -> u64 {
        (self.hour as u64) * 3600 + (self.minute as u64) * 60 + (self.second as u64)
    }

    pub fn now() -> Self {
        if let Ok(out) = Command::new("date").args(["+%H %M %S"]).output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout);
                let parts: Vec<u8> = s
                    .split_whitespace()
                    .filter_map(|p| p.parse::<u8>().ok())
                    .collect();
                if parts.len() == 3 && parts[0] < 24 && parts[1] < 60 && parts[2] < 60 {
                    return Self {
                        hour: parts[0],
                        minute: parts[1],
                        second: parts[2],
                    };
                }
            }
        }
        let secs = now_epoch_secs() % 86_400;
        Self {
            hour: (secs / 3600) as u8,
            minute: ((secs % 3600) / 60) as u8,
            second: (secs % 60) as u8,
        }
    }
}

pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerAction {
    Poweroff,
    Reboot,
    Suspend,
}

impl PowerAction {
    pub fn as_systemctl_verb(self) -> &'static str {
        match self {
            Self::Poweroff => "poweroff",
            Self::Reboot => "reboot",
            Self::Suspend => "suspend",
        }
    }

    pub fn label_de(self) -> &'static str {
        match self {
            Self::Poweroff => "Rechner herunterfahren",
            Self::Reboot => "Rechner neu starten",
            Self::Suspend => "Standby (Suspend)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowAction {
    Enable,
    Disable,
    Auto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScheduledTarget {
    VolumePercent {
        percent: u8,
    },
    VolumeDelta {
        delta_percent: i8,
    },
    VolumeMute {
        mute: bool,
    },
    NightlightKelvin {
        kelvin: u16,
    },
    NightlightOff,
    BrightnessPercent {
        monitor: String,
        percent: u8,
    },
    ThemeMode {
        dark: bool,
    },
    MediaVerb {
        verb: apps::MediaVerb,
    },
    AppControl {
        verb: apps::AppVerb,
        app_name: String,
    },
    FlowProtection {
        action: FlowAction,
    },
    Dnd {
        enabled: bool,
    },
    Power {
        action: PowerAction,
    },
    Notify {
        message: String,
    },
}

impl ScheduledTarget {
    /// Parst streng typisierte Ziel-Aktionen (Allowlist). Beliebige Shell-Befehle,
    /// Paketänderungen (`install`/`uninstall`) oder destruktive Aktionen gegen geschützte
    /// Apps werden sofort abgewiesen.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("Keine Zielaktion angegeben.".to_string());
        }
        const FORBIDDEN_CHARS: &[char] = &[';', '&', '|', '`', '$', '\n', '\r'];
        if trimmed.chars().any(|c| FORBIDDEN_CHARS.contains(&c)) {
            return Err(
                "Sicherheits-Schranke: Unerlaubte Steuerzeichen in der geplanten Zielaktion."
                    .to_string(),
            );
        }

        let low = trimmed.to_lowercase();
        if low.starts_with("level0-secrets")
            || low.starts_with("platform")
            || low.starts_with("install ")
            || low.starts_with("uninstall ")
        {
            return Err(
                "Sicherheits-Schranke: System- und Secret-Mutationen sind im Zeitplaner nicht erlaubt."
                    .to_string(),
            );
        }

        let mut parts = trimmed.split_whitespace();
        let head = parts.next().unwrap_or("").to_lowercase();
        let tail = trimmed.get(head.len()..).unwrap_or("").trim();
        let tail_low = tail.to_lowercase();

        match head.as_str() {
            "volume" | "lautstärke" | "vol" => parse_volume_target(&tail_low),
            "mute" | "stumm" => Ok(Self::VolumeMute { mute: true }),
            "unmute" | "laut" => Ok(Self::VolumeMute { mute: false }),
            "nightlight" | "nachtlicht" | "blaulicht" => parse_nightlight_target(tail, &tail_low),
            "brightness" | "helligkeit" => parse_brightness_target(tail),
            "theme" => match tail_low.as_str() {
                "dark" | "dunkel" => Ok(Self::ThemeMode { dark: true }),
                "light" | "hell" => Ok(Self::ThemeMode { dark: false }),
                _ => Err("Erlaubte Theme-Ziele: `theme dark` oder `theme light`.".to_string()),
            },
            "dnd" | "nicht_stören" => match tail_low.as_str() {
                "on" | "ein" | "an" | "true" | "1" | "" => Ok(Self::Dnd { enabled: true }),
                "off" | "aus" | "false" | "0" => Ok(Self::Dnd { enabled: false }),
                _ => Err("Erlaubte DND-Ziele: `dnd on` oder `dnd off`.".to_string()),
            },
            "media" => {
                let verb = apps::MediaVerb::parse(&tail_low)
                    .ok_or_else(|| format!("Unbekannte Medien-Aktion »{}«.", tail))?;
                Ok(Self::MediaVerb { verb })
            }
            "app" => match apps::AppIntent::parse_tool(trimmed)? {
                apps::AppIntent::Control { verb, app_name } => {
                    if verb.is_destructive() && apps::is_protected_app_id(&app_name) {
                        return Err(format!(
                            "Sicherheits-Schranke: »{}« ist geschützt und darf auch zeitgesteuert nicht beendet werden.",
                            app_name
                        ));
                    }
                    Ok(Self::AppControl { verb, app_name })
                }
                _ => Err("Nur `app <open|close|kill> <name>` wird im Zeitplaner unterstützt.".to_string()),
            },
            "flow" | "flow_protection" => match tail_low.as_str() {
                "enable" | "on" | "an" | "ein" => Ok(Self::FlowProtection { action: FlowAction::Enable }),
                "disable" | "off" | "aus" => Ok(Self::FlowProtection { action: FlowAction::Disable }),
                "auto" | "" => Ok(Self::FlowProtection { action: FlowAction::Auto }),
                _ => Err("Erlaubte Flow-Ziele: `flow enable|disable|auto`.".to_string()),
            },
            "poweroff" | "shutdown" | "herunterfahren" => Ok(Self::Power { action: PowerAction::Poweroff }),
            "reboot" | "restart" | "neustart" => Ok(Self::Power { action: PowerAction::Reboot }),
            "suspend" | "sleep" | "schlafmodus" => Ok(Self::Power { action: PowerAction::Suspend }),
            "power" => match tail_low.as_str() {
                "poweroff" | "shutdown" => Ok(Self::Power { action: PowerAction::Poweroff }),
                "reboot" | "restart" => Ok(Self::Power { action: PowerAction::Reboot }),
                "suspend" | "sleep" => Ok(Self::Power { action: PowerAction::Suspend }),
                _ => Err("Erlaubte Power-Ziele: `power poweroff`, `power reboot` oder `power suspend`.".to_string()),
            },
            "notify" | "erinnerung" => {
                let msg: String = tail.chars().filter(|c| !c.is_control()).take(240).collect();
                let msg = msg.trim().to_string();
                if msg.is_empty() {
                    return Err("Benachrichtigungstext darf nicht leer sein.".to_string());
                }
                Ok(Self::Notify { message: msg })
            }
            _ => Err(format!(
                "Unbekannte Zielaktion »{}« für den Zeitplaner (erlaubt: volume, nightlight, brightness, theme, dnd, media, app, flow, power, notify).",
                trimmed
            )),
        }
    }

    pub fn describe_de(&self) -> String {
        match self {
            Self::VolumePercent { percent } => format!("Lautstärke auf {} % setzen", percent),
            Self::VolumeDelta { delta_percent } if *delta_percent >= 0 => {
                format!("Lautstärke um +{} % erhöhen", delta_percent)
            }
            Self::VolumeDelta { delta_percent } => {
                format!("Lautstärke um {} % senken", delta_percent)
            }
            Self::VolumeMute { mute: true } => "Ton stummschalten".to_string(),
            Self::VolumeMute { mute: false } => "Stummschaltung aufheben".to_string(),
            Self::NightlightKelvin { kelvin } => format!("Nachtlicht auf {} K aktivieren", kelvin),
            Self::NightlightOff => "Nachtlicht deaktivieren (6500 K)".to_string(),
            Self::BrightnessPercent { monitor, percent } => {
                format!("Helligkeit ({}) auf {} % setzen", monitor, percent)
            }
            Self::ThemeMode { dark } => {
                format!(
                    "Theme auf »{}« wechseln",
                    if *dark { "dark" } else { "light" }
                )
            }
            Self::MediaVerb { verb } => verb.as_playerctl().1.to_string(),
            Self::AppControl { verb, app_name } => format!("App »{}« ({:?})", app_name, verb),
            Self::FlowProtection { action } => format!("Flow-Protection ({:?})", action),
            Self::Dnd { enabled } => format!(
                "Nicht stören (DND) {}",
                if *enabled { "ein" } else { "aus" }
            ),
            Self::Power { action } => action.label_de().to_string(),
            Self::Notify { message } => format!("Erinnerung: »{}«", message),
        }
    }
}

fn parse_nightlight_target(tail: &str, tail_low: &str) -> Result<ScheduledTarget, String> {
    if tail_low.is_empty() {
        return Ok(ScheduledTarget::NightlightKelvin { kelvin: 3800 });
    }
    if tail_low == "off" || tail_low == "aus" || tail_low == "tageslicht" {
        return Ok(ScheduledTarget::NightlightOff);
    }
    let k = tail_low
        .trim_end_matches('k')
        .trim()
        .parse::<u16>()
        .map_err(|_| {
            format!(
                "Ungültige Nachtlicht-Farbtemperatur »{}« (erlaubt: 1500–6500 K oder 'off').",
                tail
            )
        })?;
    if !(1500..=6500).contains(&k) {
        return Err(format!(
            "Farbtemperatur {} K liegt außerhalb des sicheren Bereichs (1500–6500 K).",
            k
        ));
    }
    Ok(ScheduledTarget::NightlightKelvin { kelvin: k })
}

fn parse_brightness_target(tail: &str) -> Result<ScheduledTarget, String> {
    let tokens: Vec<&str> = tail.split_whitespace().collect();
    let (mon, pct_s) = match tokens.as_slice() {
        [p] => ("all".to_string(), *p),
        [m, p] => {
            if m.is_empty()
                || !m
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err(format!("Ungültiger Monitor-Bezeichner »{}«.", m));
            }
            (m.to_string(), *p)
        }
        _ => {
            return Err(
                "Bitte Helligkeit in % angeben (z. B. `brightness 60` oder `brightness DP-1 60`)."
                    .to_string(),
            );
        }
    };
    let pct = pct_s
        .trim_end_matches('%')
        .parse::<u8>()
        .map_err(|_| format!("Ungültige Helligkeits-Angabe »{}«.", pct_s))?;
    Ok(ScheduledTarget::BrightnessPercent {
        monitor: mon,
        percent: pct.clamp(5, 100),
    })
}

fn parse_volume_target(tail_low: &str) -> Result<ScheduledTarget, String> {
    if tail_low == "mute" || tail_low == "stumm" {
        return Ok(ScheduledTarget::VolumeMute { mute: true });
    }
    if tail_low == "unmute" {
        return Ok(ScheduledTarget::VolumeMute { mute: false });
    }
    let clean = tail_low.trim_end_matches('%').trim();
    if let Some(rest) = clean.strip_prefix('+') {
        let d = rest
            .trim()
            .parse::<i8>()
            .map_err(|_| format!("Ungültiges Lautstärke-Delta »{}«.", tail_low))?;
        return Ok(ScheduledTarget::VolumeDelta {
            delta_percent: d.clamp(1, 100),
        });
    }
    if let Some(rest) = clean.strip_prefix('-') {
        let d = rest
            .trim()
            .parse::<i8>()
            .map_err(|_| format!("Ungültiges Lautstärke-Delta »{}«.", tail_low))?;
        return Ok(ScheduledTarget::VolumeDelta {
            delta_percent: -(d.clamp(1, 100)),
        });
    }
    let pct = clean
        .parse::<u8>()
        .map_err(|_| format!("Ungültige Lautstärke »{}« (erlaubt 0–100%).", tail_low))?;
    Ok(ScheduledTarget::VolumePercent {
        percent: pct.min(100),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Recurrence {
    Once,
    Daily { hour: u8, minute: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleIntent {
    Add {
        when_spec: String,
        target: ScheduledTarget,
        daily: bool,
    },
    List,
    Cancel {
        id: Option<u64>,
    },
}

impl ScheduleIntent {
    pub fn parse_tool(cmd: &str) -> Result<Self, String> {
        let trimmed = cmd.trim();
        let Some(rest) = trimmed.strip_prefix("schedule").map(str::trim) else {
            return Err("Erwartet wurde ein `schedule`-Befehl.".to_string());
        };
        let rest_low = rest.to_lowercase();
        if rest_low.is_empty() || rest_low == "list" || rest_low == "status" {
            return Ok(Self::List);
        }
        if let Some(cancel_arg) = rest_low
            .strip_prefix("cancel ")
            .or_else(|| rest_low.strip_prefix("remove "))
            .or_else(|| rest_low.strip_prefix("delete "))
        {
            let a = cancel_arg.trim();
            if a == "all" || a == "alle" {
                return Ok(Self::Cancel { id: None });
            }
            let id = a
                .trim_start_matches('#')
                .parse::<u64>()
                .map_err(|_| format!("Ungültige Timer-ID »{}«.", a))?;
            return Ok(Self::Cancel { id: Some(id) });
        }

        let (daily, body) = if let Some(r) = rest.strip_prefix("daily ") {
            (true, r.trim())
        } else if let Some(r) = rest.strip_prefix("add ") {
            (false, r.trim())
        } else {
            (false, rest)
        };

        let (when_raw, target_raw) = body.split_once('|').ok_or_else(|| {
            "Zeitplaner-Syntax: `[ACTION:schedule add \"<zeit>\" | <ziel_aktion>]` (Trennzeichen `|` fehlt).".to_string()
        })?;
        let when_spec = when_raw
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .trim()
            .to_string();
        if when_spec.is_empty() {
            return Err(
                "Bitte gib einen Zeitpunkt oder eine Dauer an (z. B. `22:00` oder `in 20m`)."
                    .to_string(),
            );
        }
        Ok(Self::Add {
            when_spec,
            target: ScheduledTarget::parse(target_raw.trim())?,
            daily,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedWhen {
    pub next_run_epoch: u64,
    pub recurrence: Recurrence,
    pub label: String,
}

pub fn compute_next_clock_epoch(
    now_epoch: u64,
    now_clock: LocalClock,
    target_hour: u8,
    target_minute: u8,
) -> u64 {
    let now_secs = now_clock.secs_since_midnight();
    let target_secs = (target_hour as u64) * 3600 + (target_minute as u64) * 60;
    let delta = if target_secs > now_secs {
        target_secs - now_secs
    } else {
        86_400 - now_secs + target_secs
    };
    now_epoch + delta
}

pub fn parse_schedule_time(
    spec: &str,
    force_daily: bool,
    now_epoch: u64,
    now_clock: LocalClock,
) -> Result<ParsedWhen, String> {
    let mut s = spec.trim().to_lowercase();
    let mut is_daily = force_daily;
    for prefix in ["daily ", "täglich ", "jeden tag "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            is_daily = true;
            s = rest.trim().to_string();
        }
    }

    let rel = s.strip_prefix("in ").map(str::trim).unwrap_or(&s);
    if !is_daily {
        if let Some(secs) = parse_relative_duration_secs(rel) {
            if secs == 0 || secs > 30 * 86_400 {
                return Err(
                    "Relative Zeitspannen müssen zwischen 1 Sekunde und 30 Tagen liegen."
                        .to_string(),
                );
            }
            let label = if secs >= 3600 && secs % 3600 == 0 {
                format!("in {} Std.", secs / 3600)
            } else if secs >= 60 && secs % 60 == 0 {
                format!("in {} Min.", secs / 60)
            } else {
                format!("in {} Sek.", secs)
            };
            return Ok(ParsedWhen {
                next_run_epoch: now_epoch + secs,
                recurrence: Recurrence::Once,
                label,
            });
        }
    }

    let clock_clean = s
        .strip_prefix("um ")
        .or_else(|| s.strip_prefix("ab "))
        .or_else(|| s.strip_prefix("at "))
        .unwrap_or(&s)
        .trim();
    if let Some((hour, minute)) = parse_hh_mm(clock_clean) {
        let next_epoch = compute_next_clock_epoch(now_epoch, now_clock, hour, minute);
        let recurrence = if is_daily {
            Recurrence::Daily { hour, minute }
        } else {
            Recurrence::Once
        };
        let label = if is_daily {
            format!("{:02}:{:02} Uhr (täglich)", hour, minute)
        } else if (hour as u64) * 3600 + (minute as u64) * 60 <= now_clock.secs_since_midnight() {
            format!("Morgen {:02}:{:02} Uhr", hour, minute)
        } else {
            format!("Heute {:02}:{:02} Uhr", hour, minute)
        };
        return Ok(ParsedWhen {
            next_run_epoch: next_epoch,
            recurrence,
            label,
        });
    }

    Err(format!(
        "Zeitangabe »{}« nicht verstanden (nutze z. B. `22:00`, `in 15m` oder `in 2h`).",
        spec
    ))
}

fn parse_relative_duration_secs(raw: &str) -> Option<u64> {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    match tokens.as_slice() {
        [t] => {
            let idx = t.find(|c: char| !c.is_ascii_digit())?;
            let val = t[..idx].parse::<u64>().ok()?;
            val.checked_mul(duration_unit_multiplier(t[idx..].trim())?)
        }
        [v, u] => v
            .parse::<u64>()
            .ok()?
            .checked_mul(duration_unit_multiplier(u)?),
        _ => None,
    }
}

fn duration_unit_multiplier(unit: &str) -> Option<u64> {
    match unit {
        "s" | "sec" | "sek" | "sekunde" | "sekunden" | "second" | "seconds" => Some(1),
        "m" | "min" | "minute" | "minuten" | "minutes" => Some(60),
        "h" | "std" | "stunde" | "stunden" | "hour" | "hours" => Some(3600),
        _ => None,
    }
}

fn parse_hh_mm(raw: &str) -> Option<(u8, u8)> {
    let cleaned = raw.trim().strip_suffix("uhr").unwrap_or(raw).trim();
    let sep = if cleaned.contains(':') {
        Some(':')
    } else if cleaned.contains('.') {
        Some('.')
    } else {
        None
    };
    let (h, m) = if let Some(ch) = sep {
        let (hs, ms) = cleaned.split_once(ch)?;
        (hs.trim().parse::<u8>().ok()?, ms.trim().parse::<u8>().ok()?)
    } else {
        (cleaned.parse::<u8>().ok()?, 0)
    };
    (h < 24 && m < 60).then_some((h, m))
}

/// Struktureller Hinweis auf zeitversetzte Planung (`HH:MM`, `<Zahl> uhr`, `in <Zahl> <Einheit>`,
/// `täglich`, `timer`), damit Stufe 0/1 Studio- oder Spatial-Reflexe solche Sätze nicht
/// fälschlich sofort ausführen.
pub fn has_temporal_schedule_cue(q_lower: &str) -> bool {
    if q_lower.contains("täglich")
        || q_lower.contains("jeden tag")
        || q_lower.contains("timer")
        || q_lower.contains("zeitplan")
        || q_lower.starts_with("schedule ")
    {
        return true;
    }

    let tokens: Vec<&str> = q_lower.split_whitespace().collect();
    for pair in tokens.windows(2) {
        if (pair[1] == "uhr" || pair[1].starts_with("uhr"))
            && pair[0].chars().any(|c| c.is_ascii_digit())
        {
            return true;
        }
        if pair[0] == "in"
            && !pair[1].chars().all(|c| c.is_ascii_digit())
            && parse_relative_duration_secs(pair[1]).is_some()
        {
            return true;
        }
    }
    for triple in tokens.windows(3) {
        if triple[0] == "in"
            && triple[1].chars().all(|c| c.is_ascii_digit())
            && duration_unit_multiplier(triple[2].trim_matches(|c: char| !c.is_alphabetic()))
                .is_some()
        {
            return true;
        }
    }
    tokens.iter().any(|tok| {
        let clean = tok.trim_matches(|c: char| !c.is_ascii_digit() && c != ':');
        clean
            .split_once(':')
            .map(|(hs, ms)| {
                !hs.is_empty()
                    && ms.len() == 2
                    && hs.chars().all(|c| c.is_ascii_digit())
                    && ms.chars().all(|c| c.is_ascii_digit())
                    && hs.parse::<u8>().map(|h| h < 24).unwrap_or(false)
                    && ms.parse::<u8>().map(|m| m < 60).unwrap_or(false)
            })
            .unwrap_or(false)
    })
}
