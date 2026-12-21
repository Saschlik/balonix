//! Declarative NixOS & KDL Mutation Engine (Talent: declarative_os)

use super::{BundledTransactionDiff, FileMutationSpec};
use crate::harness::layer3_perception::FocusedWindowContext;
use crate::harness::layer5_safety::{SafetyCage, SafetyZone, UndoTransaction, ZeroCostUndoManager};
use std::fs;
use std::path::{Path, PathBuf};

/// Resolve the canonical single Nix packages file for user-installed apps.
pub fn resolve_user_packages_file(home_dir: &str, repo_root: &Path) -> (PathBuf, String) {
    let personal_root = std::env::var("BALONIX_PERSONAL_REPO")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.join("settings").is_dir())
        .unwrap_or_else(|| Path::new(home_dir).join("balonix-personal"));

    let candidates: Vec<(PathBuf, &str)> = vec![
        (
            personal_root.join("settings/modules/06-apps/02-packages.nix"),
            "settings/modules/06-apps/02-packages.nix",
        ),
        (
            personal_root.join("settings/personal.nix"),
            "settings/personal.nix",
        ),
        (
            repo_root.join("settings/modules/06-apps/02-packages.nix"),
            "settings/modules/06-apps/02-packages.nix",
        ),
        (
            repo_root.join("settings/personal.nix"),
            "settings/personal.nix",
        ),
        (
            repo_root.join("system/llm-agent/installed-packages.nix"),
            "system/llm-agent/installed-packages.nix",
        ),
    ];

    for (path, label) in candidates {
        if path.exists() {
            return (path, label.to_string());
        }
    }

    (
        repo_root.join("system/llm-agent/installed-packages.nix"),
        "system/llm-agent/installed-packages.nix".to_string(),
    )
}

