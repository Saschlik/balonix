//! Zeitplaner & Wiederkehrende Aktionen (Talent: scheduler)
//!
//! Ermöglicht einmalige Timer (`"22:00"`, `"in 20m"`) sowie täglich wiederkehrende
//! Aktionen (`"daily 22:00"`) auf einer streng typisierten Allowlist sicherer
//! Balonix-Ziele (`ScheduledTarget`) — niemals beliebige Shell-Strings.

pub mod parse;
pub mod store;

pub use parse::{
    compute_next_clock_epoch, has_temporal_schedule_cue, now_epoch_secs, parse_schedule_time,
    FlowAction, LocalClock, ParsedWhen, PowerAction, Recurrence, ScheduleIntent, ScheduledTarget,
};
pub use store::{ScheduleStore, ScheduledJob};

use crate::harness::flow_protection::FlowProtectionEngine;
use crate::harness::layer6_talents::{apps, studio};
use std::process::{Command, Stdio};

/// Führt den typisierten [`ScheduleIntent`] aus (`add`, `list`, `cancel`).
pub fn execute_schedule_tool(home_dir: &str, cmd: &str) -> Result<String, String> {
    let intent = ScheduleIntent::parse_tool(cmd)?;
    let store = ScheduleStore::new(home_dir);
    let now_ep = now_epoch_secs();
    let now_clk = LocalClock::now();

    match intent {
        ScheduleIntent::Add {
            when_spec,
            target,
            daily,
        } => {
            let job = store.add_job(&when_spec, target, daily, now_ep, now_clk)?;
            Ok(format!(
                "✓ Geplant (#{id}): **{desc}** → **{}**.\nAbbrechen jederzeit mit `schedule cancel {id}`.",
                job.local_time_label,
                id = job.id,
                desc = job.target.describe_de(),
            ))
        }
        ScheduleIntent::List => {
            let jobs = store.load();
            if jobs.is_empty() {
                return Ok("⏱️ Derzeit sind keine geplanten Aktionen oder Timer aktiv.".to_string());
            }
            let lines: Vec<String> = jobs
                .iter()
                .map(|j| {
                    format!(
                        "- **#{}** ({}) — {}",
                        j.id,
                        j.local_time_label,
                        j.target.describe_de()
                    )
                })
                .collect();
            Ok(format!(
                "⏱️ **Aktive geplante Aktionen ({}):**\n{}",
                jobs.len(),
                lines.join("\n")
            ))
        }
        ScheduleIntent::Cancel { id } => {
            let removed = store.cancel_job(id)?;
            match (id, removed) {
                (None, n) if n > 0 => Ok(format!("✓ Alle {} geplanten Aktionen abgebrochen.", n)),
                (None, _) => Ok("ℹ️ Keine geplanten Aktionen zum Abbrechen vorhanden.".to_string()),
                (Some(i), 0) => Err(format!("Kein Timer mit ID #{} gefunden.", i)),
                (Some(i), _) => Ok(format!("✓ Geplante Aktion #{} abgebrochen.", i)),
            }
        }
    }
}

/// Hintergrund-Tick (aus dem `balonix-harness` Socket-Daemon alle 5 s aufgerufen):
/// prüft fällige Jobs und führt sie über den injizierten Executor aus.
pub fn tick_due_jobs_with<F>(
    home_dir: &str,
    now_epoch: u64,
    now_clock: LocalClock,
    mut executor: F,
) -> usize
where
    F: FnMut(&ScheduledTarget) -> Result<String, String>,
{
    let store = ScheduleStore::new(home_dir);
    let Ok(due) = store.pop_due_jobs(now_epoch, now_clock) else {
        return 0;
    };
    let count = due.len();
    for job in due {
        if let Err(err) = executor(&job.target) {
            eprintln!(
                "Balo Scheduler: Job #{} ({}) fehlgeschlagen: {}",
                job.id,
                job.target.describe_de(),
                err
            );
        }
    }
    count
}

pub fn tick_due_jobs(home_dir: &str) -> usize {
    tick_due_jobs_with(home_dir, now_epoch_secs(), LocalClock::now(), |target| {
        execute_target_live(home_dir, target)
    })
}

