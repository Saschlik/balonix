//! Layer 6: Direct Vector-Space OS Tools (Wayland/Niri, PipeWire, MPRIS)
//!
//! Pure structured intents (ADR-0014) matched in Stage 1 via `embeddinggemma-2`
//! cosine similarity — executing native `niri msg action`, `wpctl`, `pw-dump`,
//! `pw-metadata`, `playerctl`, and `hyprpicker` in ~2–10 ms without ever
//! starting `gemma-4-e2b` or consuming LLM VRAM.
//!
//! Anti-Cheat & Engineering Integrity (ADR-0015):
//! - Zero open-class phrase/typo wordlists; each tool has one concise functional
//!   description anchor embedded by the multilingual `embeddinggemma-2` model.
//! - 100 % generic OS code: dynamically resolves live PipeWire sinks/sources and
//!   Niri windows/monitors from IPC — never hardcodes user device names.
//! - Read-only inspection tools (`is_readonly = true`) are safe in questions and
//!   `ReadOnlyCognitive` mode; mutating actions require explicit `IntentKind::Action`
//!   without negation polarity.

mod exec;
mod specs;

pub use exec::execute_vector_os_action;
pub use specs::{
    anchors_all, find_spec, parse_vector_os_tool_call, VectorOsDomain, VectorOsSpec,
    VECTOR_OS_SPECS,
};

#[cfg(test)]
pub(crate) use exec::{
    format_niri_windows_summary, parse_niri_focused_window, parse_pw_dump_active_streams,
    parse_pw_dump_endpoints,
};

#[cfg(test)]
mod tests;