/// Prepare an Atomic Bundled Declarative Transaction (`DeclarativeOsTalent`, Zone Yellow).
/// Supports combining multiple changes (e.g. Package Install + Niri Window Rule) into ONE card
/// with collapsed diffs by default (TL;DR).
pub fn prepare_bundled_declarative_transaction(
    home_dir: &str,
    query: &str,
    focused: Option<&FocusedWindowContext>,
) -> Result<BundledTransactionDiff, String> {
    let q = query.to_lowercase();
    let mut mutations = Vec::new();
    let mut tldr_items = Vec::new();

    let repo_root = crate::harness::resolve_balonix_root(home_dir);

    // Check for package install / uninstall intent
    let is_uninstall = q.contains("deinstalliere")
        || q.contains("uninstall")
        || q.contains("entferne paket")
        || q.contains("lösche paket");
    let is_install = !is_uninstall && (q.contains("installiere") || q.contains("install "));

    if is_install || is_uninstall {
        if let Some(pkg) = extract_package_target(&q) {
            let (pkg_file, pkg_label) = resolve_user_packages_file(home_dir, &repo_root);
            if pkg_file.exists() {
                let current = fs::read_to_string(&pkg_file).map_err(|e| e.to_string())?;
                let (new_content, diff_preview, desc) =
                    mutate_packages_file(&current, &pkg_label, &pkg, !is_uninstall)?;
                let ast_check = SafetyCage::validate_nix_syntax(&pkg_label, &new_content);
                tldr_items.push(desc.clone());
                mutations.push(FileMutationSpec {
                    file_path: pkg_file.to_string_lossy().to_string(),
                    description: desc,
                    diff_preview,
                    new_content,
                    ast_check,
                    collapsed_by_default: true,
                });
            }
        }
    }

    // Check if query ALSO (or standalone) requests a Niri window rule
    if q.contains("fensterregel")
        || q.contains("window-rule")
        || q.contains("window rule")
        || (q.contains("immer auf monitor") || q.contains("immer mit") && q.contains("breite"))
    {
        let target_app = extract_package_target(&q)
            .or_else(|| focused.map(|f| f.app_id.clone()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "focused-app".to_string());

        let kdl_file = repo_root.join("configs/niri/source/window-rules.kdl");
        if kdl_file.exists() {
            let current = fs::read_to_string(&kdl_file).map_err(|e| e.to_string())?;
            let prop = if q.contains("80") {
                "0.8"
            } else if q.contains("50") || q.contains("halb") {
                "0.5"
            } else {
                "0.75"
            };
            let snippet = format!(
                "\nwindow-rule {{\n    match app-id=\"{}\"\n    default-column-width {{ proportion {}; }}\n}}\n",
                target_app.replace('"', ""),
                prop
            );
            let new_content = format!("{}{}", current.trim_end(), snippet);
            let diff_preview = format!(
                "--- a/configs/niri/source/window-rules.kdl\n+++ b/configs/niri/source/window-rules.kdl\n@@ -end +end @@\n+window-rule {{\n+    match app-id=\"{}\"\n+    default-column-width {{ proportion {}; }}\n+}}",
                target_app, prop
            );
            let desc = format!(
                "Niri Fensterregel für »{}« (Spaltenbreite {})",
                target_app, prop
            );
            let ast_check = SafetyCage::validate_kdl_syntax(
                "configs/niri/source/window-rules.kdl",
                &new_content,
            );
            tldr_items.push(desc.clone());
            mutations.push(FileMutationSpec {
                file_path: kdl_file.to_string_lossy().to_string(),
                description: desc,
                diff_preview,
                new_content,
                ast_check,
                collapsed_by_default: true,
            });
        }
    }

    if mutations.is_empty() {
        return Err("Keine deklarative Datei-Mutation erkannt.".to_string());
    }

    let all_valid = mutations.iter().all(|m| m.ast_check.valid);
    let combined_diff = mutations
        .iter()
        .map(|m| format!("# {}\n{}", m.description, m.diff_preview))
        .collect::<Vec<_>>()
        .join("\n\n");

    let tldr_summary = if mutations.len() == 1 {
        tldr_items[0].clone()
    } else {
        format!(
            "Gebündelte Transaktion ({} Änderungen): {}",
            mutations.len(),
            tldr_items.join(" + ")
        )
    };

    Ok(BundledTransactionDiff {
        transaction_title: "Deklarative System-Änderung (TL;DR Vorschau)".to_string(),
        tldr_summary,
        safety_zone: SafetyZone::YellowBundledDiff,
        disclaimer_text: "Diese Änderung modifiziert deklarierte Systemdateien. Vor dem Schreiben erstellt der Safety Cage automatisch einen 0-Byte Btrfs-Undo-Punkt (Strg+Z). Diffs sind für schnelle Übersicht eingeklappt.".to_string(),
        valid: all_valid,
        mutations,
        combined_diff,
    })
}

/// Atomically apply a `BundledTransactionDiff`, creating a Zero-Cost Undo snapshot first!
pub fn apply_bundled_transaction_with_tx(
    home_dir: &str,
    bundle: &BundledTransactionDiff,
) -> Result<(String, UndoTransaction), String> {
    if !bundle.valid {
        return Err(
            "Transaktion wurde vom Rust AST-Safety-Cage wegen Syntaxfehlern blockiert.".to_string(),
        );
    }

    for m in &bundle.mutations {
        if !SafetyCage::is_allowed_declarative_mutation_target(home_dir, &m.file_path) {
            return Err(format!(
                "Sicherheitsverstoß: Pfad '{}' liegt außerhalb der erlaubten deklarativen Konfigurationspfade oder in Zone Schwarz (Level 0/1).",
                m.file_path
            ));
        }
        let target_path = Path::new(&m.file_path);
        if target_path.is_symlink() {
            return Err(format!(
                "Sicherheitsverstoß: Mutationsziel '{}' ist ein symbolischer Link.",
                m.file_path
            ));
        }
        if m.file_path.ends_with(".nix") {
            let diag = SafetyCage::validate_nix_syntax(&m.file_path, &m.new_content);
            if !diag.valid {
                return Err(format!(
                    "Sicherheitsverstoß: Syntaxfehler in '{}': {}",
                    m.file_path,
                    diag.transparent_error.unwrap_or_default()
                ));
            }
        } else if m.file_path.ends_with(".kdl") {
            let diag = SafetyCage::validate_kdl_syntax(&m.file_path, &m.new_content);
            if !diag.valid {
                return Err(format!(
                    "Sicherheitsverstoß: Syntaxfehler in '{}': {}",
                    m.file_path,
                    diag.transparent_error.unwrap_or_default()
                ));
            }
        }
    }

    let target_paths: Vec<PathBuf> = bundle
        .mutations
        .iter()
        .map(|m| PathBuf::from(&m.file_path))
        .collect();

    let undo_mgr = ZeroCostUndoManager::new(home_dir);
    let tx = undo_mgr.create_snapshot(&bundle.tldr_summary, &target_paths)?;

    for (idx, m) in bundle.mutations.iter().enumerate() {
        if let Err(e) = fs::write(&m.file_path, &m.new_content) {
            if idx > 0 {
                let _ = undo_mgr.undo_last();
            }
            return Err(format!(
                "Fehler beim Schreiben von '{}': {}. Transaktion vollständig zurückgerollt.",
                m.file_path, e
            ));
        }
    }

    let msg = format!(
        "{} angewendet (Undo-Punkt {} bereit via Strg+Z).",
        bundle.tldr_summary, tx.tx_id
    );
    Ok((msg, tx))
}

/// Atomically apply a `BundledTransactionDiff`, creating a Zero-Cost Undo snapshot first!
pub fn apply_bundled_transaction(
    home_dir: &str,
    bundle: &BundledTransactionDiff,
) -> Result<String, String> {
    apply_bundled_transaction_with_tx(home_dir, bundle).map(|(msg, _)| msg)
}

pub(crate) fn extract_package_target(q: &str) -> Option<String> {
    let stop_words = [
        "installiere",
        "install",
        "deinstalliere",
        "uninstall",
        "entferne",
        "lösche",
        "mir",
        "bitte",
        "das",
        "paket",
        "app",
        "programm",
        "und",
        "mit",
        "fensterregel",
    ];
    for token in q.split_whitespace() {
        let clean: String = token
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if clean.len() >= 2 && !stop_words.contains(&clean.as_str()) {
            return Some(clean);
        }
    }
    None
}

pub(crate) fn mutate_packages_file(
    current: &str,
    file_label: &str,
    pkg: &str,
    install: bool,
) -> Result<(String, String, String), String> {
    let mut lines: Vec<String> = current.lines().map(|l| l.to_string()).collect();
    if install {
        if lines.iter().any(|l| l.trim() == pkg) {
            return Err(format!("Paket »{}« ist bereits deklariert.", pkg));
        }
        let close_idx = lines
            .iter()
            .rposition(|l| l.contains("];"))
            .ok_or_else(|| format!("Konnte '];' in {} nicht finden.", file_label))?;
        lines.insert(close_idx, format!("    {}", pkg));
        let new_content = format!("{}\n", lines.join("\n"));
        let diff = format!(
            "--- a/{0}\n+++ b/{0}\n@@ -{1},2 +{1},3 @@\n+    {2}\n   ];",
            file_label, close_idx, pkg
        );
        Ok((
            new_content,
            diff,
            format!("Paket »{}« in {} aufnehmen", pkg, file_label),
        ))
    } else {
        let before_len = lines.len();
        lines.retain(|l| l.trim() != pkg);
        if lines.len() == before_len {
            return Err(format!(
                "Paket »{}« ist aktuell nicht in {} eingetragen.",
                pkg, file_label
            ));
        }
        let new_content = format!("{}\n", lines.join("\n"));
        let diff = format!(
            "--- a/{0}\n+++ b/{0}\n@@ -1,3 +1,2 @@\n-    {1}\n   ];",
            file_label, pkg
        );
        Ok((
            new_content,
            diff,
            format!("Paket »{}« aus {} entfernen", pkg, file_label),
        ))
    }
}

#[allow(dead_code)]
pub(crate) fn mutate_installed_packages(
    current: &str,
    pkg: &str,
    install: bool,
) -> Result<(String, String, String), String> {
    mutate_packages_file(
        current,
        "system/llm-agent/installed-packages.nix",
        pkg,
        install,
    )
}

#[derive(Debug, Clone, Copy)]
pub struct CapabilityRecipe {
    pub id: &'static str,
    pub nix_option: &'static str,
    pub label_de: &'static str,
    pub description_de: &'static str,
    pub aliases: &'static [&'static str],
}

