"""
BalonixOS System & Hardware Info Domain (`balo_engine.domains.system_info`)
Hardware-agnostic, single source of truth for:
- Live power consumption in Watts: CPU (RAPL / hwmon), GPU (hwmon / amdgpu / i915 / xe / nvidia-smi), Battery discharge rate
- Hardware telemetry: CPU model/cores/temp/load, GPU model/temp/VRAM/load, RAM usage, Disk usage, Uptime
- OS & Fastfetch identity: BalonixOS / NixOS version, Linux kernel, Niri version, active NixOS generation & rollback history
- Media player status (playerctl: artist, title, playback state)
- Ultra-compact LLM state snapshot & deep system telemetry report
"""

import os
import re
import glob
import json
import time
import shutil
import platform
import datetime
import subprocess
from typing import Dict, Any, List, Optional


_RAPL_CACHE_FILE = os.path.expanduser("~/.cache/balonix/rapl_energy_sample.json")


class SystemInfoDomain:
    """Unified, Hardware-Agnostic System & Telemetry Controller for BalonixOS."""

    @staticmethod
    def _run_cmd(cmd: List[str], timeout: float = 1.5) -> str:
        try:
            res = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
            if res.returncode == 0:
                return res.stdout.strip()
        except Exception:
            pass
        return ""

    @staticmethod
    def _read_file(path: str) -> str:
        try:
            with open(path, "r", encoding="utf-8", errors="ignore") as f:
                return f.read().strip()
        except Exception:
            return ""

    @classmethod
    def _measure_cpu_power_watts(cls) -> Optional[float]:
        """
        Measures live CPU package power in Watts across any hardware:
        1. Linux hwmon power sensors (e.g., zenpower, k10temp, coretemp, acpi_power)
        2. Linux powercap RAPL energy counters (/sys/class/powercap/intel-rapl:0/energy_uj, works on Intel & AMD Zen)
        """
        # 1. Check direct hwmon power sensors for CPU
        for hwmon_dir in glob.glob("/sys/class/hwmon/hwmon*"):
            name = cls._read_file(os.path.join(hwmon_dir, "name")).lower()
            if any(k in name for k in ("k10temp", "zenpower", "coretemp", "cpu", "fam15h_power")):
                for pfile in ("power1_average", "power1_input"):
                    raw_uw = cls._read_file(os.path.join(hwmon_dir, pfile))
                    if raw_uw.isdigit():
                        watts = int(raw_uw) / 1_000_000.0
                        if 0.5 <= watts <= 500.0:
                            return round(watts, 1)

        # 2. Check RAPL energy_uj counter (Intel & AMD Ryzen on modern Linux kernels)
        rapl_Candidates = [
            "/sys/class/powercap/intel-rapl:0/energy_uj",
            "/sys/class/powercap/intel-rapl/intel-rapl:0/energy_uj",
        ]
        rapl_path = next((p for p in rapl_Candidates if os.access(p, os.R_OK)), None)
        if rapl_path:
            try:
                e_now = int(cls._read_file(rapl_path))
                t_now = time.time()
                # Short 60ms sample for immediate live accuracy
                time.sleep(0.06)
                e_after = int(cls._read_file(rapl_path))
                t_after = time.time()
                dt = t_after - t_now
                if dt > 0 and e_after >= e_now:
                    watts = (e_after - e_now) / (dt * 1_000_000.0)
                    if 0.5 <= watts <= 500.0:
                        return round(watts, 1)
            except Exception:
                pass

        return None

    @classmethod
    def _measure_cpu_temp_c(cls) -> Optional[float]:
        """Reads CPU temperature in °C from hardware-agnostic hwmon or thermal_zone."""
        preferred_names = ("k10temp", "zenpower", "coretemp", "cpu_thermal", "acpitz", "thinkpad")
        fallback_temp = None
        for hwmon_dir in glob.glob("/sys/class/hwmon/hwmon*"):
            name = cls._read_file(os.path.join(hwmon_dir, "name")).lower()
            raw_t = cls._read_file(os.path.join(hwmon_dir, "temp1_input"))
            if raw_t.isdigit():
                c = int(raw_t) / 1000.0
                if 10.0 <= c <= 115.0:
                    if any(k in name for k in preferred_names):
                        return round(c, 1)
                    if fallback_temp is None:
                        fallback_temp = round(c, 1)
        if fallback_temp is not None:
            return fallback_temp

        for tz in glob.glob("/sys/class/thermal/thermal_zone*/temp"):
            raw_t = cls._read_file(tz)
            if raw_t.isdigit():
                c = int(raw_t) / 1000.0
                if 10.0 <= c <= 115.0:
                    return round(c, 1)
        return None

    @classmethod
    def _discover_gpus(cls) -> List[Dict[str, Any]]:
        """
        Hardware-agnostic GPU discovery & live telemetry across NVIDIA, AMD, Intel, and integrated/virtual GPUs.
        Returns a list of GPU dicts with name, driver, power_draw_w, power_limit_w, temp_c, util_pct, vram_used_mib, vram_total_mib.
        """
        gpus: List[Dict[str, Any]] = []

        # 1. Try nvidia-smi if available (handles NVIDIA discrete/mobile GPUs)
        if shutil.which("nvidia-smi"):
            nv_out = cls._run_cmd([
                "nvidia-smi",
                "--query-gpu=name,power.draw,power.limit,temperature.gpu,utilization.gpu,memory.used,memory.total,driver_version",
                "--format=csv,noheader,nounits"
            ])
            if nv_out:
                for line in nv_out.splitlines():
                    parts = [p.strip() for p in line.split(",")]
                    if len(parts) >= 7:
                        def _parse_float(s: str) -> Optional[float]:
                            try:
                                return round(float(s), 1)
                            except Exception:
                                return None

                        gpus.append({
                            "vendor": "NVIDIA",
                            "name": parts[0],
                            "power_draw_w": _parse_float(parts[1]),
                            "power_limit_w": _parse_float(parts[2]),
                            "temp_c": _parse_float(parts[3]),
                            "util_pct": _parse_float(parts[4]),
                            "vram_used_mib": _parse_float(parts[5]),
                            "vram_total_mib": _parse_float(parts[6]),
                            "driver": f"NVIDIA {parts[7]}" if len(parts) > 7 else "nvidia",
                        })

        # 2. Inspect Linux DRM (/sys/class/drm/card*) for AMD (amdgpu), Intel (i915/xe), or any non-NVIDIA GPU
        for card_path in sorted(glob.glob("/sys/class/drm/card[0-9]*")):
            if "-" in os.path.basename(card_path):
                continue
            dev_dir = os.path.join(card_path, "device")
            if not os.path.exists(dev_dir):
                continue

            uevent = cls._read_file(os.path.join(dev_dir, "uevent"))
            driver_match = re.search(r"DRIVER=([^\n]+)", uevent)
            driver = driver_match.group(1).strip() if driver_match else ""
            if driver == "nvidia" and gpus:
                # Already captured with full metrics via nvidia-smi
                continue

            vendor_id = cls._read_file(os.path.join(dev_dir, "vendor")).lower()
            vendor_name = {
                "0x1002": "AMD",
                "0x8086": "Intel",
                "0x10de": "NVIDIA",
                "0x1af4": "VirtIO",
            }.get(vendor_id, "GPU")

            # Read hwmon under this DRM device (works for amdgpu, i915, xe, nouveau)
            power_draw_w = None
            power_limit_w = None
            temp_c = None
            for hm in glob.glob(os.path.join(dev_dir, "hwmon/hwmon*")):
                for p_field in ("power1_average", "power1_input"):
                    raw_p = cls._read_file(os.path.join(hm, p_field))
                    if raw_p.isdigit():
                        power_draw_w = round(int(raw_p) / 1_000_000.0, 1)
                        break
                raw_cap = cls._read_file(os.path.join(hm, "power1_cap"))
                if raw_cap.isdigit():
                    power_limit_w = round(int(raw_cap) / 1_000_000.0, 1)
                raw_temp = cls._read_file(os.path.join(hm, "temp1_input"))
                if raw_temp.isdigit():
                    temp_c = round(int(raw_temp) / 1000.0, 1)

            util_pct = None
            raw_busy = cls._read_file(os.path.join(dev_dir, "gpu_busy_percent"))
            if raw_busy.isdigit():
                util_pct = float(raw_busy)

            vram_used_mib = None
            vram_total_mib = None
            raw_vu = cls._read_file(os.path.join(dev_dir, "mem_info_vram_used"))
            raw_vt = cls._read_file(os.path.join(dev_dir, "mem_info_vram_total"))
            if raw_vu.isdigit() and raw_vt.isdigit():
                vram_used_mib = round(int(raw_vu) / (1024 * 1024), 0)
                vram_total_mib = round(int(raw_vt) / (1024 * 1024), 0)

            # Resolve readable model name via lspci if pci slot is in uevent
            gpu_name = f"{vendor_name} ({driver or os.path.basename(card_path)})"
            pci_match = re.search(r"PCI_SLOT_NAME=([^\n]+)", uevent)
            if pci_match and shutil.which("lspci"):
                slot = pci_match.group(1).strip()
                lspci_line = cls._run_cmd(["lspci", "-s", slot])
                if ":" in lspci_line:
                    gpu_name = lspci_line.split(":", 2)[-1].strip()

            gpus.append({
                "vendor": vendor_name,
                "name": gpu_name,
                "power_draw_w": power_draw_w,
                "power_limit_w": power_limit_w,
                "temp_c": temp_c,
                "util_pct": util_pct,
                "vram_used_mib": vram_used_mib,
                "vram_total_mib": vram_total_mib,
                "driver": driver or "drm",
            })

        return gpus

    @classmethod
    def get_system_identity(cls) -> Dict[str, Any]:
        """
        Hardware-agnostic OS, Kernel, CPU, Storage, and Fastfetch identity.
        Works on any Linux/NixOS workstation, laptop, or VM.
        """
        # 1. OS Release (/etc/os-release)
        os_pretty = "BalonixOS (NixOS)"
        os_version = ""
        os_codename = ""
        os_rel = cls._read_file("/etc/os-release")
        for line in os_rel.splitlines():
            if line.startswith("PRETTY_NAME="):
                os_pretty = line.split("=", 1)[1].strip('"')
            elif line.startswith("VERSION_ID="):
                os_version = line.split("=", 1)[1].strip('"')
            elif line.startswith("VERSION_CODENAME="):
                os_codename = line.split("=", 1)[1].strip('"')

        nixos_ver = cls._read_file("/run/current-system/nixos-version") or os_version
        kernel_ver = f"{platform.system()} {platform.release()}"
        arch = platform.machine()

        # 2. CPU Model & Core/Thread Count
        cpu_model = platform.processor() or "Unbekannte CPU"
        logical_cores = os.cpu_count() or 1
        cpu_mhz = None
        cpuinfo = cls._read_file("/proc/cpuinfo")
        for line in cpuinfo.splitlines():
            if "model name" in line and ":" in line:
                cpu_model = line.split(":", 1)[1].strip()
                break
            elif "Hardware" in line and ":" in line and cpu_model == "Unbekannte CPU":
                cpu_model = line.split(":", 1)[1].strip()
        for line in cpuinfo.splitlines():
            if "cpu MHz" in line and ":" in line:
                try:
                    cpu_mhz = round(float(line.split(":", 1)[1].strip()), 0)
                    break
                except Exception:
                    pass

        # 3. Niri Compositor Version
        niri_ver = cls._run_cmd(["niri", "--version"], timeout=0.8) or "niri"

        # 4. Primary Persistent Filesystem Storage (handles standard /, Btrfs /nix, and /home)
        disk_info = {}
        try:
            best_du = None
            best_mount = "/"
            for candidate_mount in ("/home", "/nix", "/"):
                if os.path.exists(candidate_mount):
                    du = shutil.disk_usage(candidate_mount)
                    if best_du is None or du.total > best_du.total:
                        best_du = du
                        best_mount = candidate_mount
            if best_du and best_du.total > 0:
                disk_info = {
                    "mount": best_mount,
                    "total_gib": round(best_du.total / (1024 ** 3), 1),
                    "used_gib": round(best_du.used / (1024 ** 3), 1),
                    "free_gib": round(best_du.free / (1024 ** 3), 1),
                    "pct_used": int(round((best_du.used / best_du.total) * 100)),
                }
        except Exception:
            pass

        return {
            "os_name": "BalonixOS",
            "os_pretty": os_pretty,
            "nixos_version": nixos_ver,
            "os_codename": os_codename,
            "kernel": kernel_ver,
            "architecture": arch,
            "hostname": platform.node(),
            "cpu_model": cpu_model,
            "cpu_threads": logical_cores,
            "cpu_mhz": cpu_mhz,
            "compositor": niri_ver,
            "disk_root": disk_info,
        }

    @classmethod
    def get_hardware_status(cls) -> Dict[str, Any]:
        """Queries live GPU/CPU power draw in Watts, temperatures, CPU load, RAM, Battery, and Uptime."""
        gpus = cls._discover_gpus()
        primary_gpu = gpus[0] if gpus else {}

        gpu_draw_w = primary_gpu.get("power_draw_w")
        gpu_limit_w = primary_gpu.get("power_limit_w")
        gpu_temp_c = primary_gpu.get("temp_c")
        gpu_util_pct = primary_gpu.get("util_pct")
        vram_u = primary_gpu.get("vram_used_mib")
        vram_t = primary_gpu.get("vram_total_mib")

        gpu_power_str = f"{gpu_draw_w}W" if gpu_draw_w is not None else ("--" if gpu_limit_w is None else f"-- (Limit {gpu_limit_w}W)")
        gpu_temp_str = f"{int(gpu_temp_c)}°C" if gpu_temp_c is not None else "--"
        gpu_mem_str = f"{int(vram_u)} / {int(vram_t)} MiB" if (vram_u is not None and vram_t is not None) else "--"

        cpu_power_w = cls._measure_cpu_power_watts()
        cpu_temp_c = cls._measure_cpu_temp_c()

        # CPU Load
        cpu_load = "--"
        cpu_load_1m = 0.0
        cpu_load_5m = 0.0
        try:
            parts = cls._read_file("/proc/loadavg").split()
            if len(parts) >= 2:
                cpu_load = parts[0]
                cpu_load_1m = float(parts[0])
                cpu_load_5m = float(parts[1])
        except Exception:
            pass

        # RAM Usage
        ram_used_pct = "--"
        total_gib = 0.0
        used_gib = 0.0
        free_gib = 0.0
        pct_used = 0
        try:
            mem = {}
            for line in cls._read_file("/proc/meminfo").splitlines():
                p = line.split(":")
                if p[0] == "MemTotal":
                    mem["total_kb"] = int(p[1].strip().split()[0])
                elif p[0] == "MemAvailable":
                    mem["avail_kb"] = int(p[1].strip().split()[0])

            if "total_kb" in mem and "avail_kb" in mem:
                total_gib = round(mem["total_kb"] / (1024 * 1024), 1)
                free_gib = round(mem["avail_kb"] / (1024 * 1024), 1)
                used_gib = round(total_gib - free_gib, 1)
                pct_used = int((used_gib / total_gib) * 100) if total_gib > 0 else 0
                ram_used_pct = f"{pct_used}%"
        except Exception:
            pass

        # Uptime
        uptime_str = "--"
        uptime_secs = 0.0
        try:
            uptime_secs = float(cls._read_file("/proc/uptime").split()[0])
            hours = int(uptime_secs // 3600)
            minutes = int((uptime_secs % 3600) // 60)
            uptime_str = f"{hours}h {minutes}m"
        except Exception:
            pass

        # Power / Battery (Laptops & UPS)
        bat_paths = glob.glob("/sys/class/power_supply/BAT*")
        battery_pct = 100
        battery_status = "AC/Desktop"
        battery_watts = None
        is_mobile = False
        if bat_paths:
            bdir = bat_paths[0]
            is_mobile = True
            cap_s = cls._read_file(os.path.join(bdir, "capacity"))
            if cap_s.isdigit():
                battery_pct = int(cap_s)
            st_s = cls._read_file(os.path.join(bdir, "status"))
            if st_s:
                battery_status = st_s
            p_now = cls._read_file(os.path.join(bdir, "power_now"))
            if p_now.isdigit():
                battery_watts = round(int(p_now) / 1_000_000.0, 1)
            else:
                c_now = cls._read_file(os.path.join(bdir, "current_now"))
                v_now = cls._read_file(os.path.join(bdir, "voltage_now"))
                if c_now.isdigit() and v_now.isdigit():
                    battery_watts = round((int(c_now) * int(v_now)) / 1_000_000_000_000.0, 1)

        # Total measured power consumption in Watts
        measured_components_w = 0.0
        has_power_sensor = False
        if gpu_draw_w is not None:
            measured_components_w += gpu_draw_w
            has_power_sensor = True
        if cpu_power_w is not None:
            measured_components_w += cpu_power_w
            has_power_sensor = True

        total_power_w = battery_watts if (battery_watts and battery_status == "Discharging") else (round(measured_components_w, 1) if has_power_sensor else None)

        return {
            "gpus": gpus,
            "gpuName": primary_gpu.get("name", "Keine dedizierte GPU erkannt"),
            "gpuDriver": primary_gpu.get("driver", ""),
            "gpuPower": gpu_power_str,
            "gpu_power_draw_w": gpu_draw_w,
            "gpu_power_limit_w": gpu_limit_w,
            "gpuTemp": gpu_temp_str,
            "gpu_temp_c": gpu_temp_c,
            "gpu_util_pct": gpu_util_pct,
            "gpuMemory": gpu_mem_str,
            "cpu_power_w": cpu_power_w,
            "cpu_temp_c": cpu_temp_c,
            "total_measured_power_w": total_power_w,
            "cpuLoad": cpu_load,
            "cpu_load_1m": cpu_load_1m,
            "cpu_load_5m": cpu_load_5m,
            "ramUsage": ram_used_pct,
            "memory": {
                "total_gib": total_gib,
                "used_gib": used_gib,
                "free_gib": free_gib,
                "pct_used": pct_used,
            },
            "uptime": uptime_str,
            "uptime_seconds": uptime_secs,
            "power": {
                "battery_pct": battery_pct,
                "status": battery_status,
                "is_mobile": is_mobile,
                "battery_watts": battery_watts,
                "gpu_watts": gpu_draw_w,
                "gpu_limit_watts": gpu_limit_w,
                "cpu_watts": cpu_power_w,
                "total_measured_watts": total_power_w,
            },
        }

    @classmethod
    def get_nixos_status(cls) -> Dict[str, Any]:
        """Retrieves active NixOS generation and history of past generations."""
        profiles_dir = "/nix/var/nix/profiles"
        current_gen_num = None
        gen_str = "--"

        try:
            target = os.readlink(os.path.join(profiles_dir, "system"))
            m = re.search(r"system-([0-9]+)-link", target)
            if m:
                current_gen_num = int(m.group(1))
                gen_str = f"Gen {current_gen_num}"
        except Exception:
            pass

        generations = []
        if os.path.exists(profiles_dir):
            for fname in os.listdir(profiles_dir):
                m = re.match(r"^system-(\d+)-link$", fname)
                if m:
                    g_num = int(m.group(1))
                    fpath = os.path.join(profiles_dir, fname)
                    try:
                        stat = os.lstat(fpath)
                        dt = datetime.datetime.fromtimestamp(stat.st_mtime)

                        kernel_ver = ""
                        klink = os.path.join(fpath, "kernel")
                        if os.path.islink(klink):
                            ktarget = os.readlink(klink)
                            km = re.search(r"linux-([a-zA-Z0-9\._-]+)", ktarget)
                            if km:
                                kernel_ver = km.group(1)

                        generations.append({
                            "number": g_num,
                            "current": (g_num == current_gen_num),
                            "date": dt.strftime("%d.%m.%Y %H:%M"),
                            "timestamp": stat.st_mtime,
                            "kernel": kernel_ver or platform.release(),
                        })
                    except Exception:
                        pass

        generations.sort(key=lambda g: g["number"], reverse=True)

        return {
            "generation": gen_str,
            "current_generation": current_gen_num,
            "total_generations": len(generations),
            "generations": generations[:30],
        }

    @classmethod
    def get_media_status(cls) -> Dict[str, Any]:
        """Queries active media players via playerctl."""
        raw = cls._run_cmd([
            "playerctl",
            "metadata",
            "--format",
            "{{status}}:::{{playerName}}:::{{artist}}:::{{title}}:::{{album}}",
        ], timeout=1.0)

        if raw:
            parts = raw.split(":::")
            status = parts[0] if len(parts) > 0 else "Unknown"
            player = parts[1] if len(parts) > 1 else "Unknown"
            artist = parts[2] if len(parts) > 2 else ""
            title = parts[3] if len(parts) > 3 else ""
            album = parts[4] if len(parts) > 4 else ""
            return {
                "has_media": True,
                "status": status,
                "player": player,
                "artist": artist,
                "title": title,
                "album": album,
            }

        return {
            "has_media": False,
            "status": "Stopped",
            "player": "",
            "artist": "",
            "title": "",
            "album": "",
        }

    @classmethod
    def control_media(cls, action: str) -> Dict[str, Any]:
        """Controls media playback: play-pause, play, pause, next, previous."""
        valid_actions = ["play-pause", "play", "pause", "next", "previous", "stop"]
        act = action.lower().strip()
        if act not in valid_actions:
            return {"success": False, "error": f"Ungültige Aktion: {action}"}

        cls._run_cmd(["playerctl", act])
        return {"success": True, "action": act, "media": cls.get_media_status()}

    @classmethod
    def get_compact_snapshot(cls) -> Dict[str, Any]:
        """
        Comprehensive, hardware-agnostic LLM desktop snapshot including OS/Fastfetch identity,
        live Watts, GPU/CPU telemetry, and rich monitor/HDR/VRR details.
        """
        from balo_engine.context import ContextEngine
        from balo_engine.domains.audio import AudioDomain
        from balo_engine.domains.theme import ThemeDomain
        from balo_engine.domains.display import DisplayDomain

        ident = cls.get_system_identity()
        hw = cls.get_hardware_status()
        nix = cls.get_nixos_status()
        media = cls.get_media_status()
        audio = AudioDomain.get_status()
        theme = ThemeDomain.get_status()
        disp = DisplayDomain.get_status()
        ctx = ContextEngine.get_full_context()

        active_sink = "Default"
        for s in audio.get("sinks", []):
            if s.get("is_default"):
                active_sink = s.get("name", "Default")
                break

        monitor_summaries = []
        for m in disp.get("monitors", []):
            port = m.get("port", "")
            make_model = f"{m.get('make', '')} {m.get('model', '')}".strip() or port
            mode_lbl = m.get("mode_label") or m.get("mode") or ""
            max_hz = m.get("max_hz")
            scale = m.get("scale", 1.0)
            vrr = "VRR:Ja" if m.get("vrr_supported") else "VRR:Nein"
            if m.get("vrr_enabled"):
                vrr = "VRR:Aktiv"
            hdr_hw = "HDR-Hardware:Ja" if m.get("hdr_supported") else "HDR-Hardware:Nein (SDR-Panel)"
            hdr_str = f"{hdr_hw} ({m.get('hdr_details', '')})" if m.get("hdr_details") else hdr_hw
            max_hz_str = f", Max:{max_hz}Hz" if max_hz else ""
            monitor_summaries.append(
                f"{port} [{make_model}]: {mode_lbl}{max_hz_str}, Scale:{scale}x, {vrr}, {hdr_str}"
            )

        return {
            "identity": ident,
            "nixos_generation": str(nix.get("current_generation", 1)),
            "nixos_total_generations": nix.get("total_generations", 1),
            "theme": theme.get("mode", "dark"),
            "audio": {
                "sink": active_sink,
                "volume": int(round(audio.get("volume", 0.5) * 100)),
                "spatial_7_1": audio.get("surround_active", False),
            },
            "media": media,
            "power": hw.get("power", {}),
            "gpus": hw.get("gpus", []),
            "memory": hw.get("memory", {}),
            "cpu": {
                "model": ident.get("cpu_model"),
                "threads": ident.get("cpu_threads"),
                "load_1m": hw.get("cpu_load_1m", 0.0),
                "load_5m": hw.get("cpu_load_5m", 0.0),
                "temp_c": hw.get("cpu_temp_c"),
                "power_w": hw.get("cpu_power_w"),
            },
            "uptime": hw.get("uptime", "--"),
            "monitors": monitor_summaries,
            "monitors_raw": [{k: v for k, v in m.items() if k != "modes"} for m in disp.get("monitors", [])],
            "idle_inhibit": disp.get("idle_inhibit", disp.get("idle_inhibited", False)),
            "focused_window": {
                "app_id": ctx.get("focused_app_id", "desktop"),
                "title": (ctx.get("window_title", "") or "")[:60],
            },
            "open_windows": [w.get("app_id") for w in ctx.get("open_windows", []) if w.get("app_id")],
            "security": "LEVEL_0_ENCRYPTED_TPM2_ACTIVE",
        }
