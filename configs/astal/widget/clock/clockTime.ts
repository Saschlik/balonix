import { Variable } from "astal";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import { getGermanFullDate } from "../ClockFormatters";

export type ClockTab = "notifications" | "calendar" | "privacy";

function getCurrentTimeStr(): string {
    try {
        const dt = GLib.DateTime.new_now_local();
        return dt ? (dt.format("%H:%M") || "") : "";
    } catch {
        return "";
    }
}

export const clockTime = Variable(getCurrentTimeStr());
export const clockFullDate = Variable(getGermanFullDate());

let clockTimerId: number | null = null;

function syncClockVariables() {
    const nextTime = getCurrentTimeStr();
    if (nextTime !== clockTime.get()) {
        clockTime.set(nextTime);
    }
    const nextDate = getGermanFullDate();
    if (nextDate !== clockFullDate.get()) {
        clockFullDate.set(nextDate);
    }
}

function scheduleNextClockTick() {
    if (clockTimerId !== null) {
        GLib.source_remove(clockTimerId);
        clockTimerId = null;
    }
    let delayMs = 60000;
    try {
        const dt = GLib.DateTime.new_now_local();
        if (dt) {
            const sec = dt.get_second();
            const ms = Math.floor(dt.get_microsecond() / 1000);
            delayMs = Math.max(250, (60 - sec) * 1000 - ms + 25);
        }
    } catch {}
    clockTimerId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delayMs, () => {
        clockTimerId = null;
        syncClockVariables();
        scheduleNextClockTick();
        return GLib.SOURCE_REMOVE;
    });
}

let started = false;

export function ensureClockTickerStarted() {
    if (started) return;
    started = true;
    scheduleNextClockTick();
    try {
        Gio.DBus.system.signal_subscribe(
            "org.freedesktop.login1",
            "org.freedesktop.login1.Manager",
            "PrepareForSleep",
            "/org/freedesktop/login1",
            null,
            Gio.DBusSignalFlags.NONE,
            (_conn, _sender, _path, _iface, _signal, params) => {
                try {
                    const [sleeping] = params.deep_unpack() as [boolean];
                    if (!sleeping) {
                        syncClockVariables();
                        scheduleNextClockTick();
                    }
                } catch {}
            },
        );
    } catch {}
}
