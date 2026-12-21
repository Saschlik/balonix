"""Balo KI — Persona, Talente, Wissensindex, MCP, Modelle."""

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import tokens as T
from i18n import tr
from widgets import Section, button, entry, info, select, switch

TALENTS = [
    ("search", "p.ai.talents.search"),
    ("niri", "p.ai.talents.niri"),
    ("execute", "p.ai.talents.execute"),
    ("declare", "p.ai.talents.declare"),
    ("mcp", "p.ai.talents.mcp"),
]


def _ai(s):
    return s.get("ai") or {}


def _persona(s):
    return _ai(s).get("persona") or {}


def _talents(s):
    return _persona(s).get("talents") or {}


def _stt(s):
    return _persona(s).get("stt") or {}


def _tts(s):
    return _persona(s).get("tts") or {}


def _tts_speed(s):
    v = float(_tts(s).get("speed") or 1.0)
    return f"{v:.1f}" if v == round(v, 1) else f"{v:.2f}"


def _undo_value(s):
    count = int(_ai(s).get("undoCount") or 0)
    last = str(_ai(s).get("lastUndoSummary") or "").strip()
    if count <= 0:
        return "0"
    return f"{count} · {last[:40]}" if last else str(count)


def build(window, status) -> Gtk.Widget:
    from window import PageCtx

    ai = _ai(status)
    persona = _persona(status)
    ctx = PageCtx(window, "ai")
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    models = [str(m.get("name")) for m in (ai.get("availableModels") or []) if m.get("name")]
    cur_model = str(persona.get("preferred_model") or "auto")
    model_options = [("auto", tr("common.auto"))] + [(m, m) for m in models]
    if cur_model and not any(opt[0] == cur_model for opt in model_options):
        model_options.append((cur_model, cur_model))

    persona_section = Section(
        "p.ai.persona.title",
        description="p.ai.persona.description",
        rows=[
            entry("agent-name", "p.ai.persona.name",
                  value=str(persona.get("agent_name") or "Balo"),
                  action="ai_set_persona_field",
                  args=lambda s, v: ("agent_name", v),
                  label="p.ai.persona.save",
                  icon="avatar-default-symbolic"),
            select("model", "p.ai.persona.model",
                   options=model_options,
                   value=lambda s: str(_persona(s).get("preferred_model") or "auto"),
                   action="ai_set_persona_field",
                   args=lambda s, v: ("preferred_model", v),
                   icon="application-x-executable-symbolic"),
            select("tone", "p.ai.persona.tone",
                   options=[
                       ("studio", "Studio"),
                       ("direct", "p.ai.persona.tone.direct"),
                       ("friendly", "p.ai.persona.tone.friendly"),
                       ("technical", "p.ai.persona.tone.technical"),
                   ],
                   value=lambda s: str(_persona(s).get("tone") or "studio"),
                   action="ai_set_persona_field",
                   args=lambda s, v: ("tone", v)),
            select("response-length", "p.ai.persona.length",
                   options=[
                       ("concise", "p.ai.persona.length.concise"),
                       ("balanced", "p.ai.persona.length.balanced"),
                       ("detailed", "p.ai.persona.length.detailed"),
                   ],
                   value=lambda s: str(_persona(s).get("response_length") or "balanced"),
                   action="ai_set_persona_field",
                   args=lambda s, v: ("response_length", v)),
            select("disclaimer-policy", "p.ai.persona.disclaimer",
                   options=[
                       ("always_preview", "p.ai.persona.disclaimer.preview"),
                       ("high_risk_only", "p.ai.persona.disclaimer.risk"),
                   ],
                   value=lambda s: str(_persona(s).get("disclaimer_policy") or "always_preview"),
                   action="ai_set_persona_field",
                   args=lambda s, v: ("disclaimer_policy", v)),
            entry("custom-instructions", "p.ai.persona.instructions",
                  placeholder="p.ai.persona.instructions.placeholder",
                  value=str(persona.get("custom_instructions") or ""),
                  action="ai_set_persona_field",
                  args=lambda s, v: ("custom_instructions", v),
                  label="p.ai.persona.save",
                  icon="document-edit-symbolic"),
            info("runtime", "p.ai.persona.runtime",
                 value=lambda s: tr("common.on") if bool(_ai(s).get("llamaRunning")) else tr("common.off")),
            info("harness", "p.ai.persona.harness",
                 value=lambda s: tr("common.on") if _ai(s).get("harnessActive") else tr("common.off")),
        ],
    )

    talent_rows = []
    for key, label in TALENTS:
        talent_rows.append(
            switch(
                f"talent-{key}",
                label,
                value=lambda s, k=key: bool(_talents(s).get(k, True)),
                action="ai_toggle_talent",
                args=lambda s, v, k=key: (k, "true" if v else "false"),
            )
        )
    talents = Section("p.ai.talents.title", description="p.ai.talents.description", rows=talent_rows)

    # ── Talent-Rezepte (talents.d): sichtbar machen, was Balo deterministisch kann ──
    recipe_rows = []
    for rec in (ai.get("recipeTalents") or [])[:16]:
        rec_id = str(rec.get("id") or "")
        title = str(rec.get("title") or rec_id)
        zone = str(rec.get("zone") or "").upper()
        badge = zone + (f" · {tr('p.ai.recipes.readonly')}" if rec.get("readOnly") else "")
        recipe_rows.append(
            info(f"recipe-{rec_id}", title, value=badge or "—", literal=True, mono=True)
        )
    if not recipe_rows:
        recipe_rows.append(info("recipe-none", "p.ai.recipes.none", value="—"))
    recipes = Section("p.ai.recipes.title", description="p.ai.recipes.description", rows=recipe_rows)

    # ── Wissensindex: jeder Ordner einzeln entfernbar ───────────────────────
    folder_rows = []
    for folder in (persona.get("indexed_folders") or [])[:10]:
        spec = button(f"folder-{folder}", str(folder),
                      label="p.ai.knowledge.remove.label",
                      action="ai_remove_index_folder",
                      args=lambda s, v, fp=folder: (fp,),
                      icon="folder-symbolic")
        spec["literal"] = True          # Pfad ist Klartext, kein Übersetzungsschlüssel
        folder_rows.append(spec)
    folder_rows.append(
        entry("index-add", "p.ai.knowledge.add",
              placeholder="p.ai.knowledge.add.placeholder",
              action="ai_add_index_folder",
              label="p.ai.knowledge.add.label",
              icon="folder-new-symbolic")
    )
    folder_rows.append(
        button("reindex", "p.ai.knowledge.reindex",
               label="p.ai.knowledge.reindex.label",
               action="ai_reindex_now",
               icon="view-refresh-symbolic")
    )
    knowledge = Section("p.ai.knowledge.title",
                        description="p.ai.knowledge.description",
                        rows=folder_rows)

    # ── MCP: entfernbar + hinzufügbar (URL oder Befehl) ─────────────────────
    mcp_rows = []
    for server in (ai.get("mcpServers") or [])[:6]:
        sid = str(server.get("id") or "")
        mcp_rows.append(
            switch(
                f"mcp-{sid}",
                str(server.get("name") or sid),
                description=str(server.get("description") or "")[:90],
                value=lambda s, i=sid: _mcp_enabled(s, i),
                action="mcp_toggle_server",
                args=lambda s, v, i=sid: (i, "true" if v else "false"),
                secondary_icon="user-trash-symbolic",
                secondary_action="mcp_remove_server",
                secondary_args=lambda s, v, i=sid: (i,),
                secondary_tooltip=tr("p.ai.mcp.remove.label"),
                secondary_style="destructive-action",
                literal=True,
            )
        )
    if not mcp_rows:
        mcp_rows.append(info("mcp-none", "p.ai.mcp.none", value="—"))
    # Ein Feld für beides: `https://…` wird ein HTTP-Server, alles andere ein
    # Kommando (stdio). Erspart ein Formular mit acht Feldern, ohne Funktion zu
    # verlieren — die Kennung wird aus dem Ziel abgeleitet.
    mcp_rows.append(
        entry("mcp-add", "p.ai.mcp.add",
              placeholder="p.ai.mcp.add.placeholder",
              action="mcp_add_server",
              args=lambda s, v: _mcp_args(v),
              label="p.ai.mcp.add.label",
              icon="list-add-symbolic")
    )
    mcp = Section("p.ai.mcp.title", description="p.ai.mcp.description", rows=mcp_rows)

    model_rows = [
        info("model-count", "p.ai.models.count",
             value=lambda s: str(len(_ai(s).get("availableModels") or [])), mono=True),
        info("model-size", "p.ai.models.size",
             value=lambda s: f"{sum(float(m.get('size_gb') or 0) for m in (_ai(s).get('availableModels') or [])):.1f} GB",
             mono=True),
    ]
    for m_idx, m_info in enumerate((ai.get("availableModels") or [])[:12]):
        m_name = str(m_info.get("name") or f"Model {m_idx + 1}")
        m_gb = f"{float(m_info.get('size_gb') or 0):.2f} GB"
        model_rows.append(
            info(f"gguf-{m_idx}", m_name, value=m_gb, mono=True, literal=True,
                 icon="application-x-executable-symbolic")
        )
    model_section = Section(
        "p.ai.models.title",
        rows=model_rows,
    )

    stt_section = Section(
        "p.ai.stt.title",
        description="p.ai.stt.description",
        rows=[
            switch("stt-enable", "p.ai.stt.enable",
                   value=lambda s: bool(_stt(s).get("enabled", True)),
                   action="ai_set_stt_field",
                   args=lambda s, v: ("enabled", "true" if v else "false"),
                   icon="audio-input-microphone-symbolic"),
            select("stt-model", "p.ai.stt.model",
                   options=[
                       ("small", "Whisper Small (466 MB, DE + EN Empfohlen)"),
                       ("base", "Whisper Base (142 MB, Kompakt)"),
                       ("tiny", "Whisper Tiny (75 MB, Ultraschnell DE + EN)"),
                       ("large-v3-turbo-q5_0", "Whisper Large-v3 Turbo (574 MB, Höchste Präzision)"),
                   ],
                   enabled=lambda s: bool(_stt(s).get("enabled", True)),
                   value=lambda s: str(_stt(s).get("model") or "small"),
                   action="ai_set_stt_field",
                   args=lambda s, v: ("model", v),
                   icon="application-x-executable-symbolic"),
            select("stt-lang", "p.ai.stt.lang",
                   options=[
                       ("auto", "Automatisch erkennen (DE / EN)"),
                       ("de", "Deutsch (DE)"),
                       ("en", "Englisch (EN)"),
                   ],
                   enabled=lambda s: bool(_stt(s).get("enabled", True)),
                   value=lambda s: str(_stt(s).get("language") or "auto"),
                   action="ai_set_stt_field",
                   args=lambda s, v: ("language", v),
                   icon="preferences-desktop-locale-symbolic"),
            switch("stt-auto-pause", "p.ai.stt.auto_pause",
                   enabled=lambda s: bool(_stt(s).get("enabled", True)),
                   value=lambda s: bool(_stt(s).get("auto_pause_media", True)),
                   action="ai_set_stt_field",
                   args=lambda s, v: ("auto_pause_media", "true" if v else "false"),
                   icon="media-playback-pause-symbolic"),
            info("stt-keybind", "p.ai.stt.keybind",
                 value=lambda _s: tr("p.ai.stt.keybind.value")),
            info("stt-pill", "p.ai.stt.pill",
                 value=lambda _s: tr("p.ai.stt.pill.value")),
        ],
    )

    tts_section = Section(
        "p.ai.tts.title",
        description="p.ai.tts.description",
        rows=[
            switch("tts-enable", "p.ai.tts.enable",
                   value=lambda s: bool(_tts(s).get("enabled", True)),
                   action="ai_set_tts_field",
                   args=lambda s, v: ("enabled", "true" if v else "false"),
                   icon="audio-speakers-symbolic"),
            select("tts-voice", "p.ai.tts.voice",
                   options=[
                       ("de_DE-thorsten-medium", "Thorsten Medium (DE · Empfohlen, ~63 MB)"),
                       ("de_DE-thorsten-high", "Thorsten High (DE · Studio, ~115 MB)"),
                       ("de_DE-eva_k-x_low", "Eva K (DE · Kompakt, ~18 MB)"),
                       ("en_US-amy-medium", "Amy Medium (EN · US, ~63 MB)"),
                   ],
                   enabled=lambda s: bool(_tts(s).get("enabled", True)),
                   value=lambda s: str(_tts(s).get("voice") or "de_DE-thorsten-medium"),
                   action="ai_set_tts_field",
                   args=lambda s, v: ("voice", v),
                   icon="preferences-desktop-locale-symbolic"),
            select("tts-speed", "p.ai.tts.speed",
                   options=[
                       ("0.85", "p.ai.tts.speed.slow"),
                       ("1.0", "p.ai.tts.speed.normal"),
                       ("1.15", "p.ai.tts.speed.brisk"),
                       ("1.3", "p.ai.tts.speed.fast"),
                   ],
                   enabled=lambda s: bool(_tts(s).get("enabled", True)),
                   value=_tts_speed,
                   action="ai_set_tts_field",
                   args=lambda s, v: ("speed", v),
                   icon="media-playback-start-symbolic"),
            switch("tts-auto-voice", "p.ai.tts.auto_voice",
                   description="p.ai.tts.auto_voice.description",
                   enabled=lambda s: bool(_tts(s).get("enabled", True)),
                   value=lambda s: bool(_tts(s).get("auto_speak_on_voice", True)),
                   action="ai_set_tts_field",
                   args=lambda s, v: ("auto_speak_on_voice", "true" if v else "false"),
                   icon="audio-input-microphone-symbolic"),
            button("tts-test", "p.ai.tts.test",
                   label="p.ai.tts.test.label",
                   enabled=lambda s: bool(_tts(s).get("enabled", True)),
                   action="ai_tts_test",
                   icon="media-playback-start-symbolic"),
        ],
    )

    harness_section = Section(
        "p.ai.harness.title",
        description="p.ai.harness.description",
        rows=[
            switch("routing-telemetry", "p.ai.harness.telemetry",
                   description="p.ai.harness.telemetry.description",
                   value=lambda s: bool((_ai(s).get("harnessConfig") or {}).get("show_routing_telemetry", True)),
                   action="ai_set_harness_config",
                   args=lambda s, v: ("show_routing_telemetry", "true" if v else "false"),
                   icon="utilities-system-monitor-symbolic"),
            info("undo-stack", "p.ai.harness.undo_count",
                 value=_undo_value, mono=True),
            button("undo-last", "p.ai.harness.undo",
                   label="p.ai.harness.undo.label",
                   description="p.ai.harness.undo.description",
                   action="ai_undo_last",
                   enabled=lambda s: int(_ai(s).get("undoCount") or 0) > 0,
                   icon="edit-undo-symbolic"),
        ],
    )

    for section in (persona_section, harness_section, stt_section, tts_section, talents, recipes, knowledge, mcp, model_section):
        root.append(section.build(status, ctx))
    return root


def _mcp_args(value):
    """Argumente für `mcp_add_server(id, name, transport, cmd, url, desc, sandbox, net)`.

    Ein Feld statt acht: Enthält die Eingabe ein Schema, ist es ein HTTP-Server,
    sonst ein Kommando (stdio). Die Kennung entsteht aus dem Ziel — ohne Regex,
    nur Zeichen für Zeichen.
    """
    text = str(value).strip()
    is_url = "://" in text
    target = text.split("://", 1)[-1].split("/")[0] if is_url else text.split()[0]
    ident = "".join(ch if ch.isalnum() else "-" for ch in target.casefold()).strip("-") or "mcp"
    name = ident.replace("-", " ").strip().title() or ident
    if is_url:
        return (ident, name, "http", "", text, "", "true", "true")
    return (ident, name, "stdio", text, "", "", "true", "true")


def _mcp_enabled(status, server_id):
    for server in (_ai(status).get("mcpServers") or []):
        if str(server.get("id")) == str(server_id):
            return bool(server.get("enabled", True))
    return False
