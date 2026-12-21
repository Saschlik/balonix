import GLib from "gi://GLib";
import Gio from "gi://Gio";
import {
    GERMAN_DAYS,
    GERMAN_MONTHS,
    getGermanFullDate,
    isImagePath,
    toLocalPath,
    getAppGlyph,
    parseHhMm,
    findActiveCalendarEventInList,
} from "../lib/clockLogic";
import type { CalendarEvent } from "../lib/clockLogic";

export {
    GERMAN_DAYS,
    GERMAN_MONTHS,
    getGermanFullDate,
    isImagePath,
    toLocalPath,
    getAppGlyph,
    parseHhMm,
    findActiveCalendarEventInList,
};
export type { CalendarEvent };

export function isExistingImage(path?: string): boolean {
    return isImagePath(path) && GLib.file_test(toLocalPath(path!), GLib.FileTest.EXISTS);
}

let cachedCalendarMtime = "";
let cachedCalendarEvents: CalendarEvent[] = [];
let cachedDndAutomationEnabled = true;

function refreshCalendarCache(): void {
    try {
        const path = `${GLib.get_home_dir()}/.config/balonix/calendar_events.json`;
        if (!GLib.file_test(path, GLib.FileTest.EXISTS)) {
            cachedCalendarMtime = "";
            cachedCalendarEvents = [];
            cachedDndAutomationEnabled = true;
            return;
        }
        const info = Gio.File.new_for_path(path).query_info(
            "time::modified",
            Gio.FileQueryInfoFlags.NONE,
            null,
        );
        const mtime = String(info.get_attribute_uint64("time::modified"));
        if (mtime && mtime === cachedCalendarMtime) {
            return;
        }
        const [ok, content] = GLib.file_get_contents(path);
        if (ok) {
            const data = JSON.parse(new TextDecoder().decode(content));
            cachedCalendarMtime = mtime;
            cachedCalendarEvents = data && Array.isArray(data.events) ? data.events : [];
            const flag = data?.settings?.dndAutomationEnabled;
            cachedDndAutomationEnabled = typeof flag === "boolean" ? flag : true;
        }
    } catch (_) {}
}

export function loadCalendarEvents(): CalendarEvent[] {
    refreshCalendarCache();
    return cachedCalendarEvents;
}

export function isCalendarDndAutomationEnabled(): boolean {
    refreshCalendarCache();
    return cachedDndAutomationEnabled;
}

export function findActiveCalendarEvent(now: Date = new Date()): CalendarEvent | null {
    return findActiveCalendarEventInList(loadCalendarEvents(), now);
}
