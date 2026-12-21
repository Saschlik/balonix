import { Astal, Gtk, Gdk } from "astal/gtk4";
import { Variable, bind } from "astal";
import Apps from "gi://AstalApps?version=0.1";
import Adw from "gi://Adw?version=1";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import Pango from "gi://Pango";
import { getMonitorMetrics } from "../service/geometry";
import { omniExpandedMonitors } from "./WindowPill";
import { barState, createPillShadowWindow, applyPillSize, beginExpandedShadow, endExpandedShadow, attachPillAutoCollapse, AutoCollapseController, revealStagedContent, hideStagedContent, wrapInClipStage } from "../service/barState";
import { niri } from "../service/niri";
import { soundService } from "../service/sounds";

const appService = new Apps.Apps();
const appListVersion = Variable(0);
appService.connect("notify::list", () => appListVersion.set(appListVersion.get() + 1));

function getAppDirsSignature(): string {
    const home = GLib.get_home_dir();
    const dirs = [
        `${home}/.local/share/applications`,
        `${home}/.local/share/flatpak/exports/share/applications`,
        "/var/lib/flatpak/exports/share/applications",
        `${home}/.nix-profile/share/applications`,
        "/run/current-system/sw/share/applications",
    ];
    const parts: string[] = [];
    for (const d of dirs) {
        try {
            const info = Gio.File.new_for_path(d).query_info(
                Gio.FILE_ATTRIBUTE_TIME_MODIFIED,
                Gio.FileQueryInfoFlags.NONE,
                null,
            );
            parts.push(`${d}:${info.get_modification_date_time()?.to_unix() ?? 0}`);
        } catch {
            parts.push(`${d}:0`);
        }
    }
    return parts.join("|");
}

let lastAppDirsSig = getAppDirsSignature();
let lastAppDirsCheckUs = GLib.get_monotonic_time();
let appsPrewarmSlot = 0;

export const appsControllers = new Map<string, () => void>();

function chunk<T>(array: T[], size: number): T[][] {
    const chunks: T[][] = [];
    for (let i = 0; i < array.length; i += size) {
        chunks.push(array.slice(i, i + size));
    }
    return chunks;
}

// ── App Drawer Categories (DE/EN) ────────────────────────────────────────
// Primary signal is the freedesktop `Categories` field. Only apps without a
// usable category fall back to generic DE/EN keyword matching.
type CategoryGroup = {
    id: string;
    en: string;
    de: string;
    fd: Set<string>;
    keywords: string[];
};

type AppSection = { id: string; label: string; apps: any[] };

