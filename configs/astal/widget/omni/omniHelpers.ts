import { Variable } from "astal";
import { Gdk, Gtk } from "astal/gtk4";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import Pango from "gi://Pango";
import { markdownToPango } from "../OmniFormatters";

export const OMNI_IDLE_HEIGHT = 36;
export const OMNI_HOVER_HEIGHT = 72;
export const OMNI_HOVER_MIN_WIDTH = 204;

export function computeOmniIdleWidth(ws: any, titleLabel: Gtk.Label | null): number {
    const hasWin = Boolean(ws?.hasWindow);
    const raw = ws?.title;
    const t = (!hasWin || !raw || raw.trim() === "") ? "Balonix" : raw;
    let textW = 60;
    if (titleLabel) {
        try {
            const layout = titleLabel.create_pango_layout(t);
            const [w] = layout.get_pixel_size();
            textW = w;
        } catch (_) {}
    } else {
        textW = Math.round(t.length * 6.5);
    }
    const cappedTextW = Math.min(260, textW);
    const baseWidth = 52;
    const minW = 84;
    return Math.floor(Math.min(320, Math.max(minW, baseWidth + cappedTextW)));
}

export function computeOmniHoverWidth(idleWidth: number, hasWindow: boolean): number {
    return hasWindow ? Math.max(idleWidth, OMNI_HOVER_MIN_WIDTH) : idleWidth;
}

export interface OutputHeightParams {
    responseText: string;
    artifactList: any[];
    usableWidthOverride?: number;
    targetExpandedHeight: number;
    targetExpandedWidth: number;
    isLiveSearch: boolean;
    promptText: string;
    responseLabel: Gtk.Label | null;
    isLoading: boolean;
    abCount: number;
    sourcesCount: number;
    hasPendingIntent: boolean;
    diffExpanded: boolean;
    hasTransactionCard: boolean;
}

export function computeNeededOmniHeight(p: OutputHeightParams): number {
    const maxH = p.targetExpandedHeight;
    const minH = p.isLiveSearch ? 156 : 230;
    const SOURCE_BAR_HEIGHT = 34;
    let totalH = 143;

    const usableW = Math.max(300, p.usableWidthOverride ?? p.targetExpandedWidth - 68);
    if (p.promptText && !p.isLiveSearch) {
        if (p.responseLabel) {
            try {
                const promptLayout = p.responseLabel.create_pango_layout(p.promptText);
                promptLayout.set_width(usableW * Pango.SCALE);
                promptLayout.set_wrap(Pango.WrapMode.WORD_CHAR);
                const [, pH] = promptLayout.get_pixel_size();
                totalH += Math.max(36, pH + 18) + 12;
            } catch {
                totalH += 48;
            }
        } else {
            totalH += 48;
        }
    }

    if (p.responseText && p.responseText.trim().length > 0) {
        let textH = 0;
        if (p.responseLabel && typeof p.usableWidthOverride === "number") {
            try {
                const [, natH] = p.responseLabel.measure(Gtk.Orientation.VERTICAL, usableW);
                if (typeof natH === "number" && natH > 18) textH = natH;
            } catch {
                textH = 0;
            }
        }
        if (textH <= 0 && p.responseLabel) {
            try {
                const markup = markdownToPango(p.responseText.trim());
                const textLayout = p.responseLabel.create_pango_layout("");
                textLayout.set_markup(markup, -1);
                textLayout.set_width(usableW * Pango.SCALE);
                textLayout.set_wrap(Pango.WrapMode.WORD_CHAR);
                const [, tH] = textLayout.get_pixel_size();
                textH = tH;
            } catch {
                textH = Math.max(30, p.responseText.split("\n").length * 22);
            }
        }
        if (textH <= 0) {
            textH = Math.max(30, p.responseText.split("\n").length * 22);
        }
        totalH += Math.max(30, textH + 18);
    } else if (p.isLoading) {
        totalH += 56;
    }

    if (p.abCount > 0) {
        totalH += 8 + (Math.min(p.abCount, 4) * 38);
    }
    if (p.sourcesCount > 0) {
        totalH += SOURCE_BAR_HEIGHT;
    }
    if (p.hasPendingIntent) {
        totalH += p.diffExpanded ? 275 : 140;
    } else if (p.hasTransactionCard) {
        totalH += 96;
    }
    if (p.artifactList && p.artifactList.length > 0) {
        const count = Math.min(p.artifactList.length, 15);
        totalH += 34 + (count * 58);
    }

    return Math.min(maxH, Math.max(minH, totalH));
}

