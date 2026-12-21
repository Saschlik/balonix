export interface RGB {
    r: number;
    g: number;
    b: number;
}

export interface MatugenTheme {
    primary: RGB;
    onPrimary: RGB;
    primaryContainer: RGB;
    onPrimaryContainer: RGB;
    tertiary: RGB;
    tertiaryContainer: RGB;
    surface: RGB;
    onSurface: RGB;
    surfaceContainerLow: RGB;
    surfaceContainer: RGB;
    surfaceHigh: RGB;
    surfaceHighest: RGB;
    surfaceBright: RGB;
    onSurfaceVariant: RGB;
    isDark: boolean;
}

/** Designregel: maximal sechs Sektoren pro Ring. */
export const MAX_SLICES = 6;

export function clamp01(v: number): number {
    return Math.max(0, Math.min(1, v));
}

export function hexToRgb(hex: string): RGB {
    let clean = hex.replace("#", "").trim();
    if (clean.length === 3) {
        clean = clean.split("").map(c => c + c).join("");
    }
    if (!/^[0-9a-fA-F]{6}$/.test(clean)) {
        return { r: 0.5, g: 0.5, b: 0.5 };
    }
    const num = parseInt(clean, 16);
    if (Number.isNaN(num)) return { r: 0.5, g: 0.5, b: 0.5 };
    return {
        r: ((num >> 16) & 255) / 255,
        g: ((num >> 8) & 255) / 255,
        b: (num & 255) / 255,
    };
}

export function mixRgb(c1: RGB, c2: RGB, weight: number): RGB {
    const w = clamp01(weight);
    return {
        r: c1.r * (1 - w) + c2.r * w,
        g: c1.g * (1 - w) + c2.g * w,
        b: c1.b * (1 - w) + c2.b * w,
    };
}

export function rgbLuminance(c: RGB): number {
    return 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
}

export function bestContrastColor(bg: RGB, candidateA: RGB, candidateB: RGB): RGB {
    const bgLum = rgbLuminance(bg);
    const diffA = Math.abs(bgLum - rgbLuminance(candidateA));
    const diffB = Math.abs(bgLum - rgbLuminance(candidateB));
    return diffA >= diffB ? candidateA : candidateB;
}

export function pageCount(totalItems: number, maxSlices: number = MAX_SLICES): number {
    if (totalItems <= maxSlices) return 1;
    const perPage = Math.max(1, maxSlices - 1);
    return Math.ceil(totalItems / perPage);
}

export function paginateSlices<T>(
    items: T[],
    page: number,
    makeNav: (nextPage: number, totalPages: number) => T,
    maxSlices: number = MAX_SLICES,
): T[] {
    const pages = pageCount(items.length, maxSlices);
    if (pages <= 1) return items;
    const perPage = Math.max(1, maxSlices - 1);
    const p = Math.max(0, Math.min(page, pages - 1));
    const next = (p + 1) % pages;
    return items.slice(p * perPage, p * perPage + perPage).concat([makeNav(next, pages)]);
}

export function sliceIndexAt(dx: number, dy: number, count: number): number {
    const safeCount = Math.max(1, count);
    const sliceAngle = (2 * Math.PI) / safeCount;
    const rawAngle = Math.atan2(dy, dx);
    const normAngle = (rawAngle + (Math.PI / 2) + (2 * Math.PI)) % (2 * Math.PI);
    return Math.min(safeCount - 1, Math.floor(normAngle / sliceAngle));
}

/**
 * Bestimmt den Blütenblatt-Index, wenn Blatt 0 mittig auf 12 Uhr (-π/2)
 * steht (exakte Ausrichtung des BalonixOS-Logos) und im Uhrzeigersinn zählt.
 */
export function petalIndexAt(dx: number, dy: number, count: number): number {
    const safeCount = Math.max(1, count);
    const sliceAngle = (2 * Math.PI) / safeCount;
    const rawAngle = Math.atan2(dy, dx);
    const normAngle = (rawAngle + (Math.PI / 2) + (sliceAngle / 2) + (2 * Math.PI)) % (2 * Math.PI);
    return Math.min(safeCount - 1, Math.floor(normAngle / sliceAngle));
}