const CATEGORY_GROUPS: CategoryGroup[] = [
    {
        id: "creative", en: "Creative", de: "Kreativ",
        fd: new Set(["Graphics", "Photography", "2DGraphics", "3DGraphics", "VectorGraphics", "RasterGraphics", "Scanning"]),
        keywords: ["design", "image", "photo", "graphic", "draw", "paint", "vector", "3d", "render", "illustration", "pixel", "canvas", "sketch", "color", "colour", "bild", "foto", "grafik", "zeichnen", "malen", "vektor", "rendern", "farbe", "kreativ"],
    },
    {
        id: "media", en: "Media", de: "Medien",
        fd: new Set(["AudioVideo", "Audio", "Video", "Player", "Recorder", "TV", "Music", "Sequencer", "Midi"]),
        keywords: ["music", "audio", "video", "player", "media", "podcast", "record", "stream", "radio", "sound", "mixer", "equalizer", "musik", "medien", "aufnehmen", "klang", "wiedergabe"],
    },
    {
        id: "office", en: "Office", de: "Büro",
        fd: new Set(["Office", "TextEditor", "Spreadsheet", "WordProcessor", "Presentation", "Calendar", "ContactManagement", "Database", "Finance", "ProjectManagement"]),
        keywords: ["office", "document", "text", "word", "spreadsheet", "sheet", "presentation", "slide", "pdf", "note", "calendar", "writer", "calc", "impress", "invoice", "budget", "büro", "dokument", "tabelle", "präsentation", "folie", "notiz", "kalender", "schreiben", "rechnung"],
    },
    {
        id: "internet", en: "Internet", de: "Internet",
        fd: new Set(["Network", "WebBrowser", "Email", "InstantMessaging", "Chat", "FileTransfer", "P2P", "RemoteAccess", "News", "Feed"]),
        keywords: ["browser", "web", "internet", "mail", "email", "chat", "messenger", "network", "download", "torrent", "ftp", "ssh", "vpn", "news", "feed", "nachricht", "netzwerk", "herunterladen", "fernzugriff", "nachrichten"],
    },
    {
        id: "development", en: "Development", de: "Entwicklung",
        fd: new Set(["Development", "IDE", "Debugger", "Profiling", "RevisionControl", "Building", "GUIDesigner"]),
        keywords: ["code", "develop", "programming", "ide", "git", "debug", "compiler", "database", "docker", "container", "terminal", "shell", "entwickeln", "programmieren", "debuggen", "datenbank"],
    },
    {
        id: "games", en: "Games", de: "Spiele",
        fd: new Set(["Game", "Emulator"]),
        keywords: ["game", "gaming", "play", "emulator", "arcade", "spiel", "spielen"],
    },
    {
        id: "system", en: "System & Tools", de: "System & Werkzeuge",
        fd: new Set(["System", "Settings", "Utility", "PackageManager", "FileManager", "TerminalEmulator", "Monitor", "Security", "Accessibility", "Archiving", "Compression"]),
        keywords: ["system", "settings", "utility", "tool", "file manager", "terminal", "monitor", "security", "archive", "compress", "disk", "partition", "backup", "package", "driver", "config", "shell", "einstellungen", "werkzeug", "dateimanager", "überwachung", "sicherheit", "archiv", "komprimieren", "festplatte", "partition", "sicherung", "paket", "treiber", "konfiguration"],
    },
    {
        id: "other", en: "Other", de: "Sonstiges",
        fd: new Set(),
        keywords: [],
    },
];

function categorizeApp(app: any): string {
    const cats: string[] = app.categories || [];
    for (const c of cats) {
        for (const g of CATEGORY_GROUPS) {
            if (g.fd.has(c)) return g.id;
        }
    }
    const haystack = [app.name, app.description, ...(app.keywords || [])].join(" ").toLowerCase();
    for (const g of CATEGORY_GROUPS) {
        if (g.id === "other") continue;
        for (const kw of g.keywords) {
            if (haystack.includes(kw)) return g.id;
        }
    }
    return "other";
}

function getUiLanguage(): "de" | "en" {
    try {
        const path = GLib.build_filenamev([GLib.get_home_dir(), ".config", "balonix", "locale.json"]);
        const [ok, contents] = GLib.file_get_contents(path);
        if (ok) {
            const obj = JSON.parse(new TextDecoder().decode(contents));
            return obj.language === "de" ? "de" : "en";
        }
    } catch (e) {
        // Fall back to German when the locale file is missing or malformed.
    }
    return "de";
}

