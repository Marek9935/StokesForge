//! What the shell keeps of the Analysis menu (#700): the last method run of each
//! category, published in the `Context` on every frame for the surfaces that have
//! no state at hand (the right-click of the Object Manager). The menu itself is
//! drawn by `stokesforge_shared_pieces::analysis_menu` (the grid and the menu bar
//! both draw it).

use eframe::egui;

use stokesforge_app_state::analysis::{Category, Preset};
use stokesforge_app_state::state::AppState;
use stokesforge_shared_pieces::analysis_menu::category_preset;
use stokesforge_ui_memory::{Key, Slot};

/// Key of the last method run of a category (#724): private to this module.
struct LastPreset;
impl Key for LastPreset {
    type Value = Preset;
}

fn last_preset_id(category: Category) -> egui::Id {
    egui::Id::new(("stokesforge_analysis_last_preset", category))
}

/// Publishes, on every frame, the last method run of each category (taken
/// from the recent analyses, #249): the only channel shared by the menus,
/// the right-click of curves and that of the graph, which do not have the
/// state at hand.
pub(super) fn publish_last_presets(ctx: &egui::Context, state: &AppState) {
    for category in Category::ALL {
        Slot::<LastPreset>::set(
            ctx,
            last_preset_id(category),
            category_preset(state, category),
        );
    }
}

/// The same choice as [`category_preset`], read from what the shell published
/// (for a menu that has no state at hand).
pub(super) fn published_category_preset(ctx: &egui::Context, category: Category) -> Preset {
    Slot::<LastPreset>::get(ctx, last_preset_id(category))
        .unwrap_or_else(|| category.default_preset())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_analysis::ops::Operation;
    use stokesforge_app_state::analysis_recent::RecentAnalysis;

    /// Without history, the category opens its default; after an analysis
    /// run, it reopens that method, and the other categories keep their
    /// default.
    #[test]
    fn a_category_reopens_its_last_method() {
        let session = stokesforge_session::Session::spawn(
            stokesforge_core::Project::new("Recent").unwrap(),
            None,
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut preferences = stokesforge_app_state::preferences::Preferences::load_from(Some(
            dir.path().join("preferences.json"),
        ));
        let ctx = egui::Context::default();
        let state = |preferences: &stokesforge_app_state::preferences::Preferences| {
            AppState::new_with_preferences(
                session.handle(),
                "test.stf".to_string(),
                preferences.clone(),
            )
            .unwrap()
        };
        publish_last_presets(&ctx, &state(&preferences));
        assert_eq!(
            published_category_preset(&ctx, Category::DataManipulation),
            Preset::BaselineLine
        );
        let recent = RecentAnalysis {
            operation: Operation::Baseline {
                method: stokesforge_analysis::baseline::BaselineMethod::Zones {
                    zones: vec![(0.0, 1.0)],
                    degree: 3,
                },
                op: stokesforge_analysis::baseline::BaselineOp::Subtract,
                keep_baseline: false,
            },
            replace_original: false,
            new_workbook: false,
            outputs: stokesforge_core::OutputChoice::default(),
        };
        preferences.save_analysis_recent(&[recent]).unwrap();
        publish_last_presets(&ctx, &state(&preferences));
        assert_eq!(
            published_category_preset(&ctx, Category::DataManipulation),
            Preset::BaselinePolynomial
        );
        assert_eq!(
            category_preset(&state(&preferences), Category::DataManipulation),
            Preset::BaselinePolynomial,
            "read from the state, no publication needed"
        );
        assert_eq!(
            published_category_preset(&ctx, Category::Integrate),
            Preset::Integrate
        );
        session.shutdown().unwrap();
    }
}
