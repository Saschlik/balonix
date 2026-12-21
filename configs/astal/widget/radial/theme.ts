import GLib from "gi://GLib";
import { CONFIGS_DIR, MATUGEN_DIR } from "../../service/paths";
import { hexToRgb, rgbLuminance } from "../../lib/radialMath";
import type { MatugenTheme } from "../../lib/radialMath";

let cachedTheme: MatugenTheme | null = null;
let cachedThemeAtUs = 0;

export function invalidateThemeCache(): void {
    cachedTheme = null;
    cachedThemeAtUs = 0;
}

export function getMatugenTheme(): MatugenTheme {
    const nowUs = GLib.get_monotonic_time();
    if (cachedTheme && (nowUs - cachedThemeAtUs) < 350_000) {
        return cachedTheme;
    }

    const candidates = [
        `${MATUGEN_DIR}/astal-colors.json`,
        `${CONFIGS_DIR}/matugen/generated/astal-colors.json`,
    ];

    for (const path of candidates) {
        try {
            if (!GLib.file_test(path, GLib.FileTest.EXISTS)) continue;
            const [ok, bytes] = GLib.file_get_contents(path);
            if (!ok) continue;
            const data = JSON.parse(new TextDecoder().decode(bytes));
            const surface = hexToRgb(data.surface || "#141c23");
            const isDark = rgbLuminance(surface) < 0.5;
            cachedTheme = {
                primary: hexToRgb(data.primary || "#00a3eb"),
                onPrimary: hexToRgb(data.on_primary || "#ffffff"),
                primaryContainer: hexToRgb(data.primary_container || "#004f51"),
                onPrimaryContainer: hexToRgb(data.on_primary_container || "#9cf1f3"),
                tertiary: hexToRgb(data.tertiary || "#a1d0c7"),
                tertiaryContainer: hexToRgb(data.tertiary_container || "#204e48"),
                surface,
                onSurface: hexToRgb(data.on_surface || "#f6f9ff"),
                surfaceContainerLow: hexToRgb(data.surface_container_low || data.surface || "#1a2229"),
                surfaceContainer: hexToRgb(data.surface_container || data.surface_container_high || "#1f262d"),
                surfaceHigh: hexToRgb(data.surface_container_high || "#1f262d"),
                surfaceHighest: hexToRgb(data.surface_container_highest || "#293139"),
                surfaceBright: hexToRgb(data.surface_bright || "#373e46"),
                onSurfaceVariant: hexToRgb(data.on_surface_variant || "#adb6bf"),
                isDark,
            };
            cachedThemeAtUs = nowUs;
            return cachedTheme;
        } catch (_) {}
    }

    cachedTheme = {
        primary: hexToRgb("#00a3eb"),
        onPrimary: hexToRgb("#ffffff"),
        primaryContainer: hexToRgb("#004f51"),
        onPrimaryContainer: hexToRgb("#9cf1f3"),
        tertiary: hexToRgb("#a1d0c7"),
        tertiaryContainer: hexToRgb("#204e48"),
        surface: hexToRgb("#141c23"),
        onSurface: hexToRgb("#f6f9ff"),
        surfaceContainerLow: hexToRgb("#1a2229"),
        surfaceContainer: hexToRgb("#1d252c"),
        surfaceHigh: hexToRgb("#1f262d"),
        surfaceHighest: hexToRgb("#293139"),
        surfaceBright: hexToRgb("#373e46"),
        onSurfaceVariant: hexToRgb("#adb6bf"),
        isDark: true,
    };
    cachedThemeAtUs = nowUs;
    return cachedTheme;
}
