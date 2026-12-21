//! Layer 4: Cognitive Scheduler, 4-Stage Routing Cascade & NCM Slot
//!
//! - Eliminates manual `Tab` mode-switching by intelligently routing every Omni-Bar input
//!   through a 4-stage cascade:
//!     * Stage 0 (< 0.2 ms): Deterministic Rust Reflex (Undo, Math, Direct Toggles)
//!     * Stage 1 (~8 ms): Semantic Talent & Perceptual Search Vector Match + Learned A/B Weights
//!     * Stage 2 (~40 ms): `ConceptPlanner` Trait (Multi-Step DAG / Bundled Declarative Mutation)
//!     * Stage 3 (On-Demand): Deep Reasoning LLM (Local or Home-Server LAN Offload -> Finish-to-Standby)
//! - Interactive A/B Disambiguation (`ab_choices`): Offers 1-click / `1`/`2` keyboard selection
//!   on ambiguous inputs and learns the user's phrasing preference permanently.

pub mod decision_pipeline;
pub mod dispatch;
pub mod encyclopedia;
pub mod helpers;
pub mod prompts;
pub mod react_loop;
pub mod route;
mod route_ab;
mod route_llm;
pub mod route_semantic;
mod route_stage0;
pub mod structured_tools;
pub mod tool_loop;
pub mod types;

pub use types::*;

pub struct CognitiveScheduler;

impl CognitiveScheduler {
    #[inline]
    pub fn route_and_execute(
        home_dir: &str,
        raw_query: &str,
        live_typing_only: bool,
    ) -> HarnessRouteResponse {
        route::route_and_execute(home_dir, raw_query, live_typing_only)
    }

    #[inline]
    pub fn parse_action_tags(response: &str) -> Vec<(String, String)> {
        helpers::parse_action_tags(response)
    }

    #[inline]
    pub fn is_readonly_tool(action_cmd: &str) -> bool {
        helpers::is_readonly_tool(action_cmd)
    }

    #[inline]
    pub fn is_multi_talent_compound(q_lower: &str) -> bool {
        helpers::is_multi_talent_compound(q_lower)
    }

    #[inline]
    pub fn parse_arrange_window_apps(query: &str) -> Option<(String, String)> {
        helpers::parse_arrange_window_apps(query)
    }

    #[inline]
    pub fn phrase_telemetry_report(home_dir: &str, raw_report: &str, user_query: &str) -> String {
        helpers::phrase_telemetry_report(home_dir, raw_report, user_query)
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn finalize_response(
        t0: std::time::Instant,
        stage: u8,
        stage_name: &str,
        show_telemetry: bool,
        resp_type: &str,
        reply: String,
        artifacts: Vec<serde_json::Value>,
        ab_choices: Vec<AbChoiceOption>,
        bundled_tx: Option<crate::harness::layer6_talents::BundledTransactionDiff>,
        pain_chip: Option<String>,
        can_undo: bool,
        focused_app_id: Option<String>,
    ) -> HarnessRouteResponse {
        helpers::finalize_response(
            t0,
            stage,
            stage_name,
            show_telemetry,
            resp_type,
            reply,
            artifacts,
            ab_choices,
            bundled_tx,
            pain_chip,
            can_undo,
            focused_app_id,
        )
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn dispatch_llm_tool_call(
        t0: std::time::Instant,
        home_dir: &str,
        raw_query: &str,
        action_cmd: &str,
        clean_explanation: &str,
        focused: Option<&crate::harness::layer3_perception::FocusedWindowContext>,
        show_telemetry: bool,
        has_undo: bool,
        focused_app_id: Option<String>,
        fallback_search_hits: Vec<serde_json::Value>,
        allow_llm_phrasing: bool,
    ) -> HarnessRouteResponse {
        dispatch::dispatch_llm_tool_call(
            t0,
            home_dir,
            raw_query,
            action_cmd,
            clean_explanation,
            focused,
            show_telemetry,
            has_undo,
            focused_app_id,
            fallback_search_hits,
            allow_llm_phrasing,
        )
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn dispatch_multi_action(
        t0: std::time::Instant,
        home_dir: &str,
        query: &str,
        actions: &[(String, String)],
        focused: Option<&crate::harness::layer3_perception::FocusedWindowContext>,
        show_telemetry: bool,
        has_undo: bool,
        focused_app_id: Option<String>,
    ) -> HarnessRouteResponse {
        dispatch::dispatch_multi_action(
            t0,
            home_dir,
            query,
            actions,
            focused,
            show_telemetry,
            has_undo,
            focused_app_id,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_action_tags_handles_no_action() {
        assert!(CognitiveScheduler::parse_action_tags("Der Himmel ist blau.").is_empty());
    }

    #[test]
    fn parse_action_tags_handles_single_action() {
        let tags = CognitiveScheduler::parse_action_tags(
            "[ACTION:nightlight 3800] Ich habe das Bild wärmer gestellt.",
        );
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].0, "nightlight 3800");
        assert_eq!(tags[0].1, "Ich habe das Bild wärmer gestellt.");
    }

    #[test]
    fn parse_action_tags_handles_multiple_actions_in_order() {
        let tags = CognitiveScheduler::parse_action_tags(
            "[ACTION:brightness set 20] Helligkeit gesenkt. [ACTION:nightlight 3800] Und wärmer gemacht.",
        );
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0].0, "brightness set 20");
        assert_eq!(tags[1].0, "nightlight 3800");
        assert_eq!(tags[1].1, "Und wärmer gemacht.");
    }

    #[test]
    fn parse_action_tags_ignores_unclosed_tag() {
        assert!(CognitiveScheduler::parse_action_tags("[ACTION:nightlight 3800").is_empty());
    }

    #[test]
    fn parse_action_tags_skips_empty_command() {
        assert!(CognitiveScheduler::parse_action_tags("[ACTION:   ] Text").is_empty());
    }

    #[test]
    fn readonly_tool_detection() {
        assert!(CognitiveScheduler::is_readonly_tool("hardware display"));
        assert!(CognitiveScheduler::is_readonly_tool("search rechnung"));
        assert!(!CognitiveScheduler::is_readonly_tool("nightlight 3800"));
        assert!(!CognitiveScheduler::is_readonly_tool("install htop"));
    }
}
