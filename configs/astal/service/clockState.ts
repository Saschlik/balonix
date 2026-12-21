import { Variable } from "astal";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import { CONFIGS_DIR } from "./paths";

export type ClockAppTab = "timer" | "pomodoro" | "alarm" | "stopwatch" | "world";

export interface PrimaryPillTimer {
    id: string;
    source: "clock_timer" | "pomodoro" | "alarm" | "schedule" | "time_tracker";
    label: string;
    formattedTime: string;
    remainingSecs: number;
    status: "running" | "paused" | "ringing";
    extraCount: number;
    targetTab: ClockAppTab;
    canPause: boolean;
    tooltip: string;
}

const SOUND_CANDIDATES = [
    "/run/current-system/sw/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga",
    "/run/current-system/sw/share/sounds/freedesktop/stereo/complete.oga",
];

function getStateDir(): string {
    const xdg = (GLib.getenv("XDG_DATA_HOME") || "").trim();
    const base = xdg || `${GLib.get_home_dir()}/.local/share`;
    return `${base}/balonix/state`;
}

function formatCountdown(totalSecs: number): string {
    const s = Math.max(0, Math.floor(totalSecs));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const sec = s % 60;
    const pad = (n: number) => String(n).padStart(2, "0");
    if (h > 0) return `${h}:${pad(m)}:${pad(sec)}`;
    return `${pad(m)}:${pad(sec)}`;
}

function readJsonSafe(path: string): any | null {
    try {
        if (!GLib.file_test(path, GLib.FileTest.EXISTS)) return null;
        const [ok, bytes] = GLib.file_get_contents(path);
        if (!ok || !bytes) return null;
        return JSON.parse(new TextDecoder().decode(bytes));
    } catch {
        return null;
    }
}

function writeJsonAtomic(path: string, data: any): void {
    try {
        const dir = GLib.path_get_dirname(path);
        GLib.mkdir_with_parents(dir, 0o700);
        const tmp = `${path}.${GLib.get_monotonic_time()}.tmp`;
        const text = JSON.stringify(data, null, 2) + "\n";
        GLib.file_set_contents(tmp, text);
        Gio.File.new_for_path(tmp).move(
            Gio.File.new_for_path(path),
            Gio.FileCopyFlags.OVERWRITE,
            null,
            null,
        );
    } catch (e) {
        console.error("clockState write error:", e);
    }
}

function describeScheduleTarget(target: any): string {
    if (!target || typeof target !== "object") return "Balo-Timer";
    switch (target.kind) {
        case "flow_protection":
            return target.action === "enable"
                ? "Flow-Protection"
                : target.action === "auto"
                    ? "Flow-Auto"
                    : "Flow-Schutz aus";
        case "notify":
            return String(target.message || "Erinnerung");
        case "volume_percent":
            return `Lautstärke ${target.percent ?? ""}%`;
        case "brightness_percent":
            return `Helligkeit ${target.percent ?? ""}%`;
        case "nightlight_kelvin":
            return `Nachtlicht ${target.kelvin ?? ""}K`;
        case "nightlight_off":
            return "Nachtlicht aus";
        case "dnd":
            return target.enabled ? "Nicht stören" : "DND aus";
        case "theme_mode":
            return target.dark ? "Dark Mode" : "Light Mode";
        case "power":
            return `System: ${target.action || ""}`;
        case "app_control":
            return `App: ${target.app_name || ""}`;
        default:
            return "Balo-Timer";
    }
}

