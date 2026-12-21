//! Persistenter Store für geplante Aktionen (`~/.local/share/balonix/state/scheduled_actions.json`).

use super::parse::{
    compute_next_clock_epoch, parse_schedule_time, LocalClock, Recurrence, ScheduledTarget,
};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledJob {
    pub id: u64,
    pub created_at_epoch: u64,
    pub next_run_epoch: u64,
    pub local_time_label: String,
    pub recurrence: Recurrence,
    pub target: ScheduledTarget,
}

pub struct ScheduleStore {
    state_dir: PathBuf,
    file_path: PathBuf,
}

impl ScheduleStore {
    pub fn new(home_dir: &str) -> Self {
        let state_dir = PathBuf::from(home_dir).join(".local/share/balonix/state");
        let file_path = state_dir.join("scheduled_actions.json");
        Self {
            state_dir,
            file_path,
        }
    }

    pub fn load(&self) -> Vec<ScheduledJob> {
        fs::read_to_string(&self.file_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, jobs: &[ScheduledJob]) -> Result<(), String> {
        fs::create_dir_all(&self.state_dir)
            .map_err(|e| format!("State-Verzeichnis nicht anlegbar: {}", e))?;
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = self.state_dir.join(format!(
            ".scheduled_actions.{}.{}.tmp",
            std::process::id(),
            seq
        ));
        let json = serde_json::to_string_pretty(jobs)
            .map_err(|e| format!("JSON-Serialisierung fehlgeschlagen: {}", e))?;
        fs::write(&tmp, json).map_err(|e| format!("Schreiben fehlgeschlagen: {}", e))?;
        fs::rename(&tmp, &self.file_path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("Atomares Speichern fehlgeschlagen: {}", e)
        })
    }

    fn with_lock<F, R>(&self, f: F) -> Result<R, String>
    where
        F: FnOnce(&Self) -> Result<R, String>,
    {
        fs::create_dir_all(&self.state_dir)
            .map_err(|e| format!("State-Verzeichnis nicht anlegbar: {}", e))?;
        let lock_path = self.state_dir.join(".scheduled_actions.lock");
        let pid_str = std::process::id().to_string();

        let mut acquired = false;
        for _ in 0..30 {
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(mut lf) => {
                    let _ = lf.write_all(pid_str.as_bytes());
                    acquired = true;
                    break;
                }
                Err(_) => {
                    if let Ok(holder) = fs::read_to_string(&lock_path) {
                        if let Ok(pid) = holder.trim().parse::<u32>() {
                            if pid != std::process::id()
                                && !Path::new(&format!("/proc/{}", pid)).exists()
                            {
                                let _ = fs::remove_file(&lock_path);
                                continue;
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
        if !acquired {
            return Err("Zeitplaner-Lock belegt, bitte erneut versuchen.".to_string());
        }

        let res = f(self);
        let _ = fs::remove_file(&lock_path);
        res
    }

    pub fn add_job(
        &self,
        when_spec: &str,
        target: ScheduledTarget,
        daily: bool,
        now_epoch: u64,
        now_clock: LocalClock,
    ) -> Result<ScheduledJob, String> {
        let parsed = parse_schedule_time(when_spec, daily, now_epoch, now_clock)?;
        self.with_lock(|s| {
            let mut jobs = s.load();
            let next_id = jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
            let job = ScheduledJob {
                id: next_id,
                created_at_epoch: now_epoch,
                next_run_epoch: parsed.next_run_epoch,
                local_time_label: parsed.label,
                recurrence: parsed.recurrence,
                target,
            };
            jobs.push(job.clone());
            s.save(&jobs)?;
            Ok(job)
        })
    }

    pub fn cancel_job(&self, id: Option<u64>) -> Result<usize, String> {
        self.with_lock(|s| {
            let mut jobs = s.load();
            let before = jobs.len();
            match id {
                None => jobs.clear(),
                Some(target_id) => jobs.retain(|j| j.id != target_id),
            }
            let removed = before.saturating_sub(jobs.len());
            if removed > 0 {
                s.save(&jobs)?;
            }
            Ok(removed)
        })
    }

    pub fn pop_due_jobs(
        &self,
        now_epoch: u64,
        now_clock: LocalClock,
    ) -> Result<Vec<ScheduledJob>, String> {
        if !self.file_path.exists() {
            return Ok(Vec::new());
        }
        self.with_lock(|s| {
            let jobs = s.load();
            let mut due = Vec::new();
            let mut remaining = Vec::new();

            for mut job in jobs {
                if job.next_run_epoch <= now_epoch {
                    due.push(job.clone());
                    if let Recurrence::Daily { hour, minute } = job.recurrence {
                        let mut next_ep =
                            compute_next_clock_epoch(now_epoch, now_clock, hour, minute);
                        if next_ep <= now_epoch {
                            next_ep = now_epoch + 86_400;
                        }
                        job.next_run_epoch = next_ep;
                        remaining.push(job);
                    }
                } else {
                    remaining.push(job);
                }
            }

            if !due.is_empty() {
                s.save(&remaining)?;
            }
            Ok(due)
        })
    }
}
