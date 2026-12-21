import GLib from "gi://GLib";
import { getMatugenAccentColor, getMatugenColor } from "./ScrambleText";
import {
    extractBaloTelemetryAndBody,
    markdownToPangoWithPalette,
    cleanFolderPathWithHome,
    getMediaIcon,
    getOpenLabel,
} from "../lib/omniLogic";
import type { ExtractedBaloReply, PangoPalette } from "../lib/omniLogic";

export {
    extractBaloTelemetryAndBody,
    markdownToPangoWithPalette,
    cleanFolderPathWithHome,
    getMediaIcon,
    getOpenLabel,
};
export type { ExtractedBaloReply, PangoPalette };

export function markdownToPango(md: string): string {
    const accent = getMatugenAccentColor();
    const fg = getMatugenColor("window_fg_color", "#e6edf3");
    const codeBg = getMatugenColor("card_bg_color", getMatugenColor("window_bg_color", "#1e1e2e"));
    return markdownToPangoWithPalette(md, { accent, fg, codeBg });
}

export function cleanFolderPath(art: any): string {
    return cleanFolderPathWithHome(art || {}, GLib.get_home_dir());
}