export function AppsPill(gdkmonitor: Gdk.Monitor) {
    const { TOP, RIGHT } = Astal.WindowAnchor;
    const metrics = getMonitorMetrics(gdkmonitor);
    const isExpanded = Variable(false);
    const hasLoadedApps = Variable(false);
    const searchQuery = Variable("");
    const appCount = Variable(appService.list.length);
    const uiLanguage = Variable<"de" | "en">(getUiLanguage());

    // Staggered post-boot pre-warm so the app grid is already mounted and laid
    // out before the user opens the drawer (eliminates mid-morph lazy-load stutter).
    const prewarmDelayMs = 250 + (appsPrewarmSlot++) * 140;
    GLib.timeout_add(GLib.PRIORITY_LOW, prewarmDelayMs, () => {
        if (!hasLoadedApps.get()) {
            hasLoadedApps.set(true);
            appCount.set(appService.list.length);
        }
        return GLib.SOURCE_REMOVE;
    });

    // Single scrollable list, grouped into category sections (no filters).
    const sections = Variable.derive(
        [hasLoadedApps, searchQuery, appListVersion, uiLanguage],
        (loaded: boolean, query: string, _version: number, lang: "de" | "en") => {
            if (!loaded) return [];
            if (query.trim()) {
                const results = appService.fuzzy_query(query);
                appCount.set(results.length);
                return [{ id: "search", label: "", apps: results }];
            }
            const buckets: Record<string, any[]> = {};
            for (const app of appService.list) {
                const c = categorizeApp(app);
                if (!buckets[c]) buckets[c] = [];
                buckets[c].push(app);
            }
            const result: AppSection[] = [];
            for (const g of CATEGORY_GROUPS) {
                const apps = buckets[g.id];
                if (!apps || apps.length === 0) continue;
                apps.sort((a: any, b: any) => {
                    if (b.frequency !== a.frequency) return b.frequency - a.frequency;
                    return a.name.localeCompare(b.name);
                });
                result.push({ id: g.id, label: lang === "de" ? g.de : g.en, apps });
            }
            appCount.set(appService.list.length);
            return result;
        }
    );

    let win: Astal.Window;
    let containerBox: Gtk.Box;
    let stack: Gtk.Stack;
    let searchEntry: Gtk.Entry;
    let appsScrolled: Gtk.Widget | null = null;
    let appsFlowBox: Gtk.Box | null = null;
    let gridRows: Gtk.Button[][] = [];
    // Parallel zu gridRows: die App hinter jeder Zelle, damit Enter und
    // Pfeil-Navigation direkt im Suchfeld die Treffer kennen.
    let gridApps: any[][] = [];
    // Virtueller Cursor statt echtem GTK-Fokus: -1 = keine Auswahl.
    let selRow = -1;
    let selCol = -1;
    let autoCollapseCtrl: AutoCollapseController | null = null;
    // Window that had keyboard focus before the drawer grabbed it, used to
    // restore focus reliably when the drawer closes again.
    let lastFocusedWindowId: number | null = null;
    let activeAnim: Adw.SpringAnimation | null = null;
    let animGeneration = 0;

    const springParams = new Adw.SpringParams(0.88, 1.0, 420);
    const springParamsClose = new Adw.SpringParams(1.0, 1.0, 520);

    // GTK's `gtk-entry-select-on-focus` setting is enabled by default, so an
    // entry selects its whole text whenever it regains focus. Re-asserting the
    // layer-shell keyboard grab at the end of the morph clears and restores
    // focus, which selected everything the user typed while the drawer was
    // still animating — the next keystroke would then wipe that input. Keep
    // the caret where the user left it instead of selecting the whole text.
    function focusSearchEntry() {
        if (!searchEntry) return;
        const pos = searchEntry.get_position();
        searchEntry.grab_focus();
        searchEntry.select_region(pos, pos);
    }

    function scrollButtonIntoView(btn: Gtk.Button) {
        if (!appsFlowBox) return;
        const scrolled = appsFlowBox.get_ancestor(Gtk.ScrolledWindow) as Gtk.ScrolledWindow | null;
        if (!scrolled) return;
        const vadj = scrolled.get_vadjustment();
        if (!vadj) return;
        const [ok, bounds] = btn.compute_bounds(appsFlowBox);
        if (!ok) return;
        const top = bounds.get_y();
        const bottom = top + bounds.get_height();
        const viewTop = vadj.get_value();
        const viewHeight = vadj.get_page_size();
        const pad = 12;
        if (top - pad < viewTop) {
            vadj.set_value(Math.max(0, top - pad));
        } else if (bottom + pad > viewTop + viewHeight) {
            vadj.set_value(bottom + pad - viewHeight);
        }
    }

    // ── Virtual selection ───────────────────────────────────────────────
    // The entry keeps GTK focus forever; the grid is navigated by a virtual
    // cursor instead of by moving focus between buttons. So typing and arrow
    // keys always act on the same widget – no "press Down first" step.
    function selectCell(r: number, c: number, scroll = true) {
        if (gridRows.length === 0) return;
        const targetRow = Math.max(0, Math.min(r, gridRows.length - 1));
        const rowBtns = gridRows[targetRow];
        if (!rowBtns || rowBtns.length === 0) return;
        const targetCol = Math.max(0, Math.min(c, rowBtns.length - 1));
        if (selRow >= 0 && gridRows[selRow]?.[selCol]) {
            gridRows[selRow][selCol].remove_css_class("app-grid-card-selected");
        }
        selRow = targetRow;
        selCol = targetCol;
        rowBtns[targetCol].add_css_class("app-grid-card-selected");
        if (scroll) scrollButtonIntoView(rowBtns[targetCol]);
    }

    function moveSelection(dRow: number, dCol: number) {
        if (gridRows.length === 0) return;
        if (selRow < 0) {
            selectCell(0, 0);
            return;
        }
        if (dRow !== 0) {
            selectCell(selRow + dRow, selCol);
            return;
        }
        if (dCol === 0) return;
        // Horizontal in Leserichtung, mit Umbruch über Zeilen- und Listenränder.
        let r = selRow;
        let c = selCol + dCol;
        if (c < 0) {
            r -= 1;
            if (r < 0) r = gridRows.length - 1;
            c = gridRows[r].length - 1;
        } else if (c >= gridRows[r].length) {
            r += 1;
            if (r >= gridRows.length) r = 0;
            c = 0;
        }
        selectCell(r, c);
    }

    function scrollGridToTop() {
        (appsFlowBox?.get_ancestor(Gtk.ScrolledWindow) as Gtk.ScrolledWindow | null)?.get_vadjustment()?.set_value(0);
    }

    const setAppsSideMargin = (expanded: boolean, padX: number) => {
        win?.set_margin_right(expanded ? Math.max(0, metrics.windowRightMargin - padX) : metrics.windowRightMargin);
    };

    function toggleExpand() {
        const next = !isExpanded.get();
        isExpanded.set(next);
        soundService.play(next ? "pill_open" : "pill_close");
        autoCollapseCtrl?.onToggle(next);

        // Invalidate any in-flight animation so its "done" callback cannot
        // re-assert the exclusive keyboard mode after we already closed.
        const gen = ++animGeneration;
        if (activeAnim) {
            activeAnim.skip();
            activeAnim = null;
        }

        if (next) {
            if (!hasLoadedApps.get()) {
                hasLoadedApps.set(true);
                appCount.set(appService.list.length);
            }
            revealStagedContent(appsScrolled);
        }

        const targetW = next ? metrics.targetExpandedWidth : 36;
        const targetH = next ? metrics.targetExpandedHeight : 36;
        const startW = containerBox.get_width() || (next ? 36 : metrics.targetExpandedWidth);
        const startH = containerBox.get_height() || (next ? 36 : metrics.targetExpandedHeight);

        if (next) {
            // Remember which window was focused before we take the keyboard.
            lastFocusedWindowId = niri.getFocusedWindowId();

            barState.requestExpand(connector, "apps");
            beginExpandedShadow(
                win, containerBox,
                "astal-bar-apps", "astal-bar-expanded-apps",
                metrics.pillTopMargin, setAppsSideMargin,
            );
            containerBox.add_css_class("pill-expanded");
            containerBox.remove_css_class("pill");
            containerBox.remove_css_class("apps-circle-pill");
            stack.set_transition_duration(200);
            stack.set_visible_child_name("drawer");
            if (win) {
                win.set_keymode(Astal.Keymode.EXCLUSIVE);
            }
            searchEntry?.grab_focus();
        } else {
            hideStagedContent(appsScrolled, true);
            barState.notifyClosed(connector, "apps");
            containerBox.remove_css_class("pill-expanded");
            containerBox.remove_css_class("pill");
            containerBox.add_css_class("apps-circle-pill");
            stack.set_transition_duration(140);
            stack.set_visible_child_name("idle");
            if (win) {
                win.set_keymode(Astal.Keymode.NONE);
            }
            // Guarantee the previously focused app regains focus even if the
            // compositor did not restore it after releasing the keyboard grab.
            niri.restoreFocusIfLost(
                lastFocusedWindowId,
                50,
                () => !isExpanded.get() && barState.getPillState(connector).get() === "none",
            );
        }

        const animTarget = Adw.CallbackAnimationTarget.new((progress: number) => {
            const w = Math.max(36, Math.round(startW + (targetW - startW) * progress));
            const h = Math.max(36, Math.round(startH + (targetH - startH) * progress));
            applyPillSize(win, containerBox, w, h);
        });

        const anim = new Adw.SpringAnimation({
            widget: containerBox,
            value_from: 0,
            value_to: 1,
            spring_params: next ? springParams : springParamsClose,
            target: animTarget,
        });
        activeAnim = anim;

        anim.connect("done", () => {
            // Ignore stale animations that were superseded by a newer toggle.
            if (gen !== animGeneration) return;
            activeAnim = null;
            if (!next) {
                endExpandedShadow(
                    win, containerBox,
                    "astal-bar-apps", "astal-bar-expanded-apps",
                    metrics.pillTopMargin, setAppsSideMargin,
                    36, 36,
                );
                // Only clear search state if non-empty — unconditional set("") would
                // rebuild all app grid cards on every close.
                if (searchQuery.get() !== "") searchQuery.set("");
                if (searchEntry && searchEntry.get_text() !== "") searchEntry.set_text("");
            } else {
                applyPillSize(win, containerBox, targetW, targetH);
                // Fresh selection on every open: first hit, scrolled to top.
                if (gridRows.length > 0) {
                    selectCell(0, 0, false);
                    scrollGridToTop();
                }
                // Only re-assert the keyboard grab when the search entry
                // actually lost focus during the morph. Re-requesting it
                // unconditionally makes GTK re-focus the entry and select all
                // of its text.
                if (!searchEntry?.has_focus) {
                    if (win) win.set_keymode(Astal.Keymode.EXCLUSIVE);
                    focusSearchEntry();
                }
                // Check for newly installed apps & locale changes strictly AFTER
                // the morph settles, throttled so idle opens do zero disk I/O.
                GLib.idle_add(GLib.PRIORITY_LOW, () => {
                    if (gen !== animGeneration || !isExpanded.get()) return GLib.SOURCE_REMOVE;
                    const nextLang = getUiLanguage();
                    if (nextLang !== uiLanguage.get()) uiLanguage.set(nextLang);
                    const nowUs = GLib.get_monotonic_time();
                    if (nowUs - lastAppDirsCheckUs > 10_000_000) {
                        lastAppDirsCheckUs = nowUs;
                        const curSig = getAppDirsSignature();
                        if (curSig !== lastAppDirsSig) {
                            lastAppDirsSig = curSig;
                            appService.reload();
                        }
                    }
                    return GLib.SOURCE_REMOVE;
                });
            }
        });

        anim.play();
    }

    const connector = gdkmonitor.connector || "";
    const pillState = barState.getPillState(connector);

    function closePill() {
        if (isExpanded.get()) {
            toggleExpand();
        }
    }
    barState.registerCloseHandler(connector, "apps", closePill);

    appsControllers.set(connector, toggleExpand);

    return <window
        name="apps-pill"
        namespace="astal-bar-apps"
        setup={(self) => {
            win = self;
            createPillShadowWindow(self, gdkmonitor, TOP | RIGHT, metrics.pillTopMargin, 0, metrics.windowRightMargin);
            win.set_size_request(36, 36);
            win.set_default_size(36, 36);
            const keyCtrl = new Gtk.EventControllerKey();
            keyCtrl.connect("key-pressed", (_ctrl, keyval) => {
                if (keyval === Gdk.KEY_Escape && isExpanded.get()) {
                    toggleExpand();
                    return true;
                }
                return false;
            });
            self.add_controller(keyCtrl);
            autoCollapseCtrl = attachPillAutoCollapse(
                self,
                isExpanded,
                () => {
                    if (isExpanded.get()) toggleExpand();
                },
                () => searchQuery.get().trim().length === 0,
            );
        }}
        gdkmonitor={gdkmonitor}
        exclusivity={Astal.Exclusivity.IGNORE}
        layer={Astal.Layer.TOP}
        anchor={TOP | RIGHT}
        margin_top={metrics.pillTopMargin}
        margin_right={metrics.windowRightMargin}
        visible={bind(pillState).as((state) => {
            if (metrics.isSmallScreen && (state === "omni" || state === "clock")) {
                return false;
            }
            return true;
        })}
    >
        <box
            cssClasses={["apps-circle-pill"]}
            widthRequest={36}
            heightRequest={36}
            overflow={Gtk.Overflow.HIDDEN}
            valign={Gtk.Align.START}
            setup={(self) => { containerBox = self; }}
        >
            <stack
                setup={(self) => { stack = self; }}
                vhomogeneous={false}
                hhomogeneous={false}
                interpolate_size={false}
                transition_type={Gtk.StackTransitionType.CROSSFADE}
                transition_duration={200}
            >
                {/* 1. IDLE APPS BUTTON (3x3 Dot Matrix matching Quickshell) */}
                <box name="idle" valign={Gtk.Align.START} halign={Gtk.Align.END}>
                    <button
                        cssClasses={["apps-btn"]}
                        onClicked={toggleExpand}
                        tooltipText={bind(uiLanguage).as((l) => l === "de" ? "Anwendungen anzeigen" : "Show applications")}
                    >
                        <box orientation={Gtk.Orientation.VERTICAL} spacing={2.5} valign={Gtk.Align.CENTER} halign={Gtk.Align.CENTER} cssClasses={["app-grid-icon"]}>
                            <box orientation={Gtk.Orientation.HORIZONTAL} spacing={2.5}>
                                <box cssClasses={["app-grid-dot"]} />
                                <box cssClasses={["app-grid-dot"]} />
                                <box cssClasses={["app-grid-dot"]} />
                            </box>
                            <box orientation={Gtk.Orientation.HORIZONTAL} spacing={2.5}>
                                <box cssClasses={["app-grid-dot"]} />
                                <box cssClasses={["app-grid-dot"]} />
                                <box cssClasses={["app-grid-dot"]} />
                            </box>
                            <box orientation={Gtk.Orientation.HORIZONTAL} spacing={2.5}>
                                <box cssClasses={["app-grid-dot"]} />
                                <box cssClasses={["app-grid-dot"]} />
                                <box cssClasses={["app-grid-dot"]} />
                            </box>
                        </box>
                    </button>
                </box>

                {/* 2. EXPANDED APPS DRAWER (fixed-size ClipStage: zero inner relayout during morph) */}
                <box
                    name="drawer"
                    hexpand={true}
                    vexpand={true}
                    overflow={Gtk.Overflow.HIDDEN}
                    setup={(host) => {
                        const drawerContent = (
                <box cssClasses={["apps-drawer-content"]} orientation={Gtk.Orientation.VERTICAL} spacing={12} hexpand={true} vexpand={true}>
                    {/* Header Row: Title + Count Badge + Close Button */}
                    <box spacing={10} valign={Gtk.Align.CENTER}>
                        <label
                            label={bind(uiLanguage).as((l) => l === "de" ? "Anwendungen" : "Applications")}
                            cssClasses={["expanded-header-title"]}
                        />
                        <label
                            label={bind(appCount).as((c) => String(c))}
                            cssClasses={["apps-count-badge"]}
                        />
                        <box hexpand={true} />
                        <button
                            valign={Gtk.Align.CENTER}
                            halign={Gtk.Align.CENTER}
                            widthRequest={28}
                            heightRequest={28}
                            cssClasses={["close-circle-btn"]}
                            onClicked={toggleExpand}
                            tooltipText={bind(uiLanguage).as((l) => l === "de" ? "Schließen (Esc)" : "Close (Esc)")}
                        >
                            <label label="✕" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
                        </button>
                    </box>

                    {/* Integrated Search Box matching Quickshell */}
                    <box cssClasses={["search-bar-box"]} spacing={8} valign={Gtk.Align.CENTER}>
                        <label label="󰍉" cssClasses={["search-icon"]} />
                        <entry
                            setup={(self) => {
                                searchEntry = self;
                                const entryKey = new Gtk.EventControllerKey();
                                // CAPTURE: run before the entry's own key handling, otherwise
                                // Left/Right never reach us – the entry consumes them for the
                                // text caret in the bubble phase.
                                entryKey.set_propagation_phase(Gtk.PropagationPhase.CAPTURE);
                                entryKey.connect("key-pressed", (_ctrl: Gtk.EventControllerKey, keyval: number, _keycode: number, state: number) => {
                                    if (keyval === Gdk.KEY_Escape) {
                                        toggleExpand();
                                        return true;
                                    }
                                    if (gridRows.length === 0) return false;
                                    switch (keyval) {
                                        case Gdk.KEY_Down:
                                            moveSelection(1, 0);
                                            return true;
                                        case Gdk.KEY_Up:
                                            moveSelection(-1, 0);
                                            return true;
                                        case Gdk.KEY_Tab:
                                            moveSelection(0, 1);
                                            return true;
                                        case Gdk.KEY_ISO_Left_Tab:
                                            moveSelection(0, -1);
                                            return true;
                                        // Plain Left/Right navigate the grid. With Shift or Ctrl
                                        // they keep their native meaning (select / word-jump),
                                        // and Home/End/Backspace still edit the text normally.
                                        case Gdk.KEY_Right:
                                            if (state & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.SHIFT_MASK)) return false;
                                            moveSelection(0, 1);
                                            return true;
                                        case Gdk.KEY_Left:
                                            if (state & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.SHIFT_MASK)) return false;
                                            moveSelection(0, -1);
                                            return true;
                                    }
                                    return false;
                                });
                                self.add_controller(entryKey);
                            }}
                            placeholderText={bind(uiLanguage).as((l) => l === "de" ? "Apps suchen…" : "Search apps…")}
                            cssClasses={["search-text-input"]}
                            hexpand={true}
                            onChanged={(self) => {
                                const text = self.get_text();
                                if (text !== searchQuery.get()) {
                                    searchQuery.set(text);
                                }
                            }}
                            onActivate={() => {
                                const app = selRow >= 0 ? gridApps[selRow]?.[selCol] : null;
                                if (app) {
                                    app.launch();
                                    toggleExpand();
                                }
                            }}
                        />
                        <button
                            cssClasses={["clear-search-btn"]}
                            visible={bind(searchQuery).as((q) => q.length > 0)}
                            onClicked={() => {
                                searchEntry.set_text("");
                                searchQuery.set("");
                            }}
                        >
                            ✕
                        </button>
                    </box>

                    {/* 5-Column Grid with Strict Baseline-Aligned Icons & Labels */}
                    <box
                        setup={(self) => { appsScrolled = self; }}
                        visible={true}
                        cssClasses={["pill-content-stage"]}
                        vexpand={true}
                    >
                        <Gtk.ScrolledWindow
                            vexpand={true}
                            hexpand={true}
                            minContentWidth={0}
                            minContentHeight={0}
                            propagateNaturalWidth={false}
                            propagateNaturalHeight={false}
                            overflow={Gtk.Overflow.HIDDEN}
                            hscrollbarPolicy={Gtk.PolicyType.NEVER}
                            vscrollbarPolicy={Gtk.PolicyType.AUTOMATIC}
                            kineticScrolling={true}
                            overlayScrolling={true}
                        >
                            <box
                                setup={(self) => {
                                    appsFlowBox = self;
                                }}
                            orientation={Gtk.Orientation.VERTICAL}
                            spacing={10}
                            cssClasses={["app-flowbox"]}
                        >
                            {bind(sections).as((secs) => {
                                gridRows = [];
                                gridApps = [];
                                selRow = -1;
                                selCol = -1;
                                const built = secs.map((section: AppSection) => (
                                <box
                                    orientation={Gtk.Orientation.VERTICAL}
                                    spacing={8}
                                    cssClasses={section.label ? ["app-section-card"] : []}
                                >
                                    {section.label ? (
                                        <centerbox>
                                            <label
                                                label={section.label}
                                                cssClasses={["app-section-header"]}
                                                halign={Gtk.Align.START}
                                            />
                                            <box />
                                            <label
                                                label={String(section.apps.length)}
                                                cssClasses={["apps-count-badge"]}
                                                valign={Gtk.Align.CENTER}
                                                halign={Gtk.Align.END}
                                            />
                                        </centerbox>
                                    ) : null}
                                    {chunk(section.apps, 5).map((row) => {
                                        const rowBtns: Gtk.Button[] = [];
                                        const rowApps: any[] = [];
                                        gridRows.push(rowBtns);
                                        gridApps.push(rowApps);
                                        return (
                                        <box orientation={Gtk.Orientation.HORIZONTAL} spacing={8} homogeneous={true}>
                                            {row.map((app: any, colIdx: number) => {
                                                return (
                                                    <button
                                                        cssClasses={["app-grid-card"]}
                                                        focusable={false}
                                                        setup={(btn) => {
                                                            rowBtns[colIdx] = btn;
                                                            rowApps[colIdx] = app;
                                                        }}
                                                        onClicked={() => {
                                                            app.launch();
                                                            toggleExpand();
                                                        }}
                                                        tooltipText={app.description || app.name}
                                                    >
                                                        <box orientation={Gtk.Orientation.VERTICAL} spacing={6} valign={Gtk.Align.START} halign={Gtk.Align.FILL}>
                                                            {/* Fixed 40x40 Icon Box guarantees 100% laser-straight icon baselines */}
                                                            <box widthRequest={40} heightRequest={40} halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER}>
                                                                <image
                                                                    iconName={app.icon_name || "application-x-executable"}
                                                                    pixelSize={36}
                                                                    halign={Gtk.Align.CENTER}
                                                                    valign={Gtk.Align.CENTER}
                                                                />
                                                            </box>
                                                            {/* Fixed 32px Label Box guarantees 100% laser-straight text baseline */}
                                                            <box heightRequest={32} halign={Gtk.Align.FILL} valign={Gtk.Align.CENTER}>
                                                                <label
                                                                    label={app.name}
                                                                    cssClasses={["app-grid-name"]}
                                                                    justify={Gtk.Justification.CENTER}
                                                                    wrap={true}
                                                                    wrapMode={Pango.WrapMode.WORD_CHAR}
                                                                    lines={2}
                                                                    xalign={0.5}
                                                                    hexpand={true}
                                                                    halign={Gtk.Align.FILL}
                                                                    valign={Gtk.Align.CENTER}
                                                                />
                                                            </box>
                                                        </box>
                                                    </button>
                                                );
                                            })}
                                            {Array.from({ length: 5 - row.length }).map(() => (
                                                <box />
                                            ))}
                                        </box>
                                        );
                                    })}
                                </box>
                            ));
                                // Nach jedem Filter-Update: ersten Treffer auswählen und
                                // nach oben scrollen, sobald die neuen Karten gemountet sind.
                                GLib.idle_add(GLib.PRIORITY_LOW, () => {
                                    if (gridRows.length > 0) {
                                        selectCell(0, 0, false);
                                        scrollGridToTop();
                                    }
                                    return GLib.SOURCE_REMOVE;
                                });
                                return built;
                            })}
                        </box>
                    </Gtk.ScrolledWindow>
                    </box>
                </box>
                        ) as unknown as Gtk.Widget;
                        host.append(wrapInClipStage(
                            drawerContent,
                            Math.max(240, metrics.targetExpandedWidth),
                            Math.max(200, metrics.targetExpandedHeight),
                        ));
                    }}
                />
            </stack>
        </box>
    </window>;
}