pub const CAPABILITY_RECIPES: &[CapabilityRecipe] = &[
    CapabilityRecipe {
        id: "design",
        nix_option: "balonix.recipes.design.enable",
        label_de: "Design & Grafik-Workstation",
        description_de: "Vektor-, Bildbearbeitung & Farb-Tools (Inkscape, GIMP, Krita, Darktable).",
        aliases: &["design", "grafik", "gestaltung", "kreativ"],
    },
    CapabilityRecipe {
        id: "audio-studio",
        nix_option: "balonix.recipes.audioStudio.enable",
        label_de: "Audio-Studio & Produktion",
        description_de:
            "DAW, Echtzeit-Audio-Tuning & Plugins (Ardour, Carla, PipeWire-Low-Latency).",
        aliases: &["audio-studio", "audiostudio", "audio", "musik", "daw"],
    },
    CapabilityRecipe {
        id: "3d-animation",
        nix_option: "balonix.recipes.animation3d.enable",
        label_de: "3D-Animation & Rendering",
        description_de: "3D-Modelling, Rendering & GPU-Compute (Blender, CUDA/HIP-Unterstützung).",
        aliases: &["3d-animation", "animation3d", "3d", "blender", "animation"],
    },
    CapabilityRecipe {
        id: "video-production",
        nix_option: "balonix.recipes.videoProduction.enable",
        label_de: "Videoschnitt & Color Grading",
        description_de: "Videoschnitt, Transcoding & Codecs (Kdenlive, Shotcut, ffmpeg).",
        aliases: &[
            "video-production",
            "videoproduction",
            "video",
            "videoschnitt",
            "schnitt",
        ],
    },
    CapabilityRecipe {
        id: "streaming",
        nix_option: "balonix.recipes.streaming.enable",
        label_de: "Streaming & Broadcast-Workstation",
        description_de: "OBS Studio, Hardware-Encoder-Plugins & virtuelle Kamera.",
        aliases: &["streaming", "stream", "obs", "broadcast"],
    },
];

