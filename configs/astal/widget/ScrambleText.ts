import GLib from "gi://GLib";
import Gio from "gi://Gio";
import { Gtk } from "astal/gtk4";
import { MATUGEN_DIR } from "../service/paths";

export interface ScrambleOptions {
    glyphPool?: string;
    stepMs?: number;
    scrambleColor?: string;
    lockSpeed?: number;
    onFinished?: () => void;
}

const DEFAULT_GLYPH_POOL = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ#$%/&!?*@~<>";

// ── Cached Matugen Palette Reader (zero synchronous disk reads per focus change) ──
let cachedColors = new Map<string, string>();
let cachedMtime = "";
let lastMtimeCheckUs = 0;
const MTIME_CHECK_INTERVAL_US = 1_000_000; // 1s

export function invalidateMatugenColorCache() {
    cachedMtime = "";
    lastMtimeCheckUs = 0;
    cachedColors.clear();
}

function refreshMatugenColorCache() {
    const nowUs = GLib.get_monotonic_time();
    if (cachedMtime && (nowUs - lastMtimeCheckUs) < MTIME_CHECK_INTERVAL_US) {
        return;
    }
    lastMtimeCheckUs = nowUs;

    const path = `${MATUGEN_DIR}/gtk-4.css`;
    try {
        if (!GLib.file_test(path, GLib.FileTest.EXISTS)) return;
        const info = Gio.File.new_for_path(path).query_info(
            "time::modified",
            Gio.FileQueryInfoFlags.NONE,
            null,
        );
        const mtime = String(info.get_attribute_uint64("time::modified"));
        if (mtime === cachedMtime && cachedColors.size > 0) return;

        const [ok, bytes] = GLib.file_get_contents(path);
        if (!ok || !bytes) return;
        const content = new TextDecoder().decode(bytes);
        const next = new Map<string, string>();
        const re = /@define-color\s+([a-zA-Z0-9_-]+)\s+(#[0-9a-fA-F]{3,8})/g;
        let m: RegExpExecArray | null;
        while ((m = re.exec(content)) !== null) {
            next.set(m[1], m[2]);
        }
        cachedColors = next;
        cachedMtime = mtime;
    } catch (_) {}
}

export function getMatugenAccentColor(): string {
    refreshMatugenColorCache();
    return cachedColors.get("accent_color") || "#00ae88";
}

export function getMatugenColor(name: string, fallback: string): string {
    refreshMatugenColorCache();
    return cachedColors.get(name) || fallback;
}

function escapePangoXml(text: string): string {
    return text
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;");
}

/**
 * Animates a Gtk.Label's text with a crisp staggered decode wave from left to
 * right. The active frontier glows in the Matugen accent color while resolved
 * characters settle cleanly into standard foreground text.
 */
export function animateScramble(
    label: Gtk.Label,
    newText: string,
    options: ScrambleOptions = {},
): () => void {
    const glyphs = options.glyphPool || DEFAULT_GLYPH_POOL;
    const stepMs = options.stepMs || 22;
    const scrambleColor = options.scrambleColor || getMatugenAccentColor();
    const lockSpeed = options.lockSpeed || 1.05;

    if (!newText || newText.trim() === "") {
        const prevTimer = (label as any)._scrambleTimerId;
        if (prevTimer) {
            GLib.source_remove(prevTimer);
            (label as any)._scrambleTimerId = null;
        }
        label.set_use_markup(false);
        label.set_text("");
        (label as any)._prevTargetText = "";
        return () => {};
    }

    const prevTarget = (label as any)._prevTargetText;
    if (prevTarget === newText && (label as any)._scrambleTimerId) {
        return () => {};
    }
    if (prevTarget === newText && label.get_text() === newText) {
        return () => {};
    }

    const prevTimer = (label as any)._scrambleTimerId;
    if (prevTimer) {
        GLib.source_remove(prevTimer);
        (label as any)._scrambleTimerId = null;
    }

    (label as any)._prevTargetText = newText;

    // Limit scramble tail length so long window titles resolve quickly and
    // smoothly without lagging behind the user's eye.
    let step = 0;
    const len = newText.length;
    const effectiveSpeed = Math.max(lockSpeed, len / 12);
    const maxSteps = Math.min(16, Math.max(5, Math.ceil(len / effectiveSpeed) + 2));

    const renderStep = (currentStep: number) => {
        if (currentStep >= maxSteps) {
            try {
                label.set_markup(escapePangoXml(newText));
            } catch (_) {
                label.set_use_markup(false);
                label.set_text(newText);
            }
            (label as any)._scrambleTimerId = null;
            options.onFinished?.();
            return GLib.SOURCE_REMOVE;
        }

        const lockedCount = Math.min(len, Math.floor(currentStep * effectiveSpeed));
        const frontierEnd = Math.min(len, lockedCount + 6);
        const lockedPart = newText.substring(0, lockedCount);
        let scramblingPart = "";

        for (let i = lockedCount; i < frontierEnd; i++) {
            const ch = newText.charAt(i);
            if (
                ch === " " || ch === ":" || ch === "/" || ch === "-" || ch === "•" ||
                ch === "—" || ch === "." || ch === "(" || ch === ")" || ch === "[" || ch === "]" || ch === "…"
            ) {
                scramblingPart += ch;
            } else if (ch >= "0" && ch <= "9") {
                scramblingPart += Math.floor(Math.random() * 10).toString();
            } else {
                scramblingPart += glyphs.charAt(Math.floor(Math.random() * glyphs.length));
            }
        }

        const safeLocked = escapePangoXml(lockedPart);
        const safeScrambling = escapePangoXml(scramblingPart);

        label.set_use_markup(true);
        if (safeScrambling.length > 0) {
            label.set_markup(`${safeLocked}<span foreground="${scrambleColor}" weight="bold">${safeScrambling}</span>`);
        } else {
            label.set_markup(safeLocked);
        }

        return GLib.SOURCE_CONTINUE;
    };

    renderStep(0);

    const timerId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, stepMs, () => {
        step++;
        return renderStep(step);
    });

    (label as any)._scrambleTimerId = timerId;

    return () => {
        if ((label as any)._scrambleTimerId) {
            GLib.source_remove((label as any)._scrambleTimerId);
            (label as any)._scrambleTimerId = null;
        }
    };
}

