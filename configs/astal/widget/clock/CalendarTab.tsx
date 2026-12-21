import { Gtk } from "astal/gtk4";
import { Variable, bind } from "astal";
import GLib from "gi://GLib";
import Pango from "gi://Pango";
import {
    CalendarEvent,
    GERMAN_DAYS,
    GERMAN_MONTHS,
    loadCalendarEvents,
} from "../ClockFormatters";

export interface CalendarController {
    view: Gtk.Widget;
    isEventsLoaded: () => boolean;
    isDateSelected: () => boolean;
    syncFromDiskIfChanged: () => void;
    resetToToday: () => void;
}

export function createCalendarTab(fullDate: Variable<string>): CalendarController {
    const rawEvents = Variable<CalendarEvent[]>([]);
    let eventsLoaded = false;
    const isDateSelected = Variable(false);
    const selectedDateTitle = Variable<string>("Anstehende Termine");
    const dayEvents = Variable<CalendarEvent[]>([]);
    const upcomingEvents = Variable<CalendarEvent[]>([]);

    function updateCalendarView(selKey: string | null) {
        const all = rawEvents.get();
        const today = new Date();
        const todayStr = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;

        if (!selKey || selKey === todayStr) {
            isDateSelected.set(false);
            selectedDateTitle.set("Anstehende Termine");
            dayEvents.set([]);

            const future = all
                .filter(e => e.date >= todayStr)
                .sort((a, b) => a.date.localeCompare(b.date) || (a.startTime || "").localeCompare(b.startTime || ""));
            upcomingEvents.set(future.length > 0 ? future.slice(0, 8) : all.slice(0, 8));
        } else {
            isDateSelected.set(true);
            const [y, m, d] = selKey.split("-").map(Number);
            const dObj = new Date(y, m - 1, d);
            const dayName = GERMAN_DAYS[dObj.getDay()];
            const monthName = GERMAN_MONTHS[m - 1];
            selectedDateTitle.set(`${dayName}, ${d}. ${monthName}`);

            const onThisDay = all
                .filter(e => e.date === selKey)
                .sort((a, b) => (a.startTime || "").localeCompare(b.startTime || ""));
            dayEvents.set(onThisDay);

            const nextUpcoming = all
                .filter(e => e.date > selKey)
                .sort((a, b) => a.date.localeCompare(b.date) || (a.startTime || "").localeCompare(b.startTime || ""))
                .slice(0, 5);
            upcomingEvents.set(nextUpcoming);
        }
    }

    updateCalendarView(null);

    const calendarWidget = new Gtk.Calendar({
        css_classes: ["astal-calendar"],
        show_week_numbers: true,
    });

    function refreshCalendarMarks() {
        try {
            const y = calendarWidget.get_property("year");
            const m = calendarWidget.get_property("month") + 1;
            const prefix = `${y}-${String(m).padStart(2, "0")}-`;
            for (let d = 1; d <= 31; d++) {
                calendarWidget.unmark_day(d);
            }
            const all = rawEvents.get();
            for (const ev of all) {
                if (ev.date && ev.date.startsWith(prefix)) {
                    const dayNum = parseInt(ev.date.slice(8, 10), 10);
                    if (dayNum >= 1 && dayNum <= 31) {
                        calendarWidget.mark_day(dayNum);
                    }
                }
            }
        } catch (_) {}
    }

    calendarWidget.connect("notify::month", refreshCalendarMarks);
    calendarWidget.connect("notify::year", refreshCalendarMarks);
    calendarWidget.connect("day-selected", () => {
        const dt = calendarWidget.get_date();
        if (dt) {
            const y = dt.get_year();
            const m = String(dt.get_month()).padStart(2, "0");
            const d = String(dt.get_day_of_month()).padStart(2, "0");
            updateCalendarView(`${y}-${m}-${d}`);
        }
    });

    function resetToToday() {
        calendarWidget.set_date(GLib.DateTime.new_now_local());
        updateCalendarView(null);
        refreshCalendarMarks();
    }

    function syncFromDiskIfChanged() {
        const nextEvents = loadCalendarEvents();
        if (!eventsLoaded || nextEvents !== rawEvents.get()) {
            eventsLoaded = true;
            rawEvents.set(nextEvents);
            updateCalendarView(null);
            refreshCalendarMarks();
        }
    }

    fullDate.subscribe(() => {
        if (eventsLoaded && !isDateSelected.get()) {
            resetToToday();
        }
    });

    const view = (
        <box name="calendar" orientation={Gtk.Orientation.VERTICAL} spacing={8}>
            {calendarWidget}

            <box cssClasses={["calendar-events-section"]} orientation={Gtk.Orientation.VERTICAL} spacing={6}>
                <centerbox>
                    <label
                        label={bind(selectedDateTitle)}
                        cssClasses={["calendar-section-title"]}
                        halign={Gtk.Align.START}
                        hexpand={true}
                        xalign={0}
                        ellipsize={Pango.EllipsizeMode.END}
                    />
                    <box />
                    <button
                        visible={bind(isDateSelected)}
                        cssClasses={["calendar-today-btn"]}
                        onClicked={resetToToday}
                        tooltipText="Zurück zu Heute (Auswahl aufheben)"
                    >
                        <label label="󰃭 Heute" />
                    </button>
                </centerbox>

                <Gtk.ScrolledWindow vexpand={true} minContentHeight={130} overflow={Gtk.Overflow.HIDDEN} hscrollbarPolicy={Gtk.PolicyType.NEVER}>
                    <box orientation={Gtk.Orientation.VERTICAL} spacing={4}>
                        {bind(dayEvents).as((evList) => {
                            if (!isDateSelected.get()) return [];
                            if (evList.length === 0) {
                                return [
                                    <box cssClasses={["calendar-free-day-card"]} spacing={12} valign={Gtk.Align.CENTER}>
                                        <label label="󰃭" cssClasses={["calendar-free-day-icon"]} />
                                        <box orientation={Gtk.Orientation.VERTICAL} spacing={2} hexpand={true}>
                                            <label label="Keine Termine an diesem Tag" cssClasses={["calendar-free-day-title"]} halign={Gtk.Align.START} />
                                            <label label="Freier Tag — Zeit zum Entspannen" cssClasses={["calendar-free-day-sub"]} halign={Gtk.Align.START} />
                                        </box>
                                    </box>
                                ];
                            }
                            return [
                                <box orientation={Gtk.Orientation.VERTICAL} spacing={4}>
                                    {evList.map((ev) => (
                                        <box cssClasses={["event-card", "event-card-highlight"]} spacing={8} valign={Gtk.Align.CENTER}>
                                            <box cssClasses={["event-pill-time"]} valign={Gtk.Align.CENTER}>
                                                <label label={ev.date ? `${ev.date.slice(8, 10)}.${ev.date.slice(5, 7)}.` : ""} />
                                            </box>
                                            <box cssClasses={["event-pill-time"]} valign={Gtk.Align.CENTER}>
                                                <label label={ev.startTime && ev.startTime !== "00:00" ? `${ev.startTime}` : "Ganztägig"} />
                                            </box>
                                            <label
                                                label={ev.title}
                                                cssClasses={["event-title"]}
                                                hexpand={true}
                                                halign={Gtk.Align.START}
                                                xalign={0}
                                                ellipsize={Pango.EllipsizeMode.END}
                                            />
                                            <label
                                                label={ev.source || "Google"}
                                                cssClasses={["event-source-badge"]}
                                                ellipsize={Pango.EllipsizeMode.END}
                                                maxWidthChars={12}
                                            />
                                        </box>
                                    ))}
                                </box>
                            ];
                        })}

                        <label
                            visible={bind(isDateSelected)}
                            label={bind(dayEvents).as((dList) => dList.length > 0 ? "Weitere anstehende Termine:" : "Nächste anstehende Termine:")}
                            cssClasses={["calendar-sub-title"]}
                            halign={Gtk.Align.START}
                        />

                        {bind(upcomingEvents).as((evList) => {
                            if (evList.length === 0 && dayEvents.get().length === 0) {
                                return [
                                    <label label="Keine weiteren anstehenden Termine." cssClasses={["event-empty"]} halign={Gtk.Align.START} />
                                ];
                            }
                            return evList.map((ev) => (
                                <box cssClasses={["event-card"]} spacing={8} valign={Gtk.Align.CENTER}>
                                    <box cssClasses={["event-pill-time"]} valign={Gtk.Align.CENTER}>
                                        <label label={ev.date ? `${ev.date.slice(8, 10)}.${ev.date.slice(5, 7)}.` : ""} />
                                    </box>
                                    <box cssClasses={["event-pill-time"]} valign={Gtk.Align.CENTER}>
                                        <label label={ev.startTime && ev.startTime !== "00:00" ? `${ev.startTime}` : "Ganztägig"} />
                                    </box>
                                    <label label={ev.title} cssClasses={["event-title"]} hexpand={true} halign={Gtk.Align.START} />
                                    <label label={ev.source || "Google"} cssClasses={["event-source-badge"]} />
                                </box>
                            ));
                        })}
                    </box>
                </Gtk.ScrolledWindow>
            </box>
        </box>
    ) as unknown as Gtk.Widget;

    return {
        view,
        isEventsLoaded: () => eventsLoaded,
        isDateSelected: () => isDateSelected.get(),
        syncFromDiskIfChanged,
        resetToToday,
    };
}
