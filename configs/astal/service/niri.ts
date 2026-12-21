import Gio from "gi://Gio";
import GLib from "gi://GLib";
import AstalWl from "gi://AstalWl?version=0.1";
import AstalWorkspace from "gi://AstalWorkspace?version=0.1";
import { Variable } from "astal";
import { SCRIPTS_DIR } from "./paths";

export interface NavState {
    canFocusLeft: boolean;
    canFocusRight: boolean;
    /** Mehr als eine Spalte in diese Richtung -> der "ganz nach ..."-Schritt ist sinnvoll. */
    canFocusFirst: boolean;
    canFocusLast: boolean;
}

export interface MonitorWindowState {
    hasWindow: boolean;
    title: string;
    appId: string;
    appIcon: string;
    windowId: number | null;
    isFloating: boolean;
}

class NiriService {
    // Legacy global fallbacks
    readonly title = Variable<string>("Balonix");
    readonly appId = Variable<string>("");
    readonly activeAppIcon = Variable<string>("");
    readonly hasWindow = Variable<boolean>(false);
    
    // Per-monitor navigation state variables
    private navMap = new Map<string, Variable<NavState>>();
    // Per-monitor window state variables
    private windowMap = new Map<string, Variable<MonitorWindowState>>();
    private iconCache = new Map<string, string>();
    private pendingIcons = new Set<string>();
    private workspacesState: any[] = [];
    private windowsState = new Map<number, any>();
    private debounceTimer: number | null = null;

    constructor() {
        // Start the ext-workspace / wl_output listeners early so they are
        // populated by the time the user scrolls the pill.
        this.getWlRegistry();
        this.getWorkspaceManager();
        this.updateState();
        this.startEventStream();
    }

    public getWindowState(connector: string): Variable<MonitorWindowState> {
        let v = this.windowMap.get(connector);
        if (!v) {
            v = Variable<MonitorWindowState>({
                hasWindow: false,
                title: "Balonix",
                appId: "",
                appIcon: "",
                windowId: null,
                isFloating: false,
            });
            this.windowMap.set(connector, v);
        }
        return v;
    }

    public getNav(connector: string): Variable<NavState> {
        let v = this.navMap.get(connector);
        if (!v) {
            v = Variable<NavState>({ canFocusLeft: false, canFocusRight: false, canFocusFirst: false, canFocusLast: false });
            this.navMap.set(connector, v);
        }
        return v;
    }

