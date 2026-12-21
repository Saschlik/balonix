export interface ExtractedBaloReply {
    title: string;
    fullStage: string;
    latencyLabel: string;
    body: string;
}

export interface PangoPalette {
    accent: string;
    fg: string;
    codeBg: string;
}

export function extractBaloTelemetryAndBody(
    rawText: string,
    rawStageName?: string,
    rawLatencyMs?: number,
): ExtractedBaloReply {
    let body = (rawText || "").trim();
    let matchedStage = "";
    let matchedMs = "";

    const telemetryMatch = body.match(/^\[([^\]•\n]+?)\s*•\s*([0-9.]+)\s*ms\]\s*\n?/);
    if (telemetryMatch) {
        matchedStage = (telemetryMatch[1] || "").trim();
        matchedMs = (telemetryMatch[2] || "").trim();
        body = body.slice(telemetryMatch[0].length).trim();
    }

    const parsedMs =
        typeof rawLatencyMs === "number" && rawLatencyMs > 0
            ? rawLatencyMs
            : (matchedMs ? parseFloat(matchedMs) : 0);

    const latencyLabel =
        !Number.isFinite(parsedMs) || parsedMs <= 0
            ? ""
            : (parsedMs < 1000 ? `${Math.round(parsedMs)} ms` : `${(parsedMs / 1000).toFixed(1)} s`);

    const fullStage = (rawStageName || matchedStage || "Antwort").trim();
    let title = fullStage
        .replace(/^Stufe\s+\d+:\s*/i, "")
        .replace(/^LLM\s+Semantic\s+Tool-Call\s*(?:->|→)\s*/i, "")
        .trim();
    if (!title) title = "Antwort";

    return {
        title,
        fullStage,
        latencyLabel,
        body,
    };
}

export function markdownToPangoWithPalette(md: string, palette: PangoPalette): string {
    if (!md) return "";

    const { accent, fg, codeBg } = palette;

    // 1. Normalize line endings & escape XML
    let text = md.replace(/\r\n/g, "\n");
    text = text
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;");

    // 2. Multiline code blocks ```...``` (Pango hex colors ONLY, no rgba)
    text = text.replace(/```(?:[a-zA-Z0-9_-]+)?\n([\s\S]*?)```/g, (_m, code) => {
        return `\n<tt><span background="${codeBg}" foreground="${fg}">\n${code.trim()}\n</span></tt>\n`;
    });

    // 3. Inline code `code` (Pango hex colors ONLY, no rgba)
    text = text.replace(/`([^`\n]+)`/g, (_m, code) => {
        return `<tt><span background="${codeBg}" foreground="${accent}"> ${code} </span></tt>`;
    });

    // 4. Bold: **text**
    text = text.replace(/\*\*([^*\n]+)\*\*/g, "<b>$1</b>");

    // 5. Italic: *text* (excluding bullet lists)
    text = text.replace(/(^|[^\*])\*([^\*\n]+)\*([^\*]|$)/g, "$1<i>$2</i>$3");

    // 6. Headers
    text = text.replace(/^### (.*$)/gim, `<span font_weight="bold" font_size="medium" foreground="${accent}">$1</span>`);
    text = text.replace(/^## (.*$)/gim, `<span font_weight="bold" font_size="large" foreground="${accent}">$1</span>`);
    text = text.replace(/^# (.*$)/gim, `<span font_weight="bold" font_size="x-large" foreground="${accent}">$1</span>`);

    // 7. Numbered & bullet lists: "1. item", "- item", "* item"
    text = text.replace(/^(\d+)\.\s+(.*$)/gim, `  <span foreground="${accent}" font_weight="bold">$1.</span> $2`);
    text = text.replace(/^[\*\-]\s+(.*$)/gim, `  <span foreground="${accent}">•</span> $1`);

    // 8. Collapse excessive blank lines between bullet items
    text = text.replace(/\n{2,}(\s*<span foreground="[^"]+">•<\/span>)/g, "\n$1");

    return text;
}

export function cleanFolderPathWithHome(
    art: { folder_path?: string; path?: string },
    home: string,
): string {
    if (art.folder_path) return art.folder_path;
    if (art.path) {
        const p = home && art.path.startsWith(home) ? "~" + art.path.slice(home.length) : art.path;
        const lastSlash = p.lastIndexOf("/");
        if (lastSlash > 0) {
            return p.substring(0, lastSlash);
        }
        return p;
    }
    return "~";
}

export function getMediaIcon(mediaType: string): string {
    const mt = (mediaType || "").toLowerCase();
    if (mt === "audio") return "󰎆";
    if (mt === "pdf") return "󰈙";
    if (mt === "image" || mt === "photo") return "󰋩";
    if (mt === "video") return "󰕧";
    if (mt === "code") return "󰅩";
    return "󰈔";
}

export function getOpenLabel(mediaType: string): string {
    const mt = (mediaType || "").toLowerCase();
    if (mt === "audio") return "󰐊 Anhören";
    if (mt === "video") return "󰐊 Video";
    if (mt === "image") return "Ansehen";
    if (mt === "code") return "Editor";
    return "Öffnen";
}