function triggerDesktopAlert(title: string, body: string): void {
    const soundPath = SOUND_CANDIDATES.find((p) => GLib.file_test(p, GLib.FileTest.EXISTS));
    if (soundPath) {
        for (const [bin, args] of [
            ["pw-play", [soundPath]],
            ["paplay", [soundPath]],
            ["mpv", ["--no-video", "--really-quiet", soundPath]],
        ] as Array<[string, string[]]>) {
            if (GLib.find_program_in_path(bin)) {
                try {
                    Gio.Subprocess.new([bin, ...args], Gio.SubprocessFlags.NONE);
                    break;
                } catch {}
            }
        }
    }
    if (GLib.find_program_in_path("notify-send")) {
        try {
            Gio.Subprocess.new(
                ["notify-send", "-a", "Balonix Uhr", title, body],
                Gio.SubprocessFlags.NONE,
            );
        } catch {}
    }
}

class ClockStateService {
    public readonly primaryTimer = Variable<PrimaryPillTimer | null>(null);

    private readonly stateDir: string;
    private readonly clockPath: string;
    private readonly schedulePath: string;
    private readonly trackerPath: string;
    private dirMonitor: Gio.FileMonitor | null = null;
    private reloadDebounce: number | null = null;
    private tickTimer: number | null = null;
    private tickIntervalMs = 0;

    private clockData: any = null;
    private scheduleData: any[] = [];
    private trackerData: any = null;

    constructor() {
        this.stateDir = getStateDir();
        this.clockPath = `${this.stateDir}/clock_state.json`;
        this.schedulePath = `${this.stateDir}/scheduled_actions.json`;
        this.trackerPath = `${this.stateDir}/time_tracker.json`;

        try {
            GLib.mkdir_with_parents(this.stateDir, 0o700);
            const dirFile = Gio.File.new_for_path(this.stateDir);
            this.dirMonitor = dirFile.monitor_directory(Gio.FileMonitorFlags.NONE, null);
            this.dirMonitor.connect("changed", (_mon, file) => {
                const name = file?.get_basename() || "";
                if (
                    name === "clock_state.json" ||
                    name === "scheduled_actions.json" ||
                    name === "time_tracker.json"
                ) {
                    this.scheduleReload();
                }
            });
        } catch (e) {
            console.error("clockState monitor setup failed:", e);
        }

        this.reloadFromDisk();
    }