const DEFAULT_ACTIVE_RECIPES_TEMPLATE: &str = "\
# ── BalonixOS — Agent-Managed Active Capability Recipes ─────────────────\n\
# This file is managed by the agent — do not edit manually.\n\
{ config, pkgs, lib, ... }:\n\
\n\
{\n\
  # Currently active capability recipes\n\
}\n";

pub fn find_capability_recipe(query: &str) -> Option<&'static CapabilityRecipe> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    CAPABILITY_RECIPES.iter().find(|r| {
        r.id == q
            || r.aliases.iter().any(|a| *a == q)
            || q.contains(r.id)
            || r.aliases.iter().any(|a| q.contains(a))
    })
}

/// Listet alle 5 Workstation-Rezepte inkl. aktivem Status in `state/active-recipes.nix`.
pub fn list_capability_recipes(home_dir: &str) -> String {
    let repo_root = crate::harness::resolve_balonix_root(home_dir);
    let recipes_path = repo_root.join("state/active-recipes.nix");
    let current = fs::read_to_string(&recipes_path).unwrap_or_default();

    let mut lines =
        vec!["🧩 **BalonixOS Workstation-Rezepte (`system/llm-agent/recipes/`):**".to_string()];
    for r in CAPABILITY_RECIPES {
        let active = current
            .lines()
            .any(|l| l.trim_start().starts_with(r.nix_option) && l.contains("= true"));
        let badge = if active { "🟢 aktiv" } else { "⚪ inaktiv" };
        lines.push(format!(
            "- **{}** (`{}`) [{}] — {}",
            r.label_de, r.id, badge, r.description_de
        ));
    }
    lines.push(
        "\nAktivieren/Deaktivieren mit Vorschau: `recipe enable <name>` oder `recipe disable <name>`."
            .to_string(),
    );
    lines.join("\n")
}

/// Mutiert `state/active-recipes.nix` deterministisch für eine Rezept-Option.
pub fn mutate_active_recipes_nix(
    current: &str,
    nix_option: &str,
    enable: bool,
) -> Result<(String, String), String> {
    let base = if current.trim().is_empty() {
        DEFAULT_ACTIVE_RECIPES_TEMPLATE
    } else {
        current
    };
    let mut lines: Vec<String> = base.lines().map(|l| l.to_string()).collect();
    let target_line = format!("  {} = true;", nix_option);

    if enable {
        if lines
            .iter()
            .any(|l| l.trim_start().starts_with(nix_option) && l.contains("= true"))
        {
            return Err(format!("Rezept `{}` ist bereits aktiviert.", nix_option));
        }
        lines.retain(|l| !l.trim_start().starts_with(nix_option));
        let close_idx = lines.iter().rposition(|l| l.trim() == "}").ok_or_else(|| {
            "Konnte schließende '}' in active-recipes.nix nicht finden.".to_string()
        })?;
        lines.insert(close_idx, target_line.clone());
        let new_content = format!("{}\n", lines.join("\n"));
        let diff = format!(
            "--- a/state/active-recipes.nix\n+++ b/state/active-recipes.nix\n@@ -{},2 +{},3 @@\n+{}\n }}",
            close_idx, close_idx, target_line
        );
        Ok((new_content, diff))
    } else {
        let before = lines.len();
        lines.retain(|l| !l.trim_start().starts_with(nix_option));
        if lines.len() == before {
            return Err(format!(
                "Rezept `{}` ist aktuell nicht aktiviert.",
                nix_option
            ));
        }
        let new_content = format!("{}\n", lines.join("\n"));
        let diff = format!(
            "--- a/state/active-recipes.nix\n+++ b/state/active-recipes.nix\n@@ -1,4 +1,3 @@\n-{}\n }}",
            target_line
        );
        Ok((new_content, diff))
    }
}

