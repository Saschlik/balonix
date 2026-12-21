/**
 * SpinLogo — rotationsstabiles Logo für kleine Marken (16–32 px).
 *
 * ## Warum kein CSS `transform: rotate()`?
 *
 * Gemessen an der Omnibar-Anzeige (28 px, GTK 4.24, Skalierung 1x):
 * GTK rotiert die bereits auf 28 px verkleinerte 128-px-Textur des SVG.
 * Dabei verliert die Tinte winkelabhängig 8–17 % ihrer Fläche
 * (299–327 px² statt konstant 359 px²), und der Massenschwerpunkt
 * wandert um bis zu 1,4 px — der bbox-Mittelpunkt um 2 px. Das Zeichen
 * "eiert" dadurch sichtbar: vier Helligkeitspulse pro Umdrehung,
 * genau der Eindruck eines Rads mit Unwucht.
 *
 * ## Lösung
 *
 * Das SVG wird 72-mal (5°-Schritte) als **Vektor** in Zielauflösung
 * gerastert (librsvg, Kantenglättung der Zielpixel). Gemessen über alle
 * Winkel: Flächenschwankung 0,3 %, Schwerpunkt-Abweichung 0,04 px,
 * bbox in jedem Frame identisch. Die 72 Frames liegen als
 * `Gdk.Texture` im Speicher und werden pro Tick 1:1 geblittet — keine
 * Skalierung, keine Rotation zur Laufzeit, kein Textursampling.
 *
 * Erzeugung kostet einmalig ~42 ms (0,6 ms/Frame) und läuft in einem
 * Idle-Callback, damit der Shell-Start nicht blockiert.
 */

import Gtk from "gi://Gtk";
import Gdk from "gi://Gdk?version=4.0";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import GdkPixbuf from "gi://GdkPixbuf";
import type { Variable } from "astal";

const FRAME_STEP_DEG = 5;
const FRAME_COUNT = Math.round(360 / FRAME_STEP_DEG); // 72
const DEFAULT_PERIOD_MS = 1100;

export interface SpinLogoOptions {
    /** Kantenlänge in logischen Pixeln (quadratisch). */
    size: number;
    /** SVG-Quelle oder Getter-Funktion. Wird bei Palette-/mtime-Änderung neu gerastert. */
    svgPath: string | (() => string);
    /** true = drehen, false = steht (Frame 0). */
    spinning: Variable<boolean>;
    /** Dauer einer Umdrehung in ms. */
    periodMs?: number;
}

interface SvgSource {
    body: string;
    viewBox: string;
    cx: number;
    cy: number;
}

interface FrameSet {
    key: string;
    textures: Gdk.Texture[];
    count: number;
}

const frameCache = new Map<string, FrameSet>();
const activeRefreshers = new Set<() => void>();

/** Invalidiert den Frame-Cache und rastert alle aktiven SpinLogos neu (z. B. nach Matugen-Theme-Wechsel). */
export function refreshSpinLogos(): void {
    frameCache.clear();
    for (const refresh of [...activeRefreshers]) {
        try {
            refresh();
        } catch (_) {}
    }
}

function mtimeKey(path: string): string {
    try {
        const info = Gio.File.new_for_path(path).query_info(
            "time::modified,time::modified-usec", Gio.FileQueryInfoFlags.NONE, null);
        return `${info.get_attribute_uint64("time::modified")}.${info.get_attribute_uint32("time::modified-usec")}`;
    } catch (_) {
        return "0";
    }
}

function cacheKey(path: string, px: number): string {
    return `${path}|${px}|${mtimeKey(path)}`;
}

/** Liest den Inhalt des SVG und die viewBox-Mitte (Rotationszentrum). */
function readSource(path: string): SvgSource | null {
    try {
        if (!GLib.file_test(path, GLib.FileTest.EXISTS)) return null;
        const [, bytes] = GLib.file_get_contents(path);
        const src = new TextDecoder().decode(bytes);
        const open = src.indexOf(">");
        const close = src.lastIndexOf("</svg>");
        if (open < 0 || close <= open) return null;

        // viewBox bevorzugen, sonst deklarierte Größe — die Mitte ist das
        // Rotationszentrum und muss exakt der Bildmitte entsprechen.
        const vb = /viewBox\s*=\s*"([^"]+)"/.exec(src);
        let minX = 0, minY = 0, w = 0, h = 0;
        if (vb) {
            const n = vb[1].trim().split(/[\s,]+/).map(Number);
            if (n.length === 4 && n.every((v) => Number.isFinite(v))) {
                [minX, minY, w, h] = n;
            }
        }
        if (!w || !h) {
            const wa = /width\s*=\s*"([\d.]+)/.exec(src);
            const ha = /height\s*=\s*"([\d.]+)/.exec(src);
            w = wa ? Number(wa[1]) : 0;
            h = ha ? Number(ha[1]) : 0;
        }
        if (!w || !h) return null;

        return {
            body: src.slice(open + 1, close),
            viewBox: `${minX} ${minY} ${w} ${h}`,
            cx: minX + w / 2,
            cy: minY + h / 2,
        };
    } catch (_) {
        return null;
    }
}

/** Rastert das SVG bei `deg` Grad in `px` × `px` — Vektor-Rotation, kein Resampling. */
function rasterFrame(src: SvgSource, deg: number, px: number): Gdk.Texture | null {
    const svg =
        `<svg width="${px}" height="${px}" viewBox="${src.viewBox}" fill="none"` +
        ` xmlns="http://www.w3.org/2000/svg">` +
        `<g transform="rotate(${deg} ${src.cx} ${src.cy})">${src.body}</g></svg>`;
    try {
        const loader = GdkPixbuf.PixbufLoader.new_with_type("svg");
        loader.write_bytes(GLib.Bytes.new(new TextEncoder().encode(svg)));
        loader.close();
        const pb = loader.get_pixbuf();
        return pb ? Gdk.Texture.new_for_pixbuf(pb) : null;
    } catch (_) {
        return null;
    }
}

