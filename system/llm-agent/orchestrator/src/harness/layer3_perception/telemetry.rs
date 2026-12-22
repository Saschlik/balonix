//! Hardware, Display, Storage, ZRAM & GPU Telemetry for `PerceptionEngine` (extracted from `layer3_perception.rs`).

use std::ffi::CString;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::{run_output_with_timeout, MonitorOutputItem, PerceptionEngine, PERCEPTION_CMD_TIMEOUT};

impl PerceptionEngine {
    /// Probe all active displays and monitor modes from Niri compositor IPC (< 2 ms, 1.5s TTL cache).
    /// Pure deterministic parsing; 100% universal across any vendor, model, or orientation.
    pub fn probe_display_outputs_list() -> Vec<MonitorOutputItem> {
        type OutputCacheSlot = Option<(Instant, Vec<MonitorOutputItem>)>;
        static OUTPUTS_CACHE: OnceLock<Mutex<OutputCacheSlot>> = OnceLock::new();
        let cache = OUTPUTS_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock() {
            if let Some((ts, cached)) = guard.as_ref() {
                if ts.elapsed() < Duration::from_millis(1500) {
                    return cached.clone();
                }
            }
        }

        let out = run_output_with_timeout(
            Command::new("niri").args(["msg", "-j", "outputs"]),
            PERCEPTION_CMD_TIMEOUT,
        );

        let mut monitors = Vec::new();

        if let Some(output) = out {
            if output.status.success() {
                if let Ok(serde_json::Value::Object(map)) = serde_json::from_slice(&output.stdout) {
                    for (key, val) in map {
                        let name = val
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&key)
                            .to_string();

                        let raw_make = val.get("make").and_then(|v| v.as_str()).unwrap_or("");
                        let clean_make = raw_make
                            .replace("PNP(", "")
                            .replace(')', "")
                            .replace("Inc.", "")
                            .trim()
                            .to_string();
                        let clean_make_low = clean_make.to_lowercase();

                        let raw_model = val.get("model").and_then(|v| v.as_str()).unwrap_or("");
                        let model_label = if clean_make.is_empty()
                            || raw_model.to_lowercase().contains(&clean_make_low)
                        {
                            raw_model.to_string()
                        } else {
                            format!("{} {}", clean_make, raw_model).trim().to_string()
                        };

                        let current_mode_idx = val
                            .get("current_mode")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0) as usize;

                        let modes = val.get("modes").and_then(|v| v.as_array());
                        let (w, h, hz) = if let Some(m_arr) = modes {
                            if let Some(m) = m_arr.get(current_mode_idx) {
                                let width =
                                    m.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                                let height =
                                    m.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                                let mhz = m
                                    .get("refresh_rate")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(60000)
                                    as f64;
                                let hz = (mhz / 1000.0).round() as u32;
                                (width, height, hz)
                            } else {
                                (0, 0, 60)
                            }
                        } else {
                            (0, 0, 60)
                        };

                        let logical = val.get("logical");
                        let (transform, scale, pos_x) = if let Some(log) = logical {
                            let tr = log
                                .get("transform")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Normal")
                                .to_string();
                            let sc = log.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0);
                            let px = log.get("x").and_then(|v| v.as_i64()).unwrap_or(0);
                            (tr, sc, px)
                        } else {
                            ("Normal".to_string(), 1.0, 0)
                        };

                        monitors.push(MonitorOutputItem {
                            name,
                            model: model_label,
                            width: w,
                            height: h,
                            refresh_rate_hz: hz,
                            scale,
                            transform,
                            pos_x,
                        });
                    }
                }
            }
        }

        // Sort left-to-right according to physical desktop layout
        monitors.sort_by_key(|m| m.pos_x);
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((Instant::now(), monitors.clone()));
        }
        monitors
    }

    /// Compact single-line summary of monitors for <system_vitals>.
    pub fn probe_display_outputs() -> String {
        let monitors = Self::probe_display_outputs_list();
        if monitors.is_empty() {
            return "Keine aktiven Niri-Displays erkannt".to_string();
        }
        let parts: Vec<String> = monitors
            .iter()
            .map(|m| {
                let label = if !m.model.is_empty() {
                    format!("{} ({})", m.name, m.model)
                } else {
                    m.name.clone()
                };
                let rot = match m.transform.as_str() {
                    "90" => " (Vertikal 90°)",
                    "270" => " (Vertikal 270°)",
                    "180" => " (180°)",
                    _ => "",
                };
                format!(
                    "{}: {}x{} @ {} Hz{}",
                    label, m.width, m.height, m.refresh_rate_hz, rot
                )
            })
            .collect();
        parts.join(" | ")
    }

    /// Reads cached per-connector DDC/CI / backlight brightness targets from `balonix_brightness.json`.
    pub fn probe_brightness_map() -> std::collections::HashMap<String, (String, u8, bool)> {
        let path =
            Path::new(&crate::harness::get_user_runtime_dir()).join("balonix_brightness.json");
        let Ok(raw) = fs::read_to_string(path) else {
            return std::collections::HashMap::new();
        };
        Self::parse_brightness_map_json(&raw)
    }

    pub(crate) fn parse_brightness_map_json(
        raw: &str,
    ) -> std::collections::HashMap<String, (String, u8, bool)> {
        let mut out = std::collections::HashMap::new();
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(raw)
        else {
            return out;
        };
        for (port, info) in map {
            let name = info
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Monitor")
                .to_string();
            let pct = info
                .get("target")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                .min(100) as u8;
            let supported = info
                .get("supported")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            out.insert(port, (name, pct, supported));
        }
        out
    }

    /// Formats a clear German Markdown overview of monitor brightness in left-to-right Niri order.
    pub fn format_monitor_brightness_report() -> String {
        let monitors = Self::probe_display_outputs_list();
        let brightness = Self::probe_brightness_map();
        Self::format_monitor_brightness_report_from(&monitors, &brightness)
    }

    pub(crate) fn format_monitor_brightness_report_from(
        monitors: &[MonitorOutputItem],
        brightness: &std::collections::HashMap<String, (String, u8, bool)>,
    ) -> String {
        if brightness.is_empty() && monitors.is_empty() {
            return "☀️ **Keine Monitor-Helligkeitsdaten gefunden.**\n*(Läuft `brightness_daemon.py`?)*"
                .to_string();
        }
        if brightness.is_empty() {
            return "☀️ **Noch keine DDC/CI-Helligkeitsdaten in `balonix_brightness.json` vorhanden.**"
                .to_string();
        }

        let mut out = String::from("☀️ **Aktuelle Monitor-Helligkeit (DDC/CI):**\n\n");
        if !monitors.is_empty() {
            let n = monitors.len();
            for (idx, m) in monitors.iter().enumerate() {
                let pos_hint = if n >= 2 {
                    if idx == 0 {
                        " · links"
                    } else if idx + 1 == n {
                        " · rechts"
                    } else if n == 3 && idx == 1 {
                        " · mitte"
                    } else {
                        ""
                    }
                } else {
                    ""
                };
                if let Some((b_name, pct, supported)) = brightness.get(&m.name) {
                    let label = if !m.model.is_empty() {
                        &m.model
                    } else {
                        b_name
                    };
                    let suffix = if *supported {
                        String::new()
                    } else {
                        " *(DDC/CI nicht unterstützt)*".to_string()
                    };
                    out.push_str(&format!(
                        "- **{}** ({}{}): **{} %**{}\n",
                        m.name, label, pos_hint, pct, suffix
                    ));
                } else {
                    out.push_str(&format!("- **{}**{}: *unbekannt*\n", m.name, pos_hint));
                }
            }
            return out;
        }

        let mut entries: Vec<_> = brightness.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        for (port, (name, pct, supported)) in entries {
            let suffix = if *supported {
                String::new()
            } else {
                " *(DDC/CI nicht unterstützt)*".to_string()
            };
            out.push_str(&format!(
                "- **{}** ({}): **{} %**{}\n",
                port, name, pct, suffix
            ));
        }
        out
    }

    /// Formats a clear German Markdown card detailing all connected monitors and exact refresh rates.
    pub fn format_monitor_specs_report() -> String {
        let monitors = Self::probe_display_outputs_list();
        if monitors.is_empty() {
            return "🖥️ **Keine aktiven Displays über den Niri-Compositor erkannt.**\n*(Läuft Niri auf diesem Display-Server?)*".to_string();
        }

        let brightness = Self::probe_brightness_map();
        let mut out = String::from(
            "🖥️ **Deine aktiven Monitore & Bildwiederholraten (Niri Compositor):**\n\n",
        );
        let mut max_hz = 0;
        let mut min_hz = 10000;
        let mut fast_model = String::new();

        for m in &monitors {
            if m.refresh_rate_hz > max_hz {
                max_hz = m.refresh_rate_hz;
                fast_model = if !m.model.is_empty() {
                    m.model.clone()
                } else {
                    m.name.clone()
                };
            }
            if m.refresh_rate_hz < min_hz {
                min_hz = m.refresh_rate_hz;
            }

            let label = if !m.model.is_empty() {
                format!("{} ({})", m.name, m.model)
            } else {
                m.name.clone()
            };

            let orientation = match m.transform.as_str() {
                "90" => ", Vertikal 90°",
                "270" => ", Vertikal 270°",
                "180" => ", 180° gedreht",
                _ => "",
            };

            let scale_str = if (m.scale - 1.0).abs() > 0.05 {
                format!(", Skalierung: {:.1}x", m.scale)
            } else {
                String::new()
            };

            let bright_str = if let Some((_, pct, supported)) = brightness.get(&m.name) {
                if *supported {
                    format!(", Helligkeit: **{} %**", pct)
                } else {
                    String::new()
                }
            } else {
                String::new()
            };

            out.push_str(&format!(
                "- **{}**: **{} Hz** ({}×{} px{}{}{})\n",
                label, m.refresh_rate_hz, m.width, m.height, orientation, scale_str, bright_str
            ));
        }

        out.push('\n');
        if monitors.len() > 1 && max_hz > min_hz {
            out.push_str(&format!(
                "💡 *Hinweis: Dein schnellster Monitor ({}) läuft auf flüssigen **{} Hz** für maximale Reaktionszeit, während weitere Displays auf **{} Hz** getaktet sind.*",
                fast_model, max_hz, min_hz
            ));
        } else if max_hz > 0 {
            out.push_str(&format!(
                "💡 *Hinweis: Alle Monitore laufen synchron mit **{} Hz**.*",
                max_hz
            ));
        }

        out
    }

    /// Single-line summary of storage usage for <system_vitals> (< 0.01 ms via in-process statvfs).
    pub fn probe_disk_space() -> String {
        let mut parts = Vec::new();
        for mount in ["/home", "/"] {
            if let Ok(c_path) = CString::new(mount) {
                // SAFETY: `statvfs` initializes `stat` when returning 0 for a valid NUL-terminated path.
                let (rc, stat) = unsafe {
                    let mut s: libc::statvfs = std::mem::zeroed();
                    let r = libc::statvfs(c_path.as_ptr(), &mut s);
                    (r, s)
                };
                if rc == 0 && stat.f_blocks > 0 {
                    let bsize = if stat.f_frsize > 0 {
                        stat.f_frsize
                    } else {
                        stat.f_bsize
                    };
                    let total_bytes = stat.f_blocks.saturating_mul(bsize);
                    let avail_bytes = stat.f_bavail.saturating_mul(bsize);
                    let used_bytes = total_bytes.saturating_sub(stat.f_bfree.saturating_mul(bsize));
                    let denom = used_bytes.saturating_add(avail_bytes);
                    let pct = if denom > 0 {
                        ((used_bytes as f64 / denom as f64) * 100.0).ceil() as u64
                    } else {
                        0
                    };
                    let fmt_gib = |b: u64| -> String {
                        let gib = b as f64 / (1024.0 * 1024.0 * 1024.0);
                        if gib >= 100.0 {
                            format!("{:.0}G", gib)
                        } else {
                            format!("{:.1}G", gib)
                        }
                    };
                    parts.push(format!(
                        "{}: {} frei von {} ({}% belegt)",
                        mount,
                        fmt_gib(avail_bytes),
                        fmt_gib(total_bytes),
                        pct
                    ));
                }
            }
        }
        if !parts.is_empty() {
            return parts.join(" | ");
        }

        let out = Command::new("df").args(["-h", "-P", "/home", "/"]).output();

        if let Ok(output) = out {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                let mut parts = Vec::new();
                for line in text.lines().skip(1) {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    if cols.len() >= 6 {
                        let size = cols[1];
                        let avail = cols[3];
                        let use_pct = cols[4];
                        let mount = cols[5];
                        parts.push(format!(
                            "{}: {} frei von {} ({} belegt)",
                            mount, avail, size, use_pct
                        ));
                    }
                }
                if !parts.is_empty() {
                    return parts.join(" | ");
                }
            }
        }
        "Speicherbelegung nicht verfügbar".to_string()
    }

    /// Formats a clear German Markdown card detailing available disk space.
    pub fn format_disk_space_report() -> String {
        let out = Command::new("df").args(["-h", "-P", "/home", "/"]).output();

        if let Ok(output) = out {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                let mut report = String::from("💾 **Verfügbarer Festplattenspeicher:**\n\n");
                for line in text.lines().skip(1) {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    if cols.len() >= 6 {
                        let size = cols[1];
                        let avail = cols[3];
                        let use_pct = cols[4];
                        let mount = cols[5];
                        let desc = match mount {
                            "/home" => "**/home** (Nutzerdaten, Projekte & Cache)",
                            "/" => "**/** (Root-Dateisystem, flüchtiges RAM-tmpfs)",
                            _ => mount,
                        };
                        report.push_str(&format!(
                            "- {}: **{} frei** von {} ({} belegt)\n",
                            desc, avail, size, use_pct
                        ));
                    }
                }
                return report;
            }
        }
        "💾 Speicherplatz-Informationen konnten nicht ermittelt werden.".to_string()
    }

    /// Universal ZRAM & Swap Hierarchy Telemetry (< 0.05 ms via Linux sysfs).
    /// Reads `/sys/block/zram0/disksize` and `/sys/block/zram0/mm_stat` to report
    /// macOS-style Compressed Memory metrics (uncompressed data vs. compressed RAM used,
    /// compression ratio, and disk swap backup) on any Linux hardware.
    pub fn probe_zram_telemetry(swap_total_kb: u64, swap_free_kb: u64) -> String {
        let zram_disksize_bytes = fs::read_to_string("/sys/block/zram0/disksize")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0);

        let mm_stat = fs::read_to_string("/sys/block/zram0/mm_stat").ok();
        let (orig_bytes, compr_bytes, mem_used_bytes) = mm_stat
            .as_deref()
            .map(|s| {
                let nums: Vec<u64> = s
                    .split_whitespace()
                    .take(3)
                    .filter_map(|v| v.parse::<u64>().ok())
                    .collect();
                if nums.len() >= 3 {
                    (nums[0], nums[1], nums[2])
                } else {
                    (0, 0, 0)
                }
            })
            .unwrap_or((0, 0, 0));

        let swap_total_gb = swap_total_kb as f64 / 1024.0 / 1024.0;
        let swap_free_gb = swap_free_kb as f64 / 1024.0 / 1024.0;

        if zram_disksize_bytes > 0 {
            let zram_cap_gb = zram_disksize_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
            let disk_swap_gb = (swap_total_gb - zram_cap_gb).max(0.0);
            if orig_bytes >= 1024 * 1024 && compr_bytes > 0 {
                let orig_mb = orig_bytes as f64 / (1024.0 * 1024.0);
                let compr_mb = compr_bytes as f64 / (1024.0 * 1024.0);
                let used_mb = (mem_used_bytes.max(compr_bytes)) as f64 / (1024.0 * 1024.0);
                let ratio = orig_bytes as f64 / compr_bytes as f64;
                let saved_mb = (orig_mb - used_mb).max(0.0);
                if disk_swap_gb > 0.5 {
                    format!(
                        "ZRAM Compressed Memory (zstd): {:.1} MB auf {:.1} MB im RAM komprimiert (Faktor {:.1}x, +{:.1} MB RAM eingespart, Pool {:.1} GB) + {:.1} GB NVMe-Swap-Reserve ({:.1} GB Gesamt-Swap frei)",
                        orig_mb, compr_mb, ratio, saved_mb, zram_cap_gb, disk_swap_gb, swap_free_gb
                    )
                } else {
                    format!(
                        "ZRAM Compressed Memory (zstd): {:.1} MB auf {:.1} MB im RAM komprimiert (Faktor {:.1}x, +{:.1} MB RAM eingespart, Pool {:.1} GB)",
                        orig_mb, compr_mb, ratio, saved_mb, zram_cap_gb
                    )
                }
            } else if disk_swap_gb > 0.5 {
                format!(
                    "ZRAM Compressed Memory (zstd): {:.1} GB RAM-Kompressionspool bereit + {:.1} GB NVMe-Swap-Reserve ({:.1} GB Gesamt-Swap frei)",
                    zram_cap_gb, disk_swap_gb, swap_free_gb
                )
            } else {
                format!(
                    "ZRAM Compressed Memory (zstd): {:.1} GB RAM-Kompressionspool bereit",
                    zram_cap_gb
                )
            }
        } else if swap_total_gb > 0.1 {
            format!(
                "Swap-Reserve: {:.1} GB frei von {:.1} GB",
                swap_free_gb, swap_total_gb
            )
        } else {
            String::new()
        }
    }

    /// Probes transient VRAM held by Balo's own On-Demand `llama-server` worker across
    /// NVIDIA (`nvidia-smi`), AMD Radeon / Intel Arc (`/proc/<pid>/fdinfo` DRM memory).
    /// This VRAM is automatically released to 0 MB when launching games or 3D/creative apps.
    pub fn probe_llama_vram_mb() -> u64 {
        // 1. NVIDIA compute process table
        if Path::new("/dev/nvidiactl").exists() {
            if let Ok(out) = Command::new("nvidia-smi")
                .args([
                    "--query-compute-apps=process_name,used_gpu_memory",
                    "--format=csv,noheader,nounits",
                ])
                .output()
            {
                if out.status.success() {
                    let text = String::from_utf8_lossy(&out.stdout);
                    let mut total_mb = 0u64;
                    for line in text.lines() {
                        if line.contains("llama-server") {
                            if let Some(mem_str) = line.split(',').nth(1) {
                                if let Ok(mb) = mem_str.trim().parse::<u64>() {
                                    total_mb += mb;
                                }
                            }
                        }
                    }
                    if total_mb > 0 {
                        return total_mb;
                    }
                }
            }
        }

        // 2. Universal Linux DRM fdinfo (`drm-memory-vram:`) for AMD Radeon / Intel Arc / Xe
        if let Ok(out) = Command::new("pgrep").args(["-x", "llama-server"]).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for pid_str in text.lines() {
                    let pid = pid_str.trim();
                    if pid.is_empty() {
                        continue;
                    }
                    let fdinfo_dir = format!("/proc/{}/fdinfo", pid);
                    let mut max_vram_kb = 0u64;
                    if let Ok(entries) = fs::read_dir(&fdinfo_dir) {
                        for entry in entries.flatten() {
                            if let Ok(content) = fs::read_to_string(entry.path()) {
                                for line in content.lines() {
                                    if let Some(rest) = line.strip_prefix("drm-memory-vram:") {
                                        let kb = rest
                                            .split_whitespace()
                                            .next()
                                            .and_then(|v| v.parse::<u64>().ok())
                                            .unwrap_or(0);
                                        if kb > max_vram_kb {
                                            max_vram_kb = kb;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if max_vram_kb > 0 {
                        return max_vram_kb / 1024;
                    }
                }
            }
        }

        0
    }

    /// Vendor-Agnostic GPU Discovery & Telemetry (NVIDIA, AMD Radeon, Intel Arc / Xe / iGPU).
    /// Zero hardcoding: Uses generic Linux PCI inspection, sysfs DRM, and driver bridges.
    pub fn probe_gpu_telemetry() -> Option<String> {
        let llama_vram_mb = Self::probe_llama_vram_mb();

        // 1. NVIDIA telemetry if nvidia-smi is available (returns GPU name directly without lspci)
        if Path::new("/dev/nvidiactl").exists() {
            if let Ok(out) = Command::new("nvidia-smi")
                .args([
                    "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu",
                    "--format=csv,noheader,nounits",
                ])
                .output()
            {
                if out.status.success() {
                    let text = String::from_utf8_lossy(&out.stdout);
                    if let Some(line) = text.lines().next() {
                        let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
                        if parts.len() >= 5 {
                            let used_mb = parts[2].parse::<u64>().unwrap_or(0);
                            let total_mb = parts[3].parse::<u64>().unwrap_or(0);
                            if llama_vram_mb > 0 && used_mb > llama_vram_mb && total_mb >= used_mb {
                                let app_vram_mb = used_mb - llama_vram_mb;
                                let game_free_mb = total_mb - app_vram_mb;
                                return Some(format!(
                                    "{} (Auslastung: {}%, VRAM: {} / {} MB belegt [davon nur {} MB durch Desktop/Apps + {} MB temporär durch Balo On-Demand-LLM, wird bei Spielstart automatisch freigegeben -> {} MB VRAM frei für Spiele], Temperatur: {}°C)",
                                    parts[0], parts[1], used_mb, total_mb, app_vram_mb, llama_vram_mb, game_free_mb, parts[4]
                                ));
                            }
                            return Some(format!(
                                "{} (Auslastung: {}%, VRAM: {} / {} MB belegt, Temperatur: {}°C)",
                                parts[0], parts[1], parts[2], parts[3], parts[4]
                            ));
                        }
                    }
                }
            }
        }

        // 2. Cached PCI Device Name via lspci (only probed once per process for AMD/Intel GPUs)
        static PCI_GPU_MODEL: OnceLock<Option<String>> = OnceLock::new();
        let pci_model = PCI_GPU_MODEL
            .get_or_init(|| {
                Command::new("lspci").output().ok().and_then(|out| {
                    if out.status.success() {
                        let text = String::from_utf8_lossy(&out.stdout);
                        for line in text.lines() {
                            let l_low = line.to_lowercase();
                            if l_low.contains("vga compatible controller")
                                || l_low.contains("3d controller")
                                || l_low.contains("display controller")
                            {
                                if let Some(pos) = line.find(": ") {
                                    let name = line[pos + 2..].trim();
                                    return Some(name.to_string());
                                }
                            }
                        }
                    }
                    None
                })
            })
            .clone();

        // 3. AMD Radeon telemetry via Linux sysfs DRM
        let drm_dir = Path::new("/sys/class/drm");
        if let Ok(entries) = fs::read_dir(drm_dir) {
            for entry in entries.flatten() {
                let dev_path = entry.path().join("device");
                let busy_path = dev_path.join("gpu_busy_percent");
                let vram_used_path = dev_path.join("mem_info_vram_used");
                let vram_total_path = dev_path.join("mem_info_vram_total");

                if busy_path.exists() {
                    let busy = fs::read_to_string(&busy_path)
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    let v_used_mb = fs::read_to_string(&vram_used_path)
                        .ok()
                        .and_then(|s| s.trim().parse::<u64>().ok())
                        .map(|b| b / (1024 * 1024));
                    let v_total_mb = fs::read_to_string(&vram_total_path)
                        .ok()
                        .and_then(|s| s.trim().parse::<u64>().ok())
                        .map(|b| b / (1024 * 1024));

                    let vram_str = match (v_used_mb, v_total_mb) {
                        (Some(u), Some(t)) if llama_vram_mb > 0 && u > llama_vram_mb && t >= u => {
                            let app_vram = u - llama_vram_mb;
                            let game_free = t - app_vram;
                            format!(
                                "VRAM: {} / {} MB belegt [davon {} MB Desktop/Apps + {} MB Balo On-Demand-LLM -> {} MB frei für Spiele]",
                                u, t, app_vram, llama_vram_mb, game_free
                            )
                        }
                        (Some(u), Some(t)) => format!("VRAM: {} / {} MB belegt", u, t),
                        _ => "VRAM dynamisch".to_string(),
                    };

                    let gpu_label = pci_model
                        .clone()
                        .unwrap_or_else(|| "AMD Radeon GPU".to_string());
                    return Some(format!(
                        "{} (Auslastung: {}%, {})",
                        gpu_label, busy, vram_str
                    ));
                }
            }
        }

        // 4. Intel Arc / Xe / Generic DRM fallback
        if let Some(name) = pci_model {
            return Some(format!(
                "{} (Linux Direct Rendering Manager / DRM aktiv)",
                name
            ));
        }

        None
    }

    pub(crate) fn parse_hwmon_millidegrees(raw: &str) -> Option<f32> {
        let milli = raw.trim().parse::<i64>().ok()?;
        let celsius = (milli as f32) / 1000.0;
        (1.0..=150.0).contains(&celsius).then_some(celsius)
    }

    /// Reads Linux hardware & NVMe/CPU/GPU temperatures strictly from kernel sysfs (< 2 ms).
    pub fn format_temperature_sensors_report() -> String {
        let mut readings: Vec<(String, String, f32)> = Vec::new();
        let mut seen_labels = std::collections::HashSet::new();

        if let Ok(hwmons) = fs::read_dir("/sys/class/hwmon") {
            let mut hw_paths: Vec<std::path::PathBuf> =
                hwmons.flatten().map(|e| e.path()).collect();
            hw_paths.sort();
            for hw_dir in hw_paths {
                let chip = fs::read_to_string(hw_dir.join("name"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let chip_label = match chip.as_str() {
                    "k10temp" => "CPU (k10temp)".to_string(),
                    "coretemp" => "CPU (coretemp)".to_string(),
                    "zenpower" => "CPU (zenpower)".to_string(),
                    "nvme" => "NVMe SSD".to_string(),
                    "amdgpu" => "GPU (amdgpu)".to_string(),
                    "acpitz" => "ACPI Thermal".to_string(),
                    other if !other.is_empty() => other.to_string(),
                    _ => "Sensor".to_string(),
                };
                if let Ok(files) = fs::read_dir(&hw_dir) {
                    let mut temp_inputs: Vec<String> = files
                        .flatten()
                        .filter_map(|e| {
                            let fname = e.file_name().to_string_lossy().into_owned();
                            (fname.starts_with("temp") && fname.ends_with("_input"))
                                .then_some(fname)
                        })
                        .collect();
                    temp_inputs.sort();
                    for input_name in temp_inputs {
                        let Ok(raw) = fs::read_to_string(hw_dir.join(&input_name)) else {
                            continue;
                        };
                        let Some(c) = Self::parse_hwmon_millidegrees(&raw) else {
                            continue;
                        };
                        let label_name = input_name.replace("_input", "_label");
                        let sub_label = fs::read_to_string(hw_dir.join(label_name))
                            .ok()
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| input_name.trim_end_matches("_input").to_string());
                        let key = format!("{}:{}", chip_label, sub_label);
                        if seen_labels.insert(key) {
                            readings.push((chip_label.clone(), sub_label, c));
                        }
                    }
                }
            }
        }

        if readings.is_empty() {
            if let Ok(zones) = fs::read_dir("/sys/class/thermal") {
                let mut z_paths: Vec<std::path::PathBuf> =
                    zones.flatten().map(|e| e.path()).collect();
                z_paths.sort();
                for z_dir in z_paths {
                    let name = z_dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if !name.starts_with("thermal_zone") {
                        continue;
                    }
                    let Ok(raw) = fs::read_to_string(z_dir.join("temp")) else {
                        continue;
                    };
                    let Some(c) = Self::parse_hwmon_millidegrees(&raw) else {
                        continue;
                    };
                    let z_type = fs::read_to_string(z_dir.join("type"))
                        .unwrap_or_else(|_| name.to_string())
                        .trim()
                        .to_string();
                    readings.push(("Thermal Zone".to_string(), z_type, c));
                }
            }
        }

        let gpu_line = Self::probe_gpu_telemetry();
        if readings.is_empty() && gpu_line.is_none() {
            return "🌡️ **Keine Temperatursensoren im Kernel-Sysfs gefunden.**".to_string();
        }

        let mut out = String::from("🌡️ **Aktuelle System- & Hardware-Temperaturen:**\n\n");
        for (chip, sub, celsius) in &readings {
            out.push_str(&format!(
                "- **{}** ({}): **{:.1} °C**\n",
                chip, sub, celsius
            ));
        }
        if let Some(gpu) = gpu_line {
            out.push_str(&format!("- **GPU:** {}\n", gpu));
        }
        out
    }
}

#[cfg(test)]
mod telemetry_tests {
    use super::*;

    #[test]
    fn parses_millidegrees_plausibly() {
        assert_eq!(
            PerceptionEngine::parse_hwmon_millidegrees("45250\n"),
            Some(45.25)
        );
        assert_eq!(PerceptionEngine::parse_hwmon_millidegrees("0"), None);
        assert_eq!(PerceptionEngine::parse_hwmon_millidegrees("250000"), None);
    }

    #[test]
    fn formats_monitor_brightness_in_left_to_right_order() {
        let monitors = vec![
            MonitorOutputItem {
                name: "OUT-L".into(),
                model: "Monitor L".into(),
                width: 1920,
                height: 1200,
                refresh_rate_hz: 60,
                scale: 1.0,
                transform: "Normal".into(),
                pos_x: 0,
            },
            MonitorOutputItem {
                name: "OUT-R".into(),
                model: "Monitor R".into(),
                width: 1920,
                height: 1200,
                refresh_rate_hz: 60,
                scale: 1.0,
                transform: "Normal".into(),
                pos_x: 3840,
            },
        ];
        let map = PerceptionEngine::parse_brightness_map_json(
            r#"{"OUT-L":{"name":"Monitor L","target":10,"supported":true},"OUT-R":{"name":"Monitor R","target":80,"supported":true}}"#,
        );
        let report = PerceptionEngine::format_monitor_brightness_report_from(&monitors, &map);
        assert!(report.contains("OUT-L"));
        assert!(report.contains("**10 %**"));
        assert!(report.contains("OUT-R"));
        assert!(report.contains("**80 %**"));
        assert!(report.find("OUT-L").unwrap() < report.find("OUT-R").unwrap());
    }
}