/// Erstellt eine atomare Zone-Gelb-Transaktion zum Aktivieren/Deaktivieren eines Workstation-Rezepts.
pub fn prepare_recipe_transaction(
    home_dir: &str,
    recipe_query: &str,
    enable: bool,
) -> Result<BundledTransactionDiff, String> {
    let recipe = find_capability_recipe(recipe_query).ok_or_else(|| {
        format!(
            "Unbekanntes Workstation-Rezept »{}«. Verfügbar: design, audio-studio, 3d-animation, video-production, streaming.",
            recipe_query
        )
    })?;

    let repo_root = crate::harness::resolve_balonix_root(home_dir);
    let recipes_file = repo_root.join("state/active-recipes.nix");
    if !recipes_file.exists() {
        if let Some(parent) = recipes_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&recipes_file, DEFAULT_ACTIVE_RECIPES_TEMPLATE);
    }

    let current = fs::read_to_string(&recipes_file).map_err(|e| e.to_string())?;
    let (new_content, diff_preview) =
        mutate_active_recipes_nix(&current, recipe.nix_option, enable)?;
    let ast_check = SafetyCage::validate_nix_syntax("state/active-recipes.nix", &new_content);
    let verb = if enable { "aktivieren" } else { "deaktivieren" };
    let desc = format!(
        "Workstation-Rezept »{}« ({}) {}",
        recipe.label_de, recipe.id, verb
    );

    let mutation = FileMutationSpec {
        file_path: recipes_file.to_string_lossy().to_string(),
        description: desc.clone(),
        diff_preview: diff_preview.clone(),
        new_content,
        ast_check,
        collapsed_by_default: true,
    };
    let valid = mutation.ast_check.valid;
    let combined_diff = format!("# {}\n{}", desc, diff_preview);

    Ok(BundledTransactionDiff {
        transaction_title: "Deklaratives Workstation-Rezept (TL;DR Vorschau)".to_string(),
        tldr_summary: desc,
        safety_zone: SafetyZone::YellowBundledDiff,
        disclaimer_text: "Diese Änderung schaltet ein kuratiertes BalonixOS-Workstation-Rezept in `state/active-recipes.nix`. Vor dem Schreiben wird ein 0-Byte Btrfs-Undo-Punkt (Strg+Z) angelegt.".to_string(),
        valid,
        mutations: vec![mutation],
        combined_diff,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutate_active_recipes_enable_idempotent_and_disable() {
        let (enabled, diff_on) = mutate_active_recipes_nix(
            DEFAULT_ACTIVE_RECIPES_TEMPLATE,
            "balonix.recipes.design.enable",
            true,
        )
        .unwrap();
        assert!(enabled.contains("  balonix.recipes.design.enable = true;"));
        assert!(diff_on.contains("+  balonix.recipes.design.enable = true;"));
        assert!(SafetyCage::validate_nix_syntax("state/active-recipes.nix", &enabled).valid);

        // Enabling again must reject cleanly rather than duplicating
        assert!(
            mutate_active_recipes_nix(&enabled, "balonix.recipes.design.enable", true).is_err()
        );

        let (disabled, diff_off) =
            mutate_active_recipes_nix(&enabled, "balonix.recipes.design.enable", false).unwrap();
        assert!(!disabled.contains("balonix.recipes.design.enable"));
        assert!(diff_off.contains("-  balonix.recipes.design.enable = true;"));
        assert!(SafetyCage::validate_nix_syntax("state/active-recipes.nix", &disabled).valid);
    }
}
