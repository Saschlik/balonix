export interface RadialSliceItem {
    name: string;
    icon: string;
    desc?: string;
    action?: string;
    scheme?: string;
    scaleVal?: string;
    subItems?: RadialSliceItem[];
    getStatus?: () => string;
    /** Kennzeichnet aktive Toggles, Presets oder Systemzustände (erhält 3D-Shadow). */
    isActive?: () => boolean;
    /** Interne Navigation: springt auf diese Seite des aktuellen Rings. */
    page?: number;
}

export interface RadialCategory {
    name: string;
    icon: string;
    desc: string;
    items: RadialSliceItem[];
}

export interface RadialStateReaders {
    wifiStatus: () => string;
    wifiEnabled: () => boolean;
    bluetoothStatus: () => string;
    bluetoothEnabled: () => boolean;
    vpnActive: () => boolean;
    nightlightActive: () => boolean;
    nightlightTemp: () => number;
    caffeineActive: () => boolean;
    dndActive: () => boolean;
    themeMode: () => string;
    matugenScheme: () => string;
    monitorScale: () => number;
    monitorTransform: () => string;
    blurEnabled: () => boolean;
    shadowsEnabled: () => boolean;
    animEnabled: () => boolean;
    focusRingEnabled: () => boolean;
    audioOutDesc: () => string;
    audioInDesc: () => string;
    clickclickActive: () => boolean;
    clickclickPreset: () => string;
    clickclickMice: () => boolean;
    clickclickEvents: () => boolean;
    tabletMouseMode: () => boolean;
}

/** Aktionen, die das Menü offen lassen und ihren Status sofort neu einlesen. */
export const LIVE_REFRESH_ACTIONS = new Set([
    "toggle-wifi", "toggle-bluetooth", "toggle-vpn", "toggle-dnd",
    "toggle-nightlight", "toggle-idle",
    "theme-toggle", "theme-random", "theme-scheme",
    "niri-blur-toggle", "niri-shadows-toggle", "niri-anim-toggle", "niri-focus-toggle",
    "scale-up", "scale-down", "scale-set",
    "rotate-normal", "rotate-cw", "rotate-ccw", "rotate-180",
    "audio-switch", "mic-switch",
    "clickclick", "clickclick-set", "clickclick-mouse-toggle", "clickclick-events-toggle",
    "tablet-mode-toggle",
]);