    private resolveIcon(appId: string): string {
        if (!appId) return "";
        if (this.iconCache.has(appId)) return this.iconCache.get(appId)!;
        if (this.pendingIcons.has(appId)) return "";

        this.pendingIcons.add(appId);
        const bridgePath = `${SCRIPTS_DIR}/launcher/launcher_bridge.py`;
        try {
            const proc = Gio.Subprocess.new(
                ["python3", bridgePath, "resolve-icon", appId],
                Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE,
            );
            proc.communicate_utf8_async(null, null, (_p, res) => {
                this.pendingIcons.delete(appId);
                try {
                    const [, stdout] = proc.communicate_utf8_finish(res);
                    const path = (stdout || "").trim().replace(/^file:\/\//, "");
                    this.iconCache.set(appId, path);
                    if (path) {
                        this.recomputeFromState();
                    }
                } catch (_) {
                    this.iconCache.set(appId, "");
                }
            });
        } catch (_) {
            this.pendingIcons.delete(appId);
            this.iconCache.set(appId, "");
        }
        return "";
    }

    private runCmd(cmd: string): string {
        try {
            const [ok, stdout] = GLib.spawn_command_line_sync(cmd);
            if (ok && stdout) {
                return new TextDecoder().decode(stdout).trim();
            }
        } catch (e) {
            console.error("Niri cmd error:", e);
        }
        return "";
    }

    // GLib.spawn_command_line_async() does NOT run a shell, so `;` is not a
    // command separator. Wrap chained commands in `sh -c` to execute them
    // sequentially (e.g. focus a window, then act on it).
    private runShell(cmd: string) {
        GLib.spawn_command_line_async(`sh -c '${cmd}'`);
    }

    public updateState() {
        try {
            const wsRaw = this.runCmd("niri msg -j workspaces");
            const winsRaw = this.runCmd("niri msg -j windows");
            if (!wsRaw || !winsRaw) return;

            this.workspacesState = JSON.parse(wsRaw);
            const windows: any[] = JSON.parse(winsRaw);
            this.windowsState.clear();
            for (const w of windows) {
                if (typeof w?.id === "number") {
                    this.windowsState.set(w.id, w);
                }
            }
            this.recomputeFromState();
        } catch (e) {
            console.error("Niri updateState error:", e);
        }
    }

    private applyEvent(ev: any): boolean {
        if (!ev || typeof ev !== "object") return false;

        if (ev.WorkspacesChanged && Array.isArray(ev.WorkspacesChanged.workspaces)) {
            this.workspacesState = ev.WorkspacesChanged.workspaces;
            return true;
        }
        if (ev.WorkspaceActivated && typeof ev.WorkspaceActivated.id === "number") {
            const actId = ev.WorkspaceActivated.id;
            const focused = Boolean(ev.WorkspaceActivated.focused);
            const targetWs = this.workspacesState.find(w => w.id === actId);
            const targetOut = targetWs?.output;
            for (const ws of this.workspacesState) {
                if (targetOut && ws.output === targetOut) {
                    ws.is_active = (ws.id === actId);
                }
                if (focused) {
                    ws.is_focused = (ws.id === actId);
                }
            }
            return true;
        }
        if (ev.WorkspaceActiveWindowChanged && typeof ev.WorkspaceActiveWindowChanged.workspace_id === "number") {
            const ws = this.workspacesState.find(w => w.id === ev.WorkspaceActiveWindowChanged.workspace_id);
            if (ws) {
                ws.active_window_id = ev.WorkspaceActiveWindowChanged.active_window_id ?? null;
                return true;
            }
        }
        if (ev.WindowsChanged && Array.isArray(ev.WindowsChanged.windows)) {
            this.windowsState.clear();
            for (const w of ev.WindowsChanged.windows) {
                if (typeof w?.id === "number") {
                    this.windowsState.set(w.id, w);
                }
            }
            return true;
        }
        if (ev.WindowOpenedOrChanged && ev.WindowOpenedOrChanged.window) {
            const win = ev.WindowOpenedOrChanged.window;
            if (typeof win.id === "number") {
                if (win.is_focused) {
                    for (const existing of this.windowsState.values()) {
                        existing.is_focused = false;
                    }
                }
                this.windowsState.set(win.id, win);
                return true;
            }
        }
        if (ev.WindowClosed && typeof ev.WindowClosed.id === "number") {
            this.windowsState.delete(ev.WindowClosed.id);
            return true;
        }
        if (ev.WindowFocusChanged) {
            const focId = ev.WindowFocusChanged.id ?? null;
            for (const w of this.windowsState.values()) {
                w.is_focused = (w.id === focId);
            }
            return true;
        }
        if (ev.WindowLayoutsChanged && Array.isArray(ev.WindowLayoutsChanged.changes)) {
            for (const pair of ev.WindowLayoutsChanged.changes) {
                if (Array.isArray(pair) && pair.length >= 2) {
                    const w = this.windowsState.get(pair[0]);
                    if (w) w.layout = pair[1];
                }
            }
            return true;
        }
        return false;
    }

    private recomputeFromState() {
        try {
            const workspaces = this.workspacesState;
            const windows = Array.from(this.windowsState.values());
            if (workspaces.length === 0 && windows.length === 0) return;

            // 1. Check focused window (in-memory from event stream)
            const focusedWin = windows.find(w => w.is_focused) || null;

            // Global fallback update
            if (focusedWin && focusedWin.title) {
                this.title.set(focusedWin.title || "Balonix");
                const newAppId = focusedWin.app_id || "";
                this.appId.set(newAppId);
                this.activeAppIcon.set(this.resolveIcon(newAppId));
                this.hasWindow.set(true);
            } else if (windows.length === 0) {
                this.title.set("Balonix");
                this.appId.set("");
                this.activeAppIcon.set("");
                this.hasWindow.set(false);
            }

            // 2. Per-monitor window & navigation state
            const outputs = new Set(workspaces.map(w => w.output).filter(Boolean));
            for (const out of outputs) {
                const activeWs = workspaces.find(w => w.output === out && w.is_active);
                if (!activeWs) continue;

                const wsWins = windows.filter(w => w.workspace_id === activeWs.id);

                let curWin: any = null;
                if (focusedWin && wsWins.some(w => w.id === focusedWin.id)) {
                    curWin = focusedWin;
                } else if (activeWs.active_window_id) {
                    curWin = wsWins.find(w => w.id === activeWs.active_window_id);
                }
                if (!curWin && wsWins.length > 0) {
                    curWin = wsWins[0];
                }

                const monVar = this.getWindowState(out);
                const prev = monVar.get();
                if (curWin && curWin.title) {
                    const appId = curWin.app_id || "";
                    const iconPath = this.resolveIcon(appId);
                    const nextTitle = curWin.title || "Balonix";
                    const nextWinId = curWin.id || null;
                    const nextFloating = Boolean(curWin.is_floating);
                    if (!prev.hasWindow || prev.title !== nextTitle || prev.appId !== appId || prev.appIcon !== iconPath || prev.windowId !== nextWinId || prev.isFloating !== nextFloating) {
                        monVar.set({
                            hasWindow: true,
                            title: nextTitle,
                            appId: appId,
                            appIcon: iconPath,
                            windowId: nextWinId,
                            isFloating: nextFloating,
                        });
                    }
                } else {
                    if (prev.hasWindow || prev.title !== "Balonix") {
                        monVar.set({
                            hasWindow: false,
                            title: "Balonix",
                            appId: "",
                            appIcon: "",
                            windowId: null,
                            isFloating: false,
                        });
                    }
                }

                // Calculate navigation for this output
                const tilingWins = wsWins.filter(w => !w.is_floating);
                const navVar = this.getNav(out);
                const prevNav = navVar.get();
                if (tilingWins.length <= 1) {
                    if (prevNav.canFocusLeft || prevNav.canFocusRight ||
                        prevNav.canFocusFirst || prevNav.canFocusLast) {
                        navVar.set({ canFocusLeft: false, canFocusRight: false,
                                     canFocusFirst: false, canFocusLast: false });
                    }
                    continue;
                }

                let navWin = tilingWins.find(w => w.is_focused);
                if (!navWin && activeWs.active_window_id) {
                    navWin = tilingWins.find(w => w.id === activeWs.active_window_id);
                }
                if (!navWin) navWin = tilingWins[0];

                const curCol = (navWin && navWin.layout?.pos_in_scrolling_layout) 
                    ? navWin.layout.pos_in_scrolling_layout[0] 
                    : 1;

                const columnIndex = (w: any): number | null =>
                    w.layout?.pos_in_scrolling_layout ? w.layout.pos_in_scrolling_layout[0] : null;

                const canLeft  = tilingWins.some(w => { const c = columnIndex(w); return c !== null && c < curCol; });
                const canRight = tilingWins.some(w => { const c = columnIndex(w); return c !== null && c > curCol; });
                const canFirst = tilingWins.some(w => { const c = columnIndex(w); return c !== null && c < curCol - 1; });
                const canLast  = tilingWins.some(w => { const c = columnIndex(w); return c !== null && c > curCol + 1; });

                if (prevNav.canFocusLeft !== canLeft || prevNav.canFocusRight !== canRight ||
                    prevNav.canFocusFirst !== canFirst || prevNav.canFocusLast !== canLast) {
                    navVar.set({
                        canFocusLeft: canLeft,
                        canFocusRight: canRight,
                        canFocusFirst: canFirst,
                        canFocusLast: canLast,
                    });
                }
            }
        } catch (e) {
            console.error("Niri recomputeFromState error:", e);
        }
    }

    private startEventStream() {
        try {
            const proc = new Gio.Subprocess({
                argv: ["niri", "msg", "-j", "event-stream"],
                flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE
            });
            proc.init(null);

            const stream = new Gio.DataInputStream({
                base_stream: proc.get_stdout_pipe()!,
                close_base_stream: true
            });

            const readNext = () => {
                stream.read_line_async(GLib.PRIORITY_DEFAULT, null, (source, res) => {
                    try {
                        const [line] = source!.read_line_finish_utf8(res);
                        if (line !== null) {
                            let handled = false;
                            try {
                                handled = this.applyEvent(JSON.parse(line));
                            } catch (_) {}
                            if (handled && !this.debounceTimer) {
                                this.debounceTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 4, () => {
                                    this.recomputeFromState();
                                    this.debounceTimer = null;
                                    return GLib.SOURCE_REMOVE;
                                });
                            }
                            readNext();
                        }
                    } catch (e) {
                        // Restart on error after 1s
                        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1000, () => {
                            this.startEventStream();
                            return GLib.SOURCE_REMOVE;
                        });
                    }
                });
            };

            readNext();
        } catch (e) {
            console.error("Failed to start Niri event stream:", e);
        }
    }

    public focusColumnLeft() {
        GLib.spawn_command_line_async("niri msg action focus-column-left");
    }

    public focusColumnRight() {
        GLib.spawn_command_line_async("niri msg action focus-column-right");
    }

    /** Mod+Home — erste Spalte der unendlichen Leinwand. */
    public focusColumnFirst() {
        GLib.spawn_command_line_async("niri msg action focus-column-first");
    }

    /** Mod+End — letzte Spalte der unendlichen Leinwand. */
    public focusColumnLast() {
        GLib.spawn_command_line_async("niri msg action focus-column-last");
    }

    /**
     * Id of the window that currently holds keyboard focus, or `null` when no
     * window is focused (e.g. while a layer-shell surface has exclusive focus).
     */
    public getFocusedWindowId(): number | null {
        if (this.windowsState.size > 0) {
            for (const w of this.windowsState.values()) {
                if (w.is_focused && typeof w.id === "number") {
                    return w.id;
                }
            }
            return null;
        }
        const raw = this.runCmd("niri msg -j focused-window");
        if (!raw) return null;
        try {
            const win = JSON.parse(raw);
            return typeof win?.id === "number" ? win.id : null;
        } catch (_) {
            return null;
        }
    }

    public focusWindowById(id: number) {
        GLib.spawn_command_line_async(`niri msg action focus-window --id ${id}`);
    }

    /**
     * Re-focus a window after a layer-shell surface released its exclusive
     * keyboard grab. Depending on compositor/GTK commit timing, closing such a
     * surface can leave no window focused, which makes the app in front look
     * unfocused. This only acts when nothing is focused, so it never steals
     * focus from a window the user just opened.
     */
    public restoreFocusIfLost(windowId: number | null, delayMs = 80, shouldRestore?: () => boolean) {
        if (windowId == null) return;
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, delayMs, () => {
            if ((!shouldRestore || shouldRestore()) && this.getFocusedWindowId() == null) {
                this.focusWindowById(windowId);
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    /**
     * Switch the workspace on a specific output without moving the cursor.
     *
     * `niri msg action focus-monitor` always warps the cursor to the output
     * center, and `focus-workspace-*` acts on the focused output. The
     * ext-workspace protocol (via AstalWorkspace) activates a workspace on a
     * given output without any cursor warp, which is what the pill needs.
     */
    public focusWorkspaceUp(connector?: string) {
        if (connector) {
            if (this.switchWorkspaceOnOutput(connector, "up")) return;
            // No previous workspace on this output: fall back to niri's action
            // (which can create one) only if this output is already focused,
            // so we never switch a different monitor.
            if (this.isOutputFocused(connector)) {
                GLib.spawn_command_line_async("niri msg action focus-workspace-up");
            }
            return;
        }
        GLib.spawn_command_line_async("niri msg action focus-workspace-up");
    }

    public focusWorkspaceDown(connector?: string) {
        if (connector) {
            if (this.switchWorkspaceOnOutput(connector, "down")) return;
            if (this.isOutputFocused(connector)) {
                GLib.spawn_command_line_async("niri msg action focus-workspace-down");
            }
            return;
        }
        GLib.spawn_command_line_async("niri msg action focus-workspace-down");
    }

    /**
     * Name of the currently focused output (connector) from the live in-memory
     * Niri event stream — 0 ms latency, no synchronous subprocess spawn on hotkeys.
     */
    public getFocusedOutput(): string | null {
        const focusedWs = this.workspacesState.find((w) => w.is_focused);
        if (focusedWs?.output) return String(focusedWs.output);
        const focusedWin = Array.from(this.windowsState.values()).find((w) => w.is_focused);
        if (focusedWin && typeof focusedWin.workspace_id === "number") {
            const ws = this.workspacesState.find((w) => w.id === focusedWin.workspace_id);
            if (ws?.output) return String(ws.output);
        }
        return null;
    }

    private isOutputFocused(connector: string): boolean {
        const inMem = this.getFocusedOutput();
        if (inMem !== null) return inMem === connector;
        try {
            const raw = this.runCmd("niri msg -j focused-output");
            if (!raw) return false;
            return JSON.parse(raw)?.name === connector;
        } catch (_) {
            return false;
        }
    }

    private wlRegistry: any = null;
    private workspaceManager: any = null;

    private getWlRegistry(): any {
        if (!this.wlRegistry) {
            try {
                this.wlRegistry = AstalWl.get_default();
            } catch (e) {
                console.error("AstalWl unavailable:", e);
            }
        }
        return this.wlRegistry;
    }

    private getWorkspaceManager(): any {
        if (!this.workspaceManager) {
            try {
                this.workspaceManager = AstalWorkspace.WorkspaceManager.get_default();
            } catch (e) {
                console.error("AstalWorkspace unavailable:", e);
            }
        }
        return this.workspaceManager;
    }

    private switchWorkspaceOnOutput(connector: string, direction: "up" | "down"): boolean {
        try {
            const registry = this.getWlRegistry();
            const manager = this.getWorkspaceManager();
            if (!registry || !manager) return false;

            const output = registry.get_output_by_name(connector);
            if (!output) return false;

            const view = manager.for_output(output);
            const workspaces: any[] = [];
            for (const group of view.get_groups() || []) {
                for (const ws of group.get_workspaces() || []) {
                    if (!workspaces.includes(ws)) workspaces.push(ws);
                }
            }
            if (workspaces.length === 0) return false;

            // Niri names workspaces after their index ("1", "2", ...). Sort by
            // that number so "down" means the next higher workspace.
            const numeric = workspaces.every((ws) => !Number.isNaN(parseInt(ws.get_name(), 10)));
            if (numeric) {
                workspaces.sort((a, b) => parseInt(a.get_name(), 10) - parseInt(b.get_name(), 10));
            }

            const activePos = workspaces.findIndex(
                (ws) => (ws.get_state() & AstalWorkspace.WorkspaceState.ACTIVE) !== 0,
            );
            if (activePos < 0) return false;

            const targetPos = direction === "down" ? activePos + 1 : activePos - 1;
            if (targetPos < 0 || targetPos >= workspaces.length) return false;

            workspaces[targetPos].activate();
            return true;
        } catch (e) {
            console.error("Workspace switch failed:", e);
            return false;
        }
    }

    public moveColumnLeft(windowId?: number | null) {
        if (windowId) {
            this.runShell(`niri msg action focus-window --id ${windowId}; niri msg action move-column-left`);
        } else {
            GLib.spawn_command_line_async("niri msg action move-column-left");
        }
    }

    public moveColumnRight(windowId?: number | null) {
        if (windowId) {
            this.runShell(`niri msg action focus-window --id ${windowId}; niri msg action move-column-right`);
        } else {
            GLib.spawn_command_line_async("niri msg action move-column-right");
        }
    }

    public toggleOverview(windowId?: number | null) {
        if (windowId) {
            this.runShell(`niri msg action focus-window --id ${windowId}; niri msg action toggle-overview`);
        } else {
            GLib.spawn_command_line_async("niri msg action toggle-overview");
        }
    }

    public toggleFloating(windowId?: number | null) {
        if (windowId) {
            this.runShell(`niri msg action focus-window --id ${windowId}; niri msg action toggle-window-floating`);
        } else {
            GLib.spawn_command_line_async("niri msg action toggle-window-floating");
        }
    }

    public closeWindow(windowId?: number | null) {
        if (windowId) {
            GLib.spawn_command_line_async(`niri msg action close-window --id ${windowId}`);
        } else {
            GLib.spawn_command_line_async("niri msg action close-window");
        }
    }
}

export const niri = new NiriService();