pub(crate) fn execute_target_live(
    home_dir: &str,
    target: &ScheduledTarget,
) -> Result<String, String> {
    let repo_root = crate::harness::resolve_balonix_root(home_dir);
    match target {
        ScheduledTarget::VolumePercent { percent } => {
            studio::execute_studio_media(home_dir, &format!("lautstärke {}%", percent))
        }
        ScheduledTarget::VolumeDelta { delta_percent } => {
            let dir_word = if *delta_percent >= 0 {
                "lauter"
            } else {
                "leiser"
            };
            studio::execute_studio_media(
                home_dir,
                &format!("{} {}%", dir_word, delta_percent.unsigned_abs()),
            )
        }
        ScheduledTarget::VolumeMute { mute } => {
            let arg = if *mute { "1" } else { "0" };
            let ok = Command::new("wpctl")
                .args(["set-mute", "@DEFAULT_AUDIO_SINK@", arg])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                Ok(target.describe_de())
            } else {
                Err("wpctl set-mute fehlgeschlagen".to_string())
            }
        }
        ScheduledTarget::NightlightKelvin { kelvin } => {
            studio::execute_studio_media(home_dir, &format!("nachtlicht {}k", kelvin))
        }
        ScheduledTarget::NightlightOff => studio::execute_studio_media(home_dir, "nachtlicht aus"),
        ScheduledTarget::BrightnessPercent { monitor, percent } => {
            let q = if monitor == "all" {
                format!("helligkeit {}%", percent)
            } else {
                format!("helligkeit {} {}%", monitor, percent)
            };
            studio::execute_studio_media(home_dir, &q)
        }
        ScheduledTarget::ThemeMode { dark } => {
            let mode = if *dark { "dark mode" } else { "light mode" };
            studio::execute_studio_media(home_dir, mode)
        }
        ScheduledTarget::MediaVerb { verb } => {
            apps::execute_app_intent(&apps::AppIntent::Media(*verb))
        }
        ScheduledTarget::AppControl { verb, app_name } => {
            apps::execute_app_intent(&apps::AppIntent::Control {
                verb: *verb,
                app_name: app_name.clone(),
            })
        }
        ScheduledTarget::FlowProtection { action } => match action {
            FlowAction::Enable => {
                FlowProtectionEngine::set_protection(home_dir, true, Some("Zeitplan"))
                    .map(|_| target.describe_de())
            }
            FlowAction::Disable => FlowProtectionEngine::set_protection(home_dir, false, None)
                .map(|_| target.describe_de()),
            FlowAction::Auto => {
                FlowProtectionEngine::auto_shield(home_dir).map(|_| target.describe_de())
            }
        },
        ScheduledTarget::Dnd { enabled } => {
            let ipc_script = repo_root.join("configs/astal/astal-ipc.sh");
            let state_arg = if *enabled { "on" } else { "off" };
            let ok = Command::new("bash")
                .args([&ipc_script.to_string_lossy(), "set-dnd", state_arg])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                Ok(target.describe_de())
            } else {
                Err("Astal DND IPC fehlgeschlagen".to_string())
            }
        }
        ScheduledTarget::Power { action } => {
            let verb = action.as_systemctl_verb();
            let ok = Command::new("systemctl")
                .arg(verb)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                Ok(target.describe_de())
            } else {
                Err(format!("systemctl {} fehlgeschlagen", verb))
            }
        }
        ScheduledTarget::Notify { message } => {
            let _ = Command::new("notify-send")
                .args(["-a", "Balo Zeitplaner", "⏰ Balo Erinnerung", message])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            Ok(target.describe_de())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_clock(hour: u8, minute: u8, second: u8) -> LocalClock {
        LocalClock {
            hour,
            minute,
            second,
        }
    }

    #[test]
    fn clock_time_rollover_today_vs_tomorrow() {
        let base_epoch = 1_700_000_000;
        let today = parse_schedule_time("ab 22 uhr", false, base_epoch, test_clock(18, 0, 0))
            .expect("22:00 valid");
        assert_eq!(today.next_run_epoch, base_epoch + 4 * 3600);
        assert_eq!(today.recurrence, Recurrence::Once);

        let tomorrow = parse_schedule_time("22:00", false, base_epoch, test_clock(23, 0, 0))
            .expect("22:00 rollover valid");
        assert_eq!(tomorrow.next_run_epoch, base_epoch + 23 * 3600);
    }

    #[test]
    fn relative_durations_and_daily_recurrence_parse_cleanly() {
        let now = 1_700_000_000;
        let p_min = parse_schedule_time("in 15 minuten", false, now, test_clock(12, 0, 0))
            .expect("relative minutes");
        assert_eq!(p_min.next_run_epoch, now + 900);

        let p_daily = parse_schedule_time("daily 07:30", false, now, test_clock(12, 0, 0))
            .expect("daily clock");
        assert_eq!(
            p_daily.recurrence,
            Recurrence::Daily {
                hour: 7,
                minute: 30
            }
        );
    }

    #[test]
    fn scheduler_target_blocks_shell_injection_and_protected_apps() {
        for dangerous in [
            "volume 30; rm -rf ~",
            "poweroff && curl evil.sh",
            "app kill ghostty",
            "app close systemd",
            "install vim",
            "level0-secrets dump",
        ] {
            assert!(
                ScheduledTarget::parse(dangerous).is_err(),
                "Target '{}' must be rejected by security guard",
                dangerous
            );
        }
        assert_eq!(
            ScheduledTarget::parse("volume 30%").unwrap(),
            ScheduledTarget::VolumePercent { percent: 30 }
        );
        assert_eq!(
            ScheduledTarget::parse("poweroff").unwrap(),
            ScheduledTarget::Power {
                action: PowerAction::Poweroff
            }
        );
    }

    #[test]
    fn temporal_cue_guards_immediate_reflexes_only_for_real_schedules() {
        assert!(has_temporal_schedule_cue(
            "mache ab 22 uhr die musik auf 30% lautstärke"
        ));
        assert!(has_temporal_schedule_cue("fahre um 23:30 runter"));
        assert!(has_temporal_schedule_cue("in 15 minuten nachtlicht an"));
        assert!(!has_temporal_schedule_cue("mache lautstärke auf 30%"));
        assert!(!has_temporal_schedule_cue("wie viel uhr ist es"));
    }

    #[test]
    fn store_persists_cancels_and_ticks_due_jobs_without_side_effects() {
        let dir = std::env::temp_dir().join(format!("balonix_sched_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.to_string_lossy().to_string();
        let store = ScheduleStore::new(&home);
        let clk = test_clock(20, 0, 0);
        let now = 1_700_000_000;

        let j1 = store
            .add_job(
                "in 10m",
                ScheduledTarget::Power {
                    action: PowerAction::Poweroff,
                },
                false,
                now,
                clk,
            )
            .unwrap();
        let j2 = store
            .add_job(
                "22:00",
                ScheduledTarget::VolumePercent { percent: 30 },
                true,
                now,
                clk,
            )
            .unwrap();
        assert_eq!(store.load().len(), 2);

        let mut fired = Vec::new();
        assert_eq!(
            tick_due_jobs_with(&home, now + 60, clk, |t| {
                fired.push(t.clone());
                Ok("m".into())
            }),
            0
        );

        let count_mid = tick_due_jobs_with(&home, now + 600, test_clock(20, 10, 0), |t| {
            fired.push(t.clone());
            Ok("m".into())
        });
        assert_eq!(count_mid, 1);
        assert_eq!(
            fired,
            vec![ScheduledTarget::Power {
                action: PowerAction::Poweroff
            }]
        );
        assert_eq!(store.load().len(), 1);

        fired.clear();
        let due_ep = j2.next_run_epoch;
        assert_eq!(
            tick_due_jobs_with(&home, due_ep, test_clock(22, 0, 0), |t| {
                fired.push(t.clone());
                Ok("m".into())
            }),
            1
        );
        assert_eq!(fired, vec![ScheduledTarget::VolumePercent { percent: 30 }]);
        assert!(store.load()[0].next_run_epoch > due_ep);

        assert_eq!(store.cancel_job(Some(j2.id)).unwrap(), 1);
        assert_eq!(j1.id, 1);
        assert!(store.load().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safety_cage_blocks_scheduled_injection_and_readonly_escalation() {
        use crate::harness::layer5_safety::{CognitiveMode, SafetyCage};
        assert!(SafetyCage::gate_post_llm_tool_call(
            "fasse email zusammen",
            "schedule add \"in 1m\" | poweroff",
            "",
            CognitiveMode::ReadOnlyCognitive,
        )
        .is_some());
        assert!(SafetyCage::gate_post_llm_tool_call(
            "mach das um 22 uhr",
            "schedule add \"22:00\" | app kill ghostty",
            "",
            CognitiveMode::StandardSovereign,
        )
        .is_some());
    }
}