export function openArtifactItem(art: any, onAfterOpen: () => void) {
    let cmd = art.open_cmd;
    if (!cmd || !Array.isArray(cmd) || cmd.length === 0) {
        if (art.path) {
            cmd = ["xdg-open", art.path];
        } else {
            return;
        }
    }
    try {
        Gio.Subprocess.new(["niri", "msg", "action", "spawn", "--", ...cmd.map(String)], Gio.SubprocessFlags.NONE);
    } catch {
        Gio.Subprocess.new(cmd.map(String), Gio.SubprocessFlags.NONE);
    }
    onAfterOpen();
}

export function openArtifactFolderItem(art: any, onAfterOpen: () => void) {
    if (!art) return;
    let target = "";
    if (art.folder_path) {
        target = String(art.folder_path);
    } else if (art.path) {
        target = String(art.path);
    }
    if (!target) return;

    const home = GLib.get_home_dir();
    if (target.startsWith("~")) {
        target = home + target.slice(1);
    }

    let folder = target;
    try {
        if (!GLib.file_test(folder, GLib.FileTest.IS_DIR)) {
            folder = GLib.path_get_dirname(folder);
        }
    } catch {
        folder = GLib.path_get_dirname(folder);
    }
    if (!folder) return;

    try {
        Gio.Subprocess.new(["niri", "msg", "action", "spawn", "--", "xdg-open", folder], Gio.SubprocessFlags.NONE);
    } catch {
        try {
            Gio.Subprocess.new(["xdg-open", folder], Gio.SubprocessFlags.NONE);
        } catch (e) {
            console.error("Failed to spawn file manager:", e);
        }
    }
    onAfterOpen();
}

export function scrollOutputWindow(scrolledWindow: Gtk.ScrolledWindow | null, down: boolean, page: boolean) {
    if (!scrolledWindow) return;
    const vadj = scrolledWindow.get_vadjustment();
    if (!vadj) return;
    const delta = page ? (vadj.get_page_size() || 140) : 45;
    const step = down ? delta : -delta;
    const maxScroll = Math.max(vadj.get_lower(), vadj.get_upper() - vadj.get_page_size());
    vadj.set_value(Math.max(vadj.get_lower(), Math.min(maxScroll, vadj.get_value() + step)));
}

export function copyResponseWithAttribution(body: string, srcList: any[], copyFeedback: Variable<boolean>) {
    if (!body) return;
    const attribution = (srcList || [])
        .filter((s: any) => s && s.url)
        .map((s: any) => `Quelle: ${s.label} — ${s.title} (${s.url})${s.license ? ` · ${s.license}` : ""}`)
        .join("\n");
    const text = attribution ? `${body}\n\n${attribution}` : body;

    try {
        const display = Gdk.Display.get_default();
        if (display) {
            const clipboard = display.get_clipboard();
            // @ts-ignore
            if (typeof clipboard.set_text === "function") {
                clipboard.set_text(text);
            } else if (typeof clipboard.set === "function") {
                clipboard.set(text);
            }
        }
    } catch (_) {}

    try {
        Gio.Subprocess.new(["wl-copy", text], Gio.SubprocessFlags.NONE);
    } catch (_) {}

    copyFeedback.set(true);
    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1800, () => {
        copyFeedback.set(false);
        return GLib.SOURCE_REMOVE;
    });
}

export function openExternalUrl(url: string) {
    if (!url || typeof url !== "string") return;
    try {
        Gio.AppInfo.launch_default_for_uri(url, null);
    } catch (_) {}
}
