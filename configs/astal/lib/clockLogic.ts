export const GERMAN_DAYS = ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"];
export const GERMAN_MONTHS = [
    "Januar", "Februar", "März", "April", "Mai", "Juni",
    "Juli", "August", "September", "Oktober", "November", "Dezember",
];

export function getGermanFullDate(d: Date = new Date()): string {
    const dayName = GERMAN_DAYS[d.getDay()];
    const day = d.getDate();
    const monthName = GERMAN_MONTHS[d.getMonth()];
    const year = d.getFullYear();
    return `${dayName}, ${day}. ${monthName} ${year}`;
}

export function isImagePath(path?: string): boolean {
    return !!path && (path.startsWith("/") || path.startsWith("file://"));
}

export function toLocalPath(path: string): string {
    let local = path.startsWith("file://") ? path.replace(/^file:\/\//, "") : path;
    try {
        local = decodeURIComponent(local);
    } catch (_) {}
    return local;
}

export function getAppGlyph(appName?: string): string {
    const n = (appName || "").toLowerCase();
    if (n.includes("niri") || n.includes("screenshot") || n.includes("grim") || n.includes("foto") || n.includes("bild")) return "󰄀";
    if (n.includes("spotify")) return "󰓇";
    if (n.includes("firefox") || n.includes("zen")) return "󰈹";
    if (n.includes("discord") || n.includes("vesktop") || n.includes("webcord")) return "󰙯";
    if (n.includes("chrome") || n.includes("chromium")) return "󰊯";
    if (n.includes("steam")) return "󰓓";
    if (n.includes("obs")) return "󰑋";
    if (n.includes("vlc")) return "󰕼";
    if (n.includes("mpv")) return "󰐎";
    if (n.includes("terminal") || n.includes("ghostty") || n.includes("kitty") || n.includes("alacritty")) return "󰞷";
    if (n.includes("code") || n.includes("zed")) return "󰨞";
    if (n.includes("mail") || n.includes("thunderbird")) return "󰇮";
    return "󰂚";
}

export interface CalendarEvent {
    id: string;
    title: string;
    date: string;
    startTime?: string;
    endTime?: string;
    source?: string;
    color?: string;
}

export function parseHhMm(value?: string): number | null {
    if (!value) return null;
    const m = /^(\d{1,2}):(\d{2})$/.exec(value.trim());
    if (!m) return null;
    const hh = Number(m[1]);
    const mm = Number(m[2]);
    if (hh < 0 || hh > 24 || mm < 0 || mm > 59) return null;
    if (hh === 24 && mm > 0) return null;
    return hh * 60 + mm;
}

export function isAllDayCalendarEvent(ev: CalendarEvent): boolean {
    const startMin = parseHhMm(ev.startTime);
    if (startMin === null) return true;
    const parsedEnd = parseHhMm(ev.endTime);
    return startMin === 0 && (parsedEnd === null || parsedEnd === 0 || parsedEnd >= 23 * 60 + 59);
}

export function findActiveCalendarEventInList(
    events: CalendarEvent[],
    now: Date = new Date(),
): CalendarEvent | null {
    if (!events.length) return null;
    const y = now.getFullYear();
    const mo = String(now.getMonth() + 1).padStart(2, "0");
    const d = String(now.getDate()).padStart(2, "0");
    const todayStr = `${y}-${mo}-${d}`;
    const nowMin = now.getHours() * 60 + now.getMinutes();

    for (const ev of events) {
        if (!ev || ev.date !== todayStr) continue;
        if (isAllDayCalendarEvent(ev)) continue;
        const startMin = parseHhMm(ev.startTime);
        if (startMin === null) continue;
        const parsedEnd = parseHhMm(ev.endTime);
        const endMin = parsedEnd !== null && parsedEnd > startMin
            ? parsedEnd
            : Math.min(24 * 60, startMin + 60);
        if (nowMin >= startMin && nowMin < endMin) {
            return ev;
        }
    }
    return null;
}

export type QuietReason = "none" | "manual" | "calendar" | "muted";

export interface QuietPresentation {
    active: boolean;
    reason: QuietReason;
    iconName: string;
    headerTooltip: string;
    pillTooltip: string;
}

/**
 * Computes a consistent presentation of the quiet/DND state across both the
 * idle pill and the notification center header button.
 */
export function describeQuietState(
    dnd: boolean,
    calendarDndActive: boolean,
    activeCalendarEventTitle: string,
    audioMuted: boolean,
): QuietPresentation {
    if (dnd) {
        return {
            active: true,
            reason: "manual",
            iconName: "notifications-disabled-symbolic",
            headerTooltip: "Bitte nicht stören: An (Klick zum Ausschalten)",
            pillTooltip: "Bitte nicht stören aktiv · Kalender & Übersicht öffnen",
        };
    }
    if (calendarDndActive) {
        const evLabel = (activeCalendarEventTitle || "").trim();
        return {
            active: true,
            reason: "calendar",
            iconName: "notifications-disabled-symbolic",
            headerTooltip: evLabel
                ? `Bitte nicht stören: Automatisch (Termin: ${evLabel}) · Klick für dauerhaft An`
                : "Bitte nicht stören: Automatisch (Laufender Termin) · Klick für dauerhaft An",
            pillTooltip: evLabel
                ? `Bitte nicht stören (Termin: ${evLabel}) · Kalender & Übersicht öffnen`
                : "Bitte nicht stören (Termin aktiv) · Kalender & Übersicht öffnen",
        };
    }
    if (audioMuted) {
        return {
            active: true,
            reason: "muted",
            iconName: "notifications-disabled-symbolic",
            headerTooltip: "Ruhemodus aktiv (Ton stumm) · Klick für Bitte nicht stören",
            pillTooltip: "Ruhemodus (Ton stumm) · Kalender & Übersicht öffnen",
        };
    }
    return {
        active: false,
        reason: "none",
        iconName: "notifications-symbolic",
        headerTooltip: "Bitte nicht stören: Aus",
        pillTooltip: "Kalender & Übersicht öffnen",
    };
}