    private scheduleReload(): void {
        if (this.reloadDebounce !== null) {
            GLib.source_remove(this.reloadDebounce);
        }
        this.reloadDebounce = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 60, () => {
            this.reloadDebounce = null;
            this.reloadFromDisk();
            return GLib.SOURCE_REMOVE;
        });
    }

    private reloadFromDisk(): void {
        this.clockData = readJsonSafe(this.clockPath);
        const sched = readJsonSafe(this.schedulePath);
        this.scheduleData = Array.isArray(sched) ? sched : [];
        this.trackerData = readJsonSafe(this.trackerPath);
        this.evaluateState();
    }

    private setTickInterval(ms: number): void {
        if (this.tickIntervalMs === ms && (ms === 0 || this.tickTimer !== null)) return;
        if (this.tickTimer !== null) {
            GLib.source_remove(this.tickTimer);
            this.tickTimer = null;
        }
        this.tickIntervalMs = ms;
        if (ms > 0) {
            this.tickTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
                this.evaluateState();
                return GLib.SOURCE_CONTINUE;
            });
        }
    }

    private evaluateState(): void {
        const now = Math.floor(Date.now() / 1000);
        const dtNow = GLib.DateTime.new_now_local();
        const todayStr = dtNow ? (dtNow.format("%Y-%m-%d") || "") : "";
        const curHour = dtNow ? dtNow.get_hour() : 0;
        const curMin = dtNow ? dtNow.get_minute() : 0;
        // GLib day_of_week: 1=Mon..7=Sun -> Python weekday 0=Mon..6=Sun
        const pyWeekday = dtNow ? (dtNow.get_day_of_week() - 1) : 0;

        let clockChanged = false;
        const pendingAlerts: Array<[string, string]> = [];

        if (this.clockData && typeof this.clockData === "object") {
            // 1. Timers alert check
            if (Array.isArray(this.clockData.timers)) {
                for (const t of this.clockData.timers) {
                    if (!t || typeof t !== "object") continue;
                    const endEp = Number(t.end_epoch || 0);
                    const firedEp = Number(t.fired_epoch || 0);
                    if (t.status === "running" && endEp > 0 && now >= endEp) {
                        t.status = "finished";
                        t.remaining_secs = 0;
                        if (firedEp === 0) {
                            t.ringing = true;
                            t.fired_epoch = now;
                            pendingAlerts.push([
                                `⏰ ${t.label || "Timer"} abgelaufen`,
                                "Timer in Balonix Uhr ist fertig.",
                            ]);
                        }
                        clockChanged = true;
                    } else if (t.ringing && firedEp > 0 && (now - firedEp) > 45) {
                        t.ringing = false;
                        clockChanged = true;
                    }
                }
            }

            // 2. Pomodoro alert check
            const pomo = this.clockData.pomodoro;
            if (pomo && typeof pomo === "object") {
                const endEp = Number(pomo.end_epoch || 0);
                const firedEp = Number(pomo.fired_epoch || 0);
                if (pomo.running && endEp > 0 && now >= endEp) {
                    pomo.running = false;
                    pomo.remaining_secs = 0;
                    if (firedEp === 0) {
                        pomo.ringing = true;
                        pomo.fired_epoch = now;
                        const msg = pomo.phase === "work"
                            ? "Fokus-Einheit abgeschlossen — Zeit für eine Pause!"
                            : "Pause beendet — bereit für die nächste Einheit!";
                        pendingAlerts.push(["🍅 Balonix Fokus", msg]);
                    }
                    clockChanged = true;
                } else if (pomo.ringing && firedEp > 0 && (now - firedEp) > 45) {
                    pomo.ringing = false;
                    clockChanged = true;
                }
            }

            // 3. Alarms check
            if (Array.isArray(this.clockData.alarms)) {
                for (const a of this.clockData.alarms) {
                    if (!a || typeof a !== "object") continue;
                    if (!a.enabled) {
                        if (a.ringing) {
                            a.ringing = false;
                            clockChanged = true;
                        }
                        continue;
                    }
                    const snoozeEp = Number(a.snooze_until_epoch || 0);
                    if (snoozeEp > 0 && now >= snoozeEp) {
                        a.snooze_until_epoch = 0;
                        a.ringing = true;
                        a.fired_epoch = now;
                        a.last_fired_date = todayStr;
                        clockChanged = true;
                        pendingAlerts.push([
                            `⏰ Wecker: ${a.label || "Schlummern beendet"}`,
                            `${String(curHour).padStart(2, "0")}:${String(curMin).padStart(2, "0")} Uhr`,
                        ]);
                        continue;
                    }
                    const days = Array.isArray(a.days) ? a.days : [];
                    const dayOk = days.length === 0 || days.includes(pyWeekday);
                    if (
                        dayOk &&
                        Number(a.hour) === curHour &&
                        Number(a.minute) === curMin &&
                        a.last_fired_date !== todayStr
                    ) {
                        a.last_fired_date = todayStr;
                        a.ringing = true;
                        a.fired_epoch = now;
                        if (days.length === 0) {
                            a.enabled = false;
                        }
                        clockChanged = true;
                        pendingAlerts.push([
                            `⏰ Wecker ${String(a.hour).padStart(2, "0")}:${String(a.minute).padStart(2, "0")}`,
                            String(a.label || "Balonix Uhr"),
                        ]);
                    } else if (a.ringing && Number(a.fired_epoch || 0) > 0 && (now - Number(a.fired_epoch)) > 45) {
                        a.ringing = false;
                        clockChanged = true;
                    }
                }
            }

            if (clockChanged) {
                writeJsonAtomic(this.clockPath, this.clockData);
            }
        }

        for (const [title, body] of pendingAlerts) {
            triggerDesktopAlert(title, body);
        }

        // Collect active items across all sources
        const candidates: Array<PrimaryPillTimer & { priority: number }> = [];
        let hasEnabledAlarms = false;

        if (this.clockData && typeof this.clockData === "object") {
            if (Array.isArray(this.clockData.timers)) {
                for (const t of this.clockData.timers) {
                    if (!t || typeof t !== "object") continue;
                    const tid = String(t.id || "");
                    const label = String(t.label || "Timer");
                    if (t.ringing) {
                        candidates.push({
                            id: tid,
                            source: "clock_timer",
                            label,
                            formattedTime: "00:00",
                            remainingSecs: 0,
                            status: "ringing",
                            extraCount: 0,
                            targetTab: "timer",
                            canPause: false,
                            tooltip: `${label} abgelaufen! Klicken zum Öffnen.`,
                            priority: 0,
                        });
                    } else if (t.status === "running") {
                        const rem = Math.max(0, Number(t.end_epoch || 0) - now);
                        const ft = formatCountdown(rem);
                        candidates.push({
                            id: tid,
                            source: "clock_timer",
                            label,
                            formattedTime: ft,
                            remainingSecs: rem,
                            status: "running",
                            extraCount: 0,
                            targetTab: "timer",
                            canPause: true,
                            tooltip: `${label} · ${ft} verbleibend\nKlick: Balonix Uhr · Mittelklick: Pause`,
                            priority: 1,
                        });
                    } else if (t.status === "paused" && Number(t.remaining_secs || 0) > 0) {
                        const rem = Number(t.remaining_secs || 0);
                        const ft = formatCountdown(rem);
                        candidates.push({
                            id: tid,
                            source: "clock_timer",
                            label,
                            formattedTime: ft,
                            remainingSecs: rem,
                            status: "paused",
                            extraCount: 0,
                            targetTab: "timer",
                            canPause: true,
                            tooltip: `${label} (Pausiert: ${ft})\nKlick: Balonix Uhr · Mittelklick: Weiter`,
                            priority: 2,
                        });
                    }
                }
            }

            const pomo = this.clockData.pomodoro;
            if (pomo && typeof pomo === "object") {
                const phName = pomo.phase === "short_break"
                    ? "Kurze Pause"
                    : pomo.phase === "long_break"
                        ? "Lange Pause"
                        : "Fokus";
                if (pomo.ringing) {
                    candidates.push({
                        id: "pomodoro",
                        source: "pomodoro",
                        label: phName,
                        formattedTime: "00:00",
                        remainingSecs: 0,
                        status: "ringing",
                        extraCount: 0,
                        targetTab: "pomodoro",
                        canPause: false,
                        tooltip: `${phName} beendet! Klicken für Balonix Uhr.`,
                        priority: 0,
                    });
                } else if (pomo.running) {
                    const rem = Math.max(0, Number(pomo.end_epoch || 0) - now);
                    const ft = formatCountdown(rem);
                    candidates.push({
                        id: "pomodoro",
                        source: "pomodoro",
                        label: phName,
                        formattedTime: ft,
                        remainingSecs: rem,
                        status: "running",
                        extraCount: 0,
                        targetTab: "pomodoro",
                        canPause: true,
                        tooltip: `Pomodoro ${phName} · ${ft}\nKlick: Balonix Uhr · Mittelklick: Pause`,
                        priority: 1,
                    });
                } else {
                    const phaseTotal = (
                        pomo.phase === "short_break"
                            ? Number(pomo.short_break_mins || 5)
                            : pomo.phase === "long_break"
                                ? Number(pomo.long_break_mins || 15)
                                : Number(pomo.work_mins || 25)
                    ) * 60;
                    const rem = Number(pomo.remaining_secs || 0);
                    if (rem > 0 && rem < phaseTotal) {
                        const ft = formatCountdown(rem);
                        candidates.push({
                            id: "pomodoro",
                            source: "pomodoro",
                            label: phName,
                            formattedTime: ft,
                            remainingSecs: rem,
                            status: "paused",
                            extraCount: 0,
                            targetTab: "pomodoro",
                            canPause: true,
                            tooltip: `Pomodoro ${phName} (Pausiert: ${ft})`,
                            priority: 2,
                        });
                    }
                }
            }

            if (Array.isArray(this.clockData.alarms)) {
                for (const a of this.clockData.alarms) {
                    if (!a || typeof a !== "object") continue;
                    if (a.enabled) hasEnabledAlarms = true;
                    const aid = String(a.id || "");
                    if (a.ringing) {
                        candidates.push({
                            id: aid,
                            source: "alarm",
                            label: String(a.label || "Wecker"),
                            formattedTime: `${String(a.hour || 0).padStart(2, "0")}:${String(a.minute || 0).padStart(2, "0")}`,
                            remainingSecs: 0,
                            status: "ringing",
                            extraCount: 0,
                            targetTab: "alarm",
                            canPause: false,
                            tooltip: `Wecker: ${a.label || "Alarm"}! Klicken zum Ausschalten.`,
                            priority: 0,
                        });
                    } else if (Number(a.snooze_until_epoch || 0) > now) {
                        const rem = Number(a.snooze_until_epoch) - now;
                        const ft = formatCountdown(rem);
                        candidates.push({
                            id: aid,
                            source: "alarm",
                            label: `Schlummern: ${a.label || "Wecker"}`,
                            formattedTime: ft,
                            remainingSecs: rem,
                            status: "running",
                            extraCount: 0,
                            targetTab: "alarm",
                            canPause: false,
                            tooltip: `Schlummern · ${ft}`,
                            priority: 1,
                        });
                    }
                }
            }
        }

        // Scheduled actions (`scheduled_actions.json` once within 12h)
        for (const job of this.scheduleData) {
            if (!job || typeof job !== "object") continue;
            if (job.recurrence?.kind !== "once") continue;
            const nextEp = Number(job.next_run_epoch || 0);
            const rem = nextEp - now;
            if (rem > 0 && rem <= 43200) {
                const desc = describeScheduleTarget(job.target);
                const ft = formatCountdown(rem);
                candidates.push({
                    id: `sched-${job.id}`,
                    source: "schedule",
                    label: desc,
                    formattedTime: ft,
                    remainingSecs: rem,
                    status: "running",
                    extraCount: 0,
                    targetTab: "timer",
                    canPause: false,
                    tooltip: `Balo Zeitplan #${job.id}: ${desc} (${ft})\nKlick: Balonix Uhr öffnen`,
                    priority: 1,
                });
            }
        }

        // Time tracker target (`time_tracker.json`)
        const ttActive = this.trackerData?.active;
        if (ttActive && typeof ttActive === "object" && Number(ttActive.target_minutes || 0) > 0) {
            const endEp = Number(ttActive.started_epoch || 0) + Number(ttActive.target_minutes) * 60;
            const rem = endEp - now;
            if (rem > 0) {
                const ft = formatCountdown(rem);
                const proj = String(ttActive.project || "Fokus");
                candidates.push({
                    id: "time-tracker",
                    source: "time_tracker",
                    label: proj,
                    formattedTime: ft,
                    remainingSecs: rem,
                    status: "running",
                    extraCount: 0,
                    targetTab: "timer",
                    canPause: false,
                    tooltip: `Projekt-Timer »${proj}« · ${ft}\nKlick: Balonix Uhr öffnen`,
                    priority: 1,
                });
            }
        }

        if (candidates.length === 0) {
            this.primaryTimer.set(null);
            this.setTickInterval(hasEnabledAlarms ? 15000 : 0);
            return;
        }

        candidates.sort((a, b) => (a.priority - b.priority) || (a.remainingSecs - b.remainingSecs));
        const winner = candidates[0];
        winner.extraCount = Math.max(0, candidates.length - 1);
        this.primaryTimer.set(winner);

        const hasRunningOrRinging = candidates.some((c) => c.status === "running" || c.status === "ringing");
        this.setTickInterval(hasRunningOrRinging ? 1000 : (hasEnabledAlarms ? 15000 : 0));
    }

    public openClockApp(tab: string = "timer"): void {
        const cleanTab = tab.replace(/[^a-zA-Z0-9_-]/g, "") || "timer";
        const arg = `--tab=${cleanTab}`;
        const hasBin = Boolean(GLib.find_program_in_path("balonix-clock"));
        try {
            if (hasBin) {
                if (GLib.find_program_in_path("uwsm")) {
                    Gio.Subprocess.new(["uwsm", "app", "--", "balonix-clock", arg], Gio.SubprocessFlags.NONE);
                } else {
                    Gio.Subprocess.new(["balonix-clock", arg], Gio.SubprocessFlags.NONE);
                }
            } else {
                const mainPy = GLib.canonicalize_filename(`${CONFIGS_DIR}/../experience/clock/main.py`, null);
                Gio.Subprocess.new(["python3", mainPy, arg], Gio.SubprocessFlags.NONE);
            }
        } catch (e) {
            console.error("Failed to launch Balonix Uhr:", e);
        }
    }

    public onPillClicked(): void {
        const cur = this.primaryTimer.get();
        if (!cur) {
            this.openClockApp("timer");
            return;
        }
        if (cur.status === "ringing" && this.clockData && typeof this.clockData === "object") {
            for (const t of this.clockData.timers || []) {
                if (t) t.ringing = false;
            }
            if (this.clockData.pomodoro) {
                this.clockData.pomodoro.ringing = false;
            }
            for (const a of this.clockData.alarms || []) {
                if (a) a.ringing = false;
            }
            writeJsonAtomic(this.clockPath, this.clockData);
            this.evaluateState();
        }
        this.openClockApp(cur.targetTab);
    }

    public togglePrimaryPause(): void {
        const cur = this.primaryTimer.get();
        if (!cur || !cur.canPause || !this.clockData) return;
        const now = Math.floor(Date.now() / 1000);

        if (cur.source === "clock_timer") {
            const t = (this.clockData.timers || []).find((x: any) => String(x?.id || "") === cur.id);
            if (!t) return;
            if (t.status === "running") {
                t.remaining_secs = Math.max(0, Number(t.end_epoch || 0) - now);
                t.status = "paused";
                t.end_epoch = 0;
            } else {
                const rem = Number(t.remaining_secs || t.duration_secs || 60);
                t.status = "running";
                t.end_epoch = now + rem;
                t.fired_epoch = 0;
                t.ringing = false;
            }
            writeJsonAtomic(this.clockPath, this.clockData);
            this.evaluateState();
        } else if (cur.source === "pomodoro" && this.clockData.pomodoro) {
            const p = this.clockData.pomodoro;
            if (p.running) {
                p.remaining_secs = Math.max(0, Number(p.end_epoch || 0) - now);
                p.running = false;
                p.end_epoch = 0;
            } else {
                const rem = Number(p.remaining_secs || (Number(p.work_mins || 25) * 60));
                p.running = true;
                p.end_epoch = now + rem;
                p.fired_epoch = 0;
                p.ringing = false;
            }
            writeJsonAtomic(this.clockPath, this.clockData);
            this.evaluateState();
        }
    }

    public destroy(): void {
        this.setTickInterval(0);
        if (this.reloadDebounce !== null) {
            GLib.source_remove(this.reloadDebounce);
            this.reloadDebounce = null;
        }
        if (this.dirMonitor) {
            try { this.dirMonitor.cancel(); } catch {}
            this.dirMonitor = null;
        }
    }
}

export const clockState = new ClockStateService();