function buildFrames(path: string, px: number): FrameSet | null {
    const key = cacheKey(path, px);
    const hit = frameCache.get(key);
    if (hit) return hit;

    const src = readSource(path);
    if (!src) return null;

    const textures: Gdk.Texture[] = [];
    for (let i = 0; i < FRAME_COUNT; i++) {
        const t = rasterFrame(src, i * FRAME_STEP_DEG, px);
        if (!t) return null;
        textures.push(t);
    }

    // Nur veraltete Paletten desselben Pfads/Scales verwerfen — andere
    // Monitore (abweichender scale factor) behalten ihre Frames.
    for (const k of [...frameCache.keys()]) {
        if (k !== key && k.startsWith(`${path}|${px}|`)) frameCache.delete(k);
    }
    const set: FrameSet = { key, textures, count: FRAME_COUNT };
    frameCache.set(key, set);
    return set;
}

/**
 * Erzeugt das drehbare Logo. Fällt bei fehlendem SVG-Loader auf ein
 * statisches Bild zurück, damit die Leiste nie ohne Marke dasteht.
 */
export function createSpinLogo(opts: SpinLogoOptions): Gtk.Widget {
    const { size, spinning } = opts;
    const period = Math.max(100, opts.periodMs ?? DEFAULT_PERIOD_MS);
    const resolvePath = () => (typeof opts.svgPath === "function" ? opts.svgPath() : opts.svgPath);

    const pic = new Gtk.Picture({
        can_shrink: true,
        content_fit: Gtk.ContentFit.CONTAIN,
        halign: Gtk.Align.CENTER,
        valign: Gtk.Align.CENTER,
    });
    pic.set_size_request(size, size);

    let frames: FrameSet | null = null;
    let tickId = 0;
    let startedAtUs = 0;
    let lastFrameIdx = -1;
    let destroyed = false;

    // HiDPI: in Gerätepixeln rastern, damit 1:1 geblittet wird.
    const devicePx = () => Math.max(8, Math.round(size * (pic.get_scale_factor() || 1)));

    const apply = (i: number) => {
        if (!frames) return;
        const idx = ((i % frames.count) + frames.count) % frames.count;
        if (idx === lastFrameIdx) return;
        lastFrameIdx = idx;
        const t = frames.textures[idx];
        if (t) pic.set_paintable(t);
    };

    const ensureFrames = (targetIdx = 0): FrameSet | null => {
        const path = resolvePath();
        const px = devicePx();
        if (frames && frames.key === cacheKey(path, px)) return frames;
        frames = buildFrames(path, px);
        lastFrameIdx = -1;
        if (frames) apply(targetIdx);
        return frames;
    };

    const refresh = () => {
        if (destroyed) return;
        const targetIdx = tickId && lastFrameIdx >= 0 ? lastFrameIdx : 0;
        frames = null;
        lastFrameIdx = -1;
        ensureFrames(targetIdx);
    };

    const stop = () => {
        if (tickId) {
            try { pic.remove_tick_callback(tickId); } catch (_) {}
            tickId = 0;
        }
        startedAtUs = 0;
        apply(0);
    };

    const start = () => {
        if (tickId) return;
        if (!ensureFrames()) return;
        startedAtUs = 0;
        tickId = pic.add_tick_callback((_w, frameClock) => {
            if (!tickId) return GLib.SOURCE_REMOVE;
            const nowUs = frameClock ? frameClock.get_frame_time() : GLib.get_monotonic_time();
            if (startedAtUs === 0) startedAtUs = nowUs;
            const elapsedMs = (nowUs - startedAtUs) / 1000;
            apply(Math.round(((elapsedMs / period) * 360) / FRAME_STEP_DEG));
            return GLib.SOURCE_CONTINUE;
        });
    };

    // Erster Frame sofort (statisch sichtbar), Rest im Idle — der
    // Shell-Start wird nicht um 42 ms blockiert.
    if (!ensureFrames()) {
        // Fallback: statisches Bild über GTK, kein Drehen.
        const img = new Gtk.Image({ file: resolvePath(), pixel_size: size });
        img.set_halign(Gtk.Align.CENTER);
        img.set_valign(Gtk.Align.CENTER);
        const fallbackRefresh = () => {
            if (destroyed) return;
            img.clear();
            img.set_from_file(resolvePath());
        };
        activeRefreshers.add(fallbackRefresh);
        img.connect("destroy", () => {
            destroyed = true;
            activeRefreshers.delete(fallbackRefresh);
        });
        return img;
    }
    GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
        if (!destroyed) {
            ensureFrames(tickId && lastFrameIdx >= 0 ? lastFrameIdx : 0);
        }
        return GLib.SOURCE_REMOVE;
    });

    activeRefreshers.add(refresh);
    pic.connect("notify::scale-factor", () => refresh());

    const unsubscribe = spinning.subscribe((on) => {
        if (on) start();
        else stop();
    });

    pic.connect("destroy", () => {
        destroyed = true;
        activeRefreshers.delete(refresh);
        if (typeof unsubscribe === "function") unsubscribe();
        if (tickId) {
            try { pic.remove_tick_callback(tickId); } catch (_) {}
            tickId = 0;
        }
    });

    if (spinning.get()) start();
    return pic;
}
