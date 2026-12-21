import { Variable } from "astal";
import GLib from "gi://GLib";

export interface OsdEvent {
    type: "volume" | "brightness" | "mic";
    value: number; // 0.0 to 1.0
    label: string; // e.g. "35%"
    icon: string;
    muted?: boolean;
}

class OsdService {
    readonly active = Variable<boolean>(false);
    readonly type = Variable<"volume" | "brightness" | "mic">("volume");
    readonly value = Variable<number>(0.5);
    readonly label = Variable<string>("50%");
    readonly icon = Variable<string>("󰕾");
    readonly muted = Variable<boolean>(false);

    private hideTimer: number | null = null;
    private isReady = false;

    constructor() {
        // Grace period on startup so initial state sync doesn't trigger OSD popup
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1200, () => {
            this.isReady = true;
            return GLib.SOURCE_REMOVE;
        });
    }

    public show(event: OsdEvent) {
        if (!this.isReady) return;

        this.type.set(event.type);
        this.value.set(Math.max(0, Math.min(1, event.value)));
        this.label.set(event.label);
        this.icon.set(event.icon);
        this.muted.set(event.muted ?? false);

        this.active.set(true);

        if (this.hideTimer) {
            GLib.source_remove(this.hideTimer);
            this.hideTimer = null;
        }

        this.hideTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 2000, () => {
            this.active.set(false);
            this.hideTimer = null;
            return GLib.SOURCE_REMOVE;
        });
    }
}

export const osd = new OsdService();