export interface MatrixGhostController {
    streamResponse: (realMarkdownText: string, onFinish?: () => void) => void;
    /** Replace the thinking stage headline with the live harness stage. */
    setStage: (stageText: string) => void;
    stop: () => void;
}

const THINKING_PHASES = [
    "ANALYSIERE ANFRAGE…",
    "PRÜFE SYSTEMKONTEXT…",
    "BEWERTE TALENTE…",
    "FORMULIERE ANTWORT…",
];

/**
 * Calm, layout-stable 2-Stage Thinking & Token-Stream Renderer.
 *
 * Stage 1 (Thinking):
 * Keeps a steady 2-line telemetry footprint (no random height-jumping
 * backspaces) showing the real orchestrator stage in Matugen accent color
 * plus a subtle rolling glyph wave underneath.
 *
 * Stage 2 (Progressive Token Reveal):
 * Smoothly unveils the real formatted answer left-to-right on word boundaries
 * with a subtle accent frontier cursor, finishing cleanly in ~220–550 ms.
 */
export function startMatrixGhostStream(
    label: Gtk.Label,
    markdownConverter: (md: string) => string,
    scrambleColor?: string,
): MatrixGhostController {
    const glyphs = "0123456789ABCDEF·:─";
    const activeColor = scrambleColor || getMatugenAccentColor();

    const prevTimer = (label as any)._ghostTimerId;
    if (prevTimer) {
        GLib.source_remove(prevTimer);
        (label as any)._ghostTimerId = null;
    }

    let isStreaming = false;
    let fullTargetText = "";
    let overwriteIndex = 0;
    let finishCb: (() => void) | undefined;
    let tickCount = 0;
    let currentStage = THINKING_PHASES[0];
    let stageDecodeStep = 0;
    let hasExplicitStage = false;
    let stopped = false;

    const RIBBON_LEN = 32;
    const ribbon: string[] = Array.from({ length: RIBBON_LEN }, (_, i) =>
        i % 6 === 5 ? " " : glyphs.charAt(Math.floor(Math.random() * glyphs.length)),
    );

    const stopTimer = () => {
        stopped = true;
        if ((label as any)._ghostTimerId) {
            GLib.source_remove((label as any)._ghostTimerId);
            (label as any)._ghostTimerId = null;
        }
    };

    const renderThinkingFrame = () => {
        if (!hasExplicitStage && tickCount > 0 && tickCount % 70 === 0) {
            const nextIdx = (Math.floor(tickCount / 70)) % THINKING_PHASES.length;
            currentStage = THINKING_PHASES[nextIdx];
            stageDecodeStep = 0;
        }

        stageDecodeStep++;

        // Subtle wave along the fixed-width telemetry ribbon
        const waveHead = tickCount % RIBBON_LEN;
        for (let i = 0; i < RIBBON_LEN; i++) {
            if (i % 6 === 5) {
                ribbon[i] = " ";
                continue;
            }
            const dist = Math.abs(i - waveHead);
            if (dist <= 2 || Math.random() < 0.08) {
                ribbon[i] = glyphs.charAt(Math.floor(Math.random() * glyphs.length));
            }
        }

        const cursor = (tickCount % 14 < 9) ? "▌" : " ";
        const safeRibbon = escapePangoXml(ribbon.join(""));

        try {
            label.set_use_markup(true);
            if (hasExplicitStage) {
                // Status row above already displays the live stage headline; keep the body
                // as a clean, calm telemetry ribbon without duplicating the same string.
                label.set_markup(
                    `<tt><span foreground="${activeColor}" alpha="68%">${safeRibbon}</span> <span foreground="${activeColor}">${cursor}</span></tt>`,
                );
            } else {
                const len = currentStage.length;
                const locked = Math.min(len, Math.floor(stageDecodeStep * 1.6));
                let headline = currentStage.substring(0, locked);
                for (let i = locked; i < Math.min(len, locked + 4); i++) {
                    const ch = currentStage.charAt(i);
                    headline += ch === " " ? " " : glyphs.charAt(Math.floor(Math.random() * 16));
                }
                const safeHeadline = escapePangoXml(headline);
                label.set_markup(
                    `<tt><span foreground="${activeColor}" weight="bold">${safeHeadline}</span><span foreground="${activeColor}">${cursor}</span>\n` +
                    `<span foreground="${activeColor}" alpha="42%">${safeRibbon}</span></tt>`,
                );
            }
        } catch (_) {
            label.set_text(currentStage);
        }
    };

    const renderStreamFrame = (): boolean => {
        const len = fullTargetText.length;
        // Adaptive cadence: short replies settle in ~220ms, long replies in ~550ms
        const chunk = Math.max(4, Math.ceil(len / 22));
        overwriteIndex = Math.min(len, overwriteIndex + chunk);

        if (overwriteIndex < len) {
            const nextSpace = fullTargetText.indexOf(" ", overwriteIndex);
            if (nextSpace !== -1 && nextSpace - overwriteIndex <= 5) {
                overwriteIndex = nextSpace + 1;
            }
        }

        if (overwriteIndex >= len) {
            try {
                label.set_use_markup(true);
                label.set_markup(markdownConverter(fullTargetText));
            } catch (_) {
                label.set_use_markup(false);
                label.set_text(fullTargetText);
            }
            (label as any)._ghostTimerId = null;
            finishCb?.();
            return GLib.SOURCE_REMOVE;
        }

        const decodedPart = fullTargetText.substring(0, overwriteIndex);
        const tailLen = Math.min(8, len - overwriteIndex);
        let frontier = "";
        for (let i = 0; i < tailLen; i++) {
            const srcCh = fullTargetText.charAt(overwriteIndex + i);
            if (srcCh === " " || srcCh === "\n") {
                frontier += srcCh;
            } else {
                frontier += glyphs.charAt(Math.floor(Math.random() * 16));
            }
        }

        const realPango = markdownConverter(decodedPart);
        const safeFrontier = escapePangoXml(frontier);

        try {
            label.set_use_markup(true);
            label.set_markup(
                `${realPango}<span foreground="${activeColor}" weight="bold">▌</span><span foreground="${activeColor}" alpha="55%">${safeFrontier}</span>`,
            );
        } catch (_) {
            // Partial markdown (e.g. unclosed ** or `) can produce malformed Pango
            // mid-stream; fall back cleanly to escaped plain text for this frame.
            try {
                label.set_markup(
                    `${escapePangoXml(decodedPart)}<span foreground="${activeColor}" weight="bold">▌</span>`,
                );
            } catch {
                label.set_text(decodedPart);
            }
        }

        return GLib.SOURCE_CONTINUE;
    };

    // Draw frame 0 immediately so the card is never empty for a single frame
    renderThinkingFrame();

    const timerId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 32, () => {
        if (stopped) return GLib.SOURCE_REMOVE;
        tickCount++;
        if (!isStreaming) {
            renderThinkingFrame();
            return GLib.SOURCE_CONTINUE;
        }
        return renderStreamFrame();
    });

    (label as any)._ghostTimerId = timerId;

    return {
        streamResponse: (realMarkdownText: string, onFinish?: () => void) => {
            if (stopped) return;
            if (!realMarkdownText || realMarkdownText.trim().length === 0) {
                stopTimer();
                label.set_text("");
                onFinish?.();
                return;
            }

            fullTargetText = realMarkdownText.trim();
            overwriteIndex = 0;
            finishCb = onFinish;
            isStreaming = true;
        },
        setStage: (stageText: string) => {
            if (isStreaming || stopped) return;
            const normalized = (stageText || "").trim();
            if (!normalized) return;
            const upper = normalized.toUpperCase();
            if (upper === currentStage) return;
            hasExplicitStage = true;
            currentStage = upper;
            stageDecodeStep = 0;
        },
        stop: stopTimer,
    };
}
