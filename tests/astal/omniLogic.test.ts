import test from "node:test";
import assert from "node:assert/strict";
import {
    extractBaloTelemetryAndBody,
    markdownToPangoWithPalette,
    cleanFolderPathWithHome,
    getMediaIcon,
    getOpenLabel,
} from "../../configs/astal/lib/omniLogic.ts";

const PALETTE = {
    accent: "#00a3eb",
    fg: "#e6edf3",
    codeBg: "#1e1e2e",
};

test("extractBaloTelemetryAndBody parses stage telemetry and formats ms/s labels", () => {
    const fast = extractBaloTelemetryAndBody("[Stufe 1: Fast • 12.4 ms]\nHallo Welt");
    assert.equal(fast.title, "Fast");
    assert.equal(fast.latencyLabel, "12 ms");
    assert.equal(fast.body, "Hallo Welt");

    const slow = extractBaloTelemetryAndBody(
        "LLM Reply",
        "Stufe 3: LLM Semantic Tool-Call → LaunchApp",
        1840,
    );
    assert.equal(slow.title, "LaunchApp");
    assert.equal(slow.latencyLabel, "1.8 s");
    assert.equal(slow.body, "LLM Reply");

    const plain = extractBaloTelemetryAndBody("Plain text");
    assert.equal(plain.title, "Antwort");
    assert.equal(plain.latencyLabel, "");
});

test("markdownToPangoWithPalette escapes XML and converts Markdown structures", () => {
    const out = markdownToPangoWithPalette(
        "# Überschrift\nText mit **fett**, *kursiv*, `code` & <tag>\n- Punkt 1\n1. Eins\n```nix\npkgs.ripgrep\n```",
        PALETTE,
    );
    assert.match(out, /&amp; &lt;tag&gt;/);
    assert.match(out, /<b>fett<\/b>/);
    assert.match(out, /<i>kursiv<\/i>/);
    assert.match(out, /<tt><span background="#1e1e2e" foreground="#00a3eb"> code <\/span><\/tt>/);
    assert.match(out, /font_size="x-large"/);
    assert.match(out, /•<\/span> Punkt 1/);
    assert.match(out, /1\.<\/span> Eins/);
    assert.match(out, /pkgs\.ripgrep/);
});

test("cleanFolderPathWithHome shortens home directory and resolves folder parent", () => {
    const home = "/home/tester";
    assert.equal(cleanFolderPathWithHome({ folder_path: "~/Dokumente" }, home), "~/Dokumente");
    assert.equal(cleanFolderPathWithHome({ path: "/home/tester/Projekte/logo.svg" }, home), "~/Projekte");
    assert.equal(cleanFolderPathWithHome({}, home), "~");
});

test("getMediaIcon and getOpenLabel map known media types", () => {
    assert.equal(getMediaIcon("audio"), "󰎆");
    assert.equal(getMediaIcon("pdf"), "󰈙");
    assert.equal(getMediaIcon("unknown"), "󰈔");

    assert.equal(getOpenLabel("audio"), "󰐊 Anhören");
    assert.equal(getOpenLabel("code"), "Editor");
    assert.equal(getOpenLabel("other"), "Öffnen");
});
