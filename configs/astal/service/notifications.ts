import AstalNotifd from "gi://AstalNotifd";
import { Variable } from "astal";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import Gdk from "gi://Gdk?version=4.0";
import GdkPixbuf from "gi://GdkPixbuf";
import { audio } from "./audio";
import { soundService } from "./sounds";
import { findActiveCalendarEvent, isCalendarDndAutomationEnabled } from "../widget/ClockFormatters";
import { describeQuietState, type QuietPresentation } from "../lib/clockLogic";

const MAX_NOTIFICATION_HISTORY = 50;
const MAX_THUMBNAIL_CACHE = 48;
const TEMP_PREVIEW_MAX_EDGE = 280;

function normalizeLocalImagePath(path: string): string {
    let local = path.startsWith("file://") ? path.replace(/^file:\/\//, "") : path;
    try {
        local = decodeURIComponent(local);
    } catch (_) {}
    return local;
}

function decodeImageDataHint(notif: any, id: number): string {
    try {
        const hint = notif.get_hint ? notif.get_hint("image-data") : null;
        if (!hint) return "";

        const width = hint.get_child_value(0).get_int32();
        const height = hint.get_child_value(1).get_int32();
        const rowstride = hint.get_child_value(2).get_int32();
        const hasAlpha = hint.get_child_value(3).get_boolean();
        const bitsPerSample = hint.get_child_value(4).get_int32();
        const bytes = hint.get_child_value(6).get_data_as_bytes();

        let pixbuf = GdkPixbuf.Pixbuf.new_from_bytes(
            bytes,
            GdkPixbuf.Colorspace.RGB,
            hasAlpha,
            bitsPerSample,
            width,
            height,
            rowstride,
        );

        // Downscale large screenshot hints immediately before saving so we never
        // retain multi-megabyte full-resolution PNGs for tiny preview thumbnails.
        if (width > TEMP_PREVIEW_MAX_EDGE || height > TEMP_PREVIEW_MAX_EDGE) {
            const scale = Math.min(TEMP_PREVIEW_MAX_EDGE / width, TEMP_PREVIEW_MAX_EDGE / height);
            const scaledW = Math.max(1, Math.round(width * scale));
            const scaledH = Math.max(1, Math.round(height * scale));
            const scaled = pixbuf.scale_simple(scaledW, scaledH, GdkPixbuf.InterpType.BILINEAR);
            if (scaled) pixbuf = scaled;
        }

        const path = `${GLib.get_tmp_dir()}/balonix-notification-${id}.png`;
        pixbuf.savev(path, "png", [], []);
        return path;
    } catch (e) {
        console.warn("NotificationService: could not decode image-data hint", e);
        return "";
    }
}

export interface ActionItem {
    id: string;
    label: string;
    invoke: () => void;
}

export interface FormattedNotification {
    id: number;
    appName: string;
    appIcon: string;
    image?: string;
    /** True only for temp preview files created by decodeImageDataHint(). */
    isTempImage?: boolean;
    summary: string;
    body: string;
    timeStr: string;
    timestamp: number;
    urgency: number;
    actions: ActionItem[];
    defaultAction?: ActionItem;
    dismiss: () => void;
    invoke: (actionId: string) => void;
    /** Optional animated dismiss handler registered by the popup widget. */
    dismissAnimated?: () => void;
}

function cleanNotificationText(text: string): string {
    if (!text) return "";
    return text
        .replace(/<br\s*\/?>/gi, "\n")
        .replace(/<[^>]+>/g, "")
        .replace(/&amp;/g, "&")
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/&quot;/g, "\"")
        .replace(/&#39;/g, "'")
        .trim();
}

class NotificationService {
    private notifd: any = null;
    readonly notifications = Variable<FormattedNotification[]>([]);
    readonly popups = Variable<FormattedNotification[]>([]);
    readonly notifCount = Variable<number>(0);
    readonly dnd = Variable<boolean>(false);
    readonly calendarDndActive = Variable<boolean>(false);
    readonly activeCalendarEventTitle = Variable<string>("");
    /** True when popups are suppressed (DND, Calendar-DND, or system audio muted). */
    readonly quiet = Variable<boolean>(false);
    readonly quietPresentation = Variable<QuietPresentation>(
        describeQuietState(false, false, "", false),
    );
    private popupTimers = new Map<number, number>();
    private thumbnailCache = new Map<string, Gdk.Texture>();
    private calendarMonitor: Gio.FileMonitor | null = null;
    private calendarTimerId = 0;

    /**
     * Loads and caches a downscaled Gdk.Texture for notification previews,
     * shared across all monitors. Avoids decoding full-resolution screenshots
     * (10-33 MB uncompressed RGBA each) into every monitor's Gtk.Picture.
     */
    getPreviewTexture(
        imagePath: string | undefined,
        targetW: number,
        targetH: number,
        cropToCover = true,
    ): Gdk.Texture | null {
        if (!imagePath) return null;
        const localPath = normalizeLocalImagePath(imagePath);
        if (!localPath || !GLib.file_test(localPath, GLib.FileTest.EXISTS)) return null;

        const w = Math.max(16, Math.round(targetW));
        const h = Math.max(16, Math.round(targetH));
        const key = `${localPath}|${w}x${h}|${cropToCover ? "cover" : "fit"}`;

        const cached = this.thumbnailCache.get(key);
        if (cached) {
            // Refresh LRU recency
            this.thumbnailCache.delete(key);
            this.thumbnailCache.set(key, cached);
            return cached;
        }

        try {
            let pixbuf: GdkPixbuf.Pixbuf | null = null;
            let origW = 0;
            let origH = 0;
            try {
                const info = GdkPixbuf.Pixbuf.get_file_info(localPath);
                if (Array.isArray(info)) {
                    origW = Number(info[1]) || 0;
                    origH = Number(info[2]) || 0;
                }
            } catch (_) {}

            if (origW > 0 && origH > 0) {
                const scale = cropToCover
                    ? Math.min(1, Math.max(w / origW, h / origH))
                    : Math.min(1, Math.min(w / origW, h / origH));
                const loadW = Math.max(1, Math.round(origW * scale));
                const loadH = Math.max(1, Math.round(origH * scale));
                pixbuf = GdkPixbuf.Pixbuf.new_from_file_at_scale(localPath, loadW, loadH, true);
            } else {
                pixbuf = GdkPixbuf.Pixbuf.new_from_file_at_scale(localPath, w, h, true);
            }

            if (!pixbuf) return null;

            let finalPixbuf = pixbuf;
            if (cropToCover) {
                const pw = pixbuf.get_width();
                const ph = pixbuf.get_height();
                if (pw > w || ph > h) {
                    const cropW = Math.min(pw, w);
                    const cropH = Math.min(ph, h);
                    const cropX = Math.max(0, Math.floor((pw - cropW) / 2));
                    const cropY = Math.max(0, Math.floor((ph - cropH) / 2));
                    finalPixbuf = pixbuf.new_subpixbuf(cropX, cropY, cropW, cropH);
                }
            }

            const texture = Gdk.Texture.new_for_pixbuf(finalPixbuf);
            if (this.thumbnailCache.size >= MAX_THUMBNAIL_CACHE) {
                const oldestKey = this.thumbnailCache.keys().next().value;
                if (oldestKey) this.thumbnailCache.delete(oldestKey);
            }
            this.thumbnailCache.set(key, texture);
            return texture;
        } catch (e) {
            console.warn("NotificationService: failed to build preview texture", e);
            return null;
        }
    }

    private invalidateThumbnailForPath(imagePath?: string) {
        if (!imagePath) return;
        const localPath = normalizeLocalImagePath(imagePath);
        if (!localPath) return;
        for (const key of [...this.thumbnailCache.keys()]) {
            if (key.startsWith(`${localPath}|`)) {
                this.thumbnailCache.delete(key);
            }
        }
    }

    private cleanupNotificationAssets(removed: FormattedNotification[], remaining: FormattedNotification[]) {
        if (removed.length === 0) return;
        const stillUsedPaths = new Set<string>();
        for (const n of remaining) {
            if (n.image) stillUsedPaths.add(normalizeLocalImagePath(n.image));
        }
        for (const n of removed) {
            if (!n.image) continue;
            const localPath = normalizeLocalImagePath(n.image);
            if (stillUsedPaths.has(localPath)) continue;

            for (const key of [...this.thumbnailCache.keys()]) {
                if (key.startsWith(`${localPath}|`)) {
                    this.thumbnailCache.delete(key);
                }
            }
            if (n.isTempImage && GLib.file_test(localPath, GLib.FileTest.EXISTS)) {
                try {
                    Gio.File.new_for_path(localPath).delete(null);
                } catch (_) {}
            }
        }
    }

    constructor() {
        try {
            this.notifd = AstalNotifd.get_default();
            if (!this.notifd) {
                console.warn("AstalNotifd: get_default() returned null");
                return;
            }

            this.syncNotifications();
            this.dnd.set(!!this.notifd.get_dont_disturb());
            this.notifd.connect("notify::dont-disturb", () => {
                this.dnd.set(!!this.notifd.get_dont_disturb());
            });

            const syncQuiet = () => {
                const presentation = describeQuietState(
                    this.dnd.get(),
                    this.calendarDndActive.get(),
                    this.activeCalendarEventTitle.get(),
                    audio.muted.get(),
                );
                if (this.quiet.get() !== presentation.active) {
                    this.quiet.set(presentation.active);
                }
                const prev = this.quietPresentation.get();
                if (
                    prev.active !== presentation.active ||
                    prev.reason !== presentation.reason ||
                    prev.iconName !== presentation.iconName ||
                    prev.headerTooltip !== presentation.headerTooltip ||
                    prev.pillTooltip !== presentation.pillTooltip
                ) {
                    this.quietPresentation.set(presentation);
                }
                if (presentation.active && this.popups.get().length > 0) {
                    this.popups.set([]);
                }
            };
            this.dnd.subscribe(syncQuiet);
            this.calendarDndActive.subscribe(syncQuiet);
            this.activeCalendarEventTitle.subscribe(syncQuiet);
            audio.muted.subscribe(syncQuiet);
            this.initCalendarDndAutomation();
            syncQuiet();

            this.notifd.connect("notified", (_: any, id: number) => {
                const notif = this.notifd.get_notification(id);
                if (!notif) return;

                const formatted = this.formatNotif(notif);

                // 1. Prepend to full notification center history (capped to bound memory)
                const current = this.notifications.get();
                const replaced = current.filter(n => n.id === id);
                const filtered = current.filter(n => n.id !== id);
                const combined = [formatted, ...filtered];
                const updatedList = combined.slice(0, MAX_NOTIFICATION_HISTORY);
                const evicted = combined.slice(MAX_NOTIFICATION_HISTORY);

                // Invalidate cached preview texture before emitting if a replaced
                // notification reused the same temp image path on disk.
                if (formatted.isTempImage && replaced.length > 0) {
                    this.invalidateThumbnailForPath(formatted.image);
                }

                this.notifications.set(updatedList);
                this.notifCount.set(updatedList.length);
                this.cleanupNotificationAssets([...replaced, ...evicted], updatedList);

                if (evicted.length > 0) {
                    GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
                        for (const old of evicted) {
                            try {
                                this.notifd?.get_notification(old.id)?.dismiss();
                            } catch (_) {}
                        }
                        return GLib.SOURCE_REMOVE;
                    });
                }

                // 2. Display as floating toast popup (unless DND, Focus-DND, or Audio Mute is active)
                if (!this.quiet.get()) {
                    const currentPopups = this.popups.get().filter(n => n.id !== id);
                    this.popups.set([formatted, ...currentPopups]);
                    this.scheduleDismiss(id, notif.get_expire_timeout ? notif.get_expire_timeout() : 8000);

                    let suppressSound = false;
                    try {
                        const hint = notif.get_hint ? notif.get_hint("suppress-sound") : null;
                        if (hint && typeof hint.get_boolean === "function") {
                            suppressSound = !!hint.get_boolean();
                        }
                    } catch (_) {}
                    if (!suppressSound) {
                        soundService.play(formatted.urgency >= 2 ? "notif_urgent" : "notif");
                    }
                }
            });

            this.notifd.connect("resolved", (_: any, id: number) => {
                this.removePopup(id);
                this.removeFromHistory(id);
            });
        } catch (e) {
            console.warn("NotificationService initialization error:", e);
        }
    }

    private syncCalendarDnd(): void {
        try {
            const ev = isCalendarDndAutomationEnabled() ? findActiveCalendarEvent() : null;
            const active = ev !== null;
            const title = ev?.title || "";
            if (this.calendarDndActive.get() !== active) {
                this.calendarDndActive.set(active);
            }
            if (this.activeCalendarEventTitle.get() !== title) {
                this.activeCalendarEventTitle.set(title);
            }
        } catch (e) {
            console.warn("NotificationService: syncCalendarDnd failed", e);
        }
    }

    private initCalendarDndAutomation(): void {
        this.syncCalendarDnd();

        try {
            const path = `${GLib.get_home_dir()}/.config/balonix/calendar_events.json`;
            const file = Gio.File.new_for_path(path);
            this.calendarMonitor = file.monitor_file(Gio.FileMonitorFlags.NONE, null);
            this.calendarMonitor.connect("changed", () => this.syncCalendarDnd());
        } catch (e) {
            console.warn("NotificationService: could not monitor calendar_events.json", e);
        }

        if (this.calendarTimerId) {
            GLib.source_remove(this.calendarTimerId);
        }
        this.calendarTimerId = GLib.timeout_add_seconds(GLib.PRIORITY_LOW, 30, () => {
            this.syncCalendarDnd();
            return GLib.SOURCE_CONTINUE;
        });
    }

    private formatNotif(notif: any): FormattedNotification {
        const id = notif.get_id();
        const d = new Date();
        const hh = String(d.getHours()).padStart(2, "0");
        const mm = String(d.getMinutes()).padStart(2, "0");
        const timeStr = `${hh}:${mm}`;

        const rawActions = notif.get_actions ? notif.get_actions() : [];
        const actions: ActionItem[] = [];
        let defaultAction: ActionItem | undefined = undefined;

        if (Array.isArray(rawActions)) {
            for (const a of rawActions) {
                const rawId = a.get_id ? a.get_id() : (a.id || "");
                let rawLabel = a.get_label ? a.get_label() : (a.label || "");
                rawLabel = (rawLabel || "").trim();

                const invokeAction = () => {
                    try {
                        if (typeof a.invoke === "function") a.invoke();
                    } catch (_) {}
                    try {
                        if (typeof notif.invoke === "function") notif.invoke(rawId);
                    } catch (_) {}
                };

                const lowerId = rawId.toLowerCase();
                const lowerLabel = rawLabel.toLowerCase();

                // 'default'-Aktion ist die primäre Klick-Aktion der gesamten Benachrichtigungskarte
                if (lowerId === "default") {
                    defaultAction = {
                        id: rawId,
                        label: rawLabel || "Öffnen",
                        invoke: invokeAction,
                    };
                    // Nur als sichtbaren Button anzeigen, wenn ein echter, sprechender Text vorhanden ist
                    if (rawLabel && lowerLabel !== "default" && lowerLabel !== "aktion") {
                        actions.push({ id: rawId, label: rawLabel, invoke: invokeAction });
                    }
                    continue;
                }

                // Filterung sinnbefreiter oder leerer Buttons
                if (!rawLabel || lowerLabel === "default" || lowerLabel === "aktion") {
                    continue;
                }

                // Redundante Schließen/Abbrechen-Aktionen filtern (da jede Karte bereits ein '✕' hat)
                if (
                    lowerLabel === "schließen" || lowerLabel === "abbrechen" ||
                    lowerLabel === "close" || lowerLabel === "dismiss" || lowerLabel === "cancel" ||
                    lowerId === "close" || lowerId === "dismiss" || lowerId === "cancel"
                ) {
                    continue;
                }

                actions.push({
                    id: rawId,
                    label: rawLabel,
                    invoke: invokeAction,
                });
            }
        }

        const icon = notif.get_app_icon ? notif.get_app_icon() : "";
        let image = notif.get_image ? notif.get_image() : "";
        let isTempImage = false;

        // Some senders put the screenshot path into app_icon instead of image.
        if (!image && icon && (icon.startsWith("/") || icon.startsWith("file://"))) {
            image = icon;
        }
        // Fall back to the raw image-data hint used by many screenshot tools.
        if (!image) {
            image = decodeImageDataHint(notif, id);
            if (image) isTempImage = true;
        }

        return {
            id,
            appName: (notif.get_app_name ? notif.get_app_name() : "") || "System",
            appIcon: icon,
            image,
            isTempImage,
            summary: cleanNotificationText(notif.get_summary ? notif.get_summary() : ""),
            body: cleanNotificationText(notif.get_body ? notif.get_body() : ""),
            timeStr,
            timestamp: Date.now(),
            urgency: notif.get_urgency ? notif.get_urgency() : 1,
            actions,
            defaultAction,
            dismiss: () => {
                try {
                    notif.dismiss();
                } catch (_) {}
                this.removePopup(id);
                this.removeFromHistory(id);
            },
            invoke: (actionId: string) => {
                try {
                    notif.invoke(actionId);
                } catch (_) {}
                this.removePopup(id);
            }
        };
    }

    private scheduleDismiss(id: number, timeoutMs = 8000) {
        if (this.popupTimers.has(id)) {
            GLib.source_remove(this.popupTimers.get(id)!);
            this.popupTimers.delete(id);
        }

        const effectiveTimeout = timeoutMs > 0 ? timeoutMs : 8000;
        const timerId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, effectiveTimeout, () => {
            this.popupTimers.delete(id);
            this.removePopup(id);
            return GLib.SOURCE_REMOVE;
        });
        this.popupTimers.set(id, timerId);
    }

    pauseDismiss(id: number) {
        if (this.popupTimers.has(id)) {
            GLib.source_remove(this.popupTimers.get(id)!);
            this.popupTimers.delete(id);
        }
    }

    resumeDismiss(id: number) {
        this.scheduleDismiss(id, 4000);
    }

    /**
     * Removes a notification from the history list, but only when it is still
     * present. `Variable.set()` always notifies its subscribers, so an
     * unconditional set would rebuild the whole notification widget tree on
     * every redundant call (e.g. the burst of `resolved` signals after a
     * bulk dismiss).
     */
    private removeFromHistory(id: number) {
        const current = this.notifications.get();
        const removed = current.filter(n => n.id === id);
        if (removed.length === 0) return;
        const updatedList = current.filter(n => n.id !== id);
        this.notifications.set(updatedList);
        this.notifCount.set(updatedList.length);
        this.cleanupNotificationAssets(removed, updatedList);
    }

    removePopup(id: number) {
        // Let the visible popup animate out before the widget is destroyed.
        const notif = this.notifications.get().find(n => n.id === id);
        const animated = notif?.dismissAnimated;
        if (typeof animated === "function" && notif) {
            notif.dismissAnimated = undefined;
            try {
                animated();
            } catch (e) {
                console.warn("NotificationService: animated dismiss failed", e);
            }
            return;
        }

        if (this.popupTimers.has(id)) {
            GLib.source_remove(this.popupTimers.get(id)!);
            this.popupTimers.delete(id);
        }
        const current = this.popups.get();
        if (current.some(n => n.id === id)) {
            this.popups.set(current.filter(n => n.id !== id));
        }
    }

    setDnd(enabled: boolean) {
        if (!this.notifd) return;
        try {
            const changed = this.dnd.get() !== enabled;
            this.notifd.set_dont_disturb(enabled);
            this.dnd.set(enabled);
            // DND suppresses live popups; the notification history stays intact.
            if (enabled) this.popups.set([]);
            if (changed) {
                soundService.play(enabled ? "dnd_on" : "dnd_off");
            }
        } catch (e) {
            console.warn("NotificationService: failed to set DND", e);
        }
    }

    toggleDnd() {
        this.setDnd(!this.dnd.get());
    }

    clearAll() {
        const list = this.notifications.get();
        if (list.length === 0) return;

        // 1. Clear the UI state in a single update. Dismissing one by one would
        //    rebuild the entire notification list widget tree once per item
        //    (O(n²)) and freeze the shell for large histories.
        this.notifications.set([]);
        this.notifCount.set(0);
        this.popups.set([]);

        // 2. Cancel all pending popup timers.
        for (const timerId of this.popupTimers.values()) {
            GLib.source_remove(timerId);
        }
        this.popupTimers.clear();

        // 3. Drop the animated-dismiss handlers and free cached preview textures
        //    + temp files immediately so RAM drops back to baseline right away.
        for (const n of list) {
            n.dismissAnimated = undefined;
        }
        this.cleanupNotificationAssets(list, []);
        this.thumbnailCache.clear();

        // 4. Close the raw notifications on the daemon one per idle iteration.
        //    `dismiss()` is a synchronous D-Bus round-trip; firing all of them
        //    back-to-back blocks the GTK main loop.
        const queue = list.slice();
        GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            const next = queue.shift();
            if (!next) return GLib.SOURCE_REMOVE;
            try {
                next.dismiss();
            } catch (_) {}
            return queue.length > 0 ? GLib.SOURCE_CONTINUE : GLib.SOURCE_REMOVE;
        });
    }

    private syncNotifications() {
        if (!this.notifd) return;
        try {
            const raw = this.notifd.get_notifications ? this.notifd.get_notifications() : [];
            if (Array.isArray(raw)) {
                const list = raw.slice(0, MAX_NOTIFICATION_HISTORY).map(n => this.formatNotif(n));
                this.notifications.set(list);
                this.notifCount.set(list.length);
            }
        } catch (_) {}
    }
}

export const notificationService = new NotificationService();
