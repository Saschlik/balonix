# Settings App Integration Backlog

> **Status-Hinweis (Stand 2026-11):** Quickshell wurde vollständig durch **AGS4 / Astal GTK4** (`configs/astal/`) abgelöst (`configs/quickshell/` existiert nicht mehr). Kalender-Anzeige und DND-Steuerung laufen über `ClockPill.tsx` bzw. `CalendarNotesDomain`.

This backlog documents features and integrations for Balonix Settings 2.0 (`experience/settings/`).

## 📅 Calendar & Do Not Disturb (DND) Automation (✅ Abgeschlossen)

### Feature Description
- Automatically toggle DND (Do Not Disturb) mode when custom calendar events are active.
- Revert DND back to disabled when the event ends (without overriding manual user DND).
- Provide a toggle in the Settings App to enable or disable this automation.

### Implemented Architecture
- Events & `settings.dndAutomationEnabled` live in `~/.config/balonix/calendar_events.json` (`CalendarNotesDomain` / `sync_calendar.py`).
- **Toggle Control**: Settings 2.0 (`experience/settings/pages/desktop.py` → `dnd_toggle_calendar_auto` in `actions.py`).
- **Shell Integration**: Reactive monitoring & 30 s window check in `configs/astal/widget/ClockFormatters.ts` (`findActiveCalendarEvent`, `isCalendarDndAutomationEnabled`) + `configs/astal/service/notifications.ts` (`calendarDndActive` merged into `quiet`).
