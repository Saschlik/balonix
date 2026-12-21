import test from "node:test";
import assert from "node:assert/strict";
import {
    getGermanFullDate,
    isImagePath,
    toLocalPath,
    getAppGlyph,
    parseHhMm,
    isAllDayCalendarEvent,
    findActiveCalendarEventInList,
    describeQuietState,
} from "../../configs/astal/lib/clockLogic.ts";
import type { CalendarEvent } from "../../configs/astal/lib/clockLogic.ts";

test("getGermanFullDate formats German weekday, day, month, and year", () => {
    const sample = new Date(2026, 11, 6, 10, 30, 0); // Sunday, Dec 6, 2026
    assert.equal(getGermanFullDate(sample), "Sonntag, 6. Dezember 2026");
});

test("isImagePath and toLocalPath handle file URIs and decoding safely", () => {
    assert.equal(isImagePath("/tmp/icon.png"), true);
    assert.equal(isImagePath("file:///tmp/my%20icon.png"), true);
    assert.equal(isImagePath("audio-volume-high"), false);
    assert.equal(isImagePath(undefined), false);

    assert.equal(toLocalPath("file:///tmp/my%20icon.png"), "/tmp/my icon.png");
    assert.equal(toLocalPath("file:///tmp/bad%ZZ"), "/tmp/bad%ZZ");
});

test("getAppGlyph matches known applications and returns default glyph otherwise", () => {
    assert.equal(getAppGlyph("Spotify"), "󰓇");
    assert.equal(getAppGlyph("Zen Browser"), "󰈹");
    assert.equal(getAppGlyph("Ghostty"), "󰞷");
    assert.equal(getAppGlyph("Unknown App"), "󰂚");
});

test("parseHhMm validates boundaries accurately", () => {
    assert.equal(parseHhMm("00:00"), 0);
    assert.equal(parseHhMm("9:05"), 545);
    assert.equal(parseHhMm("24:00"), 1440);
    assert.equal(parseHhMm("24:01"), null);
    assert.equal(parseHhMm("25:00"), null);
    assert.equal(parseHhMm("invalid"), null);
    assert.equal(parseHhMm(""), null);
});

test("findActiveCalendarEventInList matches active windows, ignores all-day and other dates", () => {
    const now = new Date(2026, 11, 6, 14, 30, 0); // 2026-12-06 14:30
    const events: CalendarEvent[] = [
        { id: "all-day", title: "Ganztägig", date: "2026-12-06" },
        { id: "other-day", title: "Morgen", date: "2026-12-07", startTime: "14:00", endTime: "15:00" },
        { id: "ended", title: "Vorbei", date: "2026-12-06", startTime: "13:30", endTime: "14:30" },
        { id: "active", title: "Design Review", date: "2026-12-06", startTime: "14:00", endTime: "15:00" },
    ];
    const match = findActiveCalendarEventInList(events, now);
    assert.equal(match?.id, "active");

    // Exact start inclusive, default 60m duration when endTime omitted
    const startExact = new Date(2026, 11, 6, 23, 30, 0);
    const lateEvents: CalendarEvent[] = [
        { id: "late", title: "Night Sync", date: "2026-12-06", startTime: "23:30" },
    ];
    assert.equal(findActiveCalendarEventInList(lateEvents, startExact)?.id, "late");
});

test("isAllDayCalendarEvent and findActiveCalendarEventInList ignore synced all-day 00:00 events", () => {
    const midnight = new Date(2026, 11, 14, 0, 12, 0); // 2026-12-14 00:12
    const allDayVariants: CalendarEvent[] = [
        { id: "ical-0000", title: "Vertretung", date: "2026-12-14", startTime: "00:00", endTime: "00:00" },
        { id: "no-end-0000", title: "Feiertag", date: "2026-12-14", startTime: "00:00" },
        { id: "full-24", title: "Ganztag 24h", date: "2026-12-14", startTime: "00:00", endTime: "24:00" },
        { id: "missing-start", title: "Ohne Startzeit", date: "2026-12-14" },
    ];
    for (const ev of allDayVariants) {
        assert.equal(isAllDayCalendarEvent(ev), true, `expected ${ev.id} to be all-day`);
    }
    assert.equal(findActiveCalendarEventInList(allDayVariants, midnight), null);

    const timedMidnight: CalendarEvent = {
        id: "midnight-deploy",
        title: "Mitternachts-Wartung",
        date: "2026-12-14",
        startTime: "00:00",
        endTime: "01:30",
    };
    assert.equal(isAllDayCalendarEvent(timedMidnight), false);
    assert.equal(findActiveCalendarEventInList([...allDayVariants, timedMidnight], midnight)?.id, "midnight-deploy");
});

test("describeQuietState keeps pill and header consistent across all reasons and priorities", () => {
    const none = describeQuietState(false, false, "", false);
    assert.equal(none.active, false);
    assert.equal(none.reason, "none");
    assert.equal(none.iconName, "notifications-symbolic");
    assert.equal(none.headerTooltip, "Bitte nicht stören: Aus");
    assert.equal(none.pillTooltip, "Kalender & Übersicht öffnen");

    const muted = describeQuietState(false, false, "", true);
    assert.equal(muted.active, true);
    assert.equal(muted.reason, "muted");
    assert.equal(muted.iconName, "notifications-disabled-symbolic");
    assert.match(muted.headerTooltip, /Ton stumm/);
    assert.match(muted.pillTooltip, /Ton stumm/);

    const calNamed = describeQuietState(false, true, "Design Review", true);
    assert.equal(calNamed.active, true);
    assert.equal(calNamed.reason, "calendar");
    assert.equal(calNamed.iconName, "notifications-disabled-symbolic");
    assert.match(calNamed.headerTooltip, /Automatisch \(Termin: Design Review\)/);
    assert.match(calNamed.pillTooltip, /Termin: Design Review/);

    const calUntitled = describeQuietState(false, true, "   ", false);
    assert.equal(calUntitled.reason, "calendar");
    assert.match(calUntitled.headerTooltip, /Laufender Termin/);
    assert.match(calUntitled.pillTooltip, /Termin aktiv/);

    const manual = describeQuietState(true, true, "Design Review", true);
    assert.equal(manual.active, true);
    assert.equal(manual.reason, "manual");
    assert.equal(manual.iconName, "notifications-disabled-symbolic");
    assert.match(manual.headerTooltip, /Bitte nicht stören: An/);
    assert.match(manual.pillTooltip, /Bitte nicht stören aktiv/);
});
