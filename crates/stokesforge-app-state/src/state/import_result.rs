//! The "Result" tab of the Import window (#807): the worksheets the import
//! would create, built by the same steps as the import itself
//! (`import_items_from_bytes`, `plan_import`, `make_import_column`), so that the
//! preview cannot differ from what arrives in the project.

use std::path::PathBuf;
use std::sync::Arc;

use stokesforge_core::{Column, ColumnRole, ColumnType, MixedCell};
use stokesforge_import::{FilesLayout, ImportRecipe};
use stokesforge_importer::{import_items_from_bytes, make_import_column, plan_import, ImportItem};

use super::{column_display_text, AppState, ImportReadError};
use crate::errors;

/// One column of a previewed worksheet.
pub struct ResultColumn {
    pub role: ColumnRole,
    pub column: Column,
}

impl ResultColumn {
    /// Whether row `row` holds a number, which the grid sets to the right.
    pub fn is_number(&self, row: usize) -> bool {
        row < self.column.len()
            && (self.column.column_type() != ColumnType::Mixed
                || matches!(self.column.cell(row), MixedCell::Number(_)))
    }

    /// What the worksheet grid would paint in row `row`, empty past the end.
    pub fn text(&self, row: usize) -> String {
        if row < self.column.len() {
            column_display_text(&self.column, row)
        } else {
            String::new()
        }
    }
}

/// One worksheet the import would create.
pub struct ResultSheet {
    /// The name the plan gives it (the file, with the block number).
    pub name: String,
    pub columns: Vec<ResultColumn>,
}

impl ResultSheet {
    pub fn row_count(&self) -> usize {
        self.columns
            .iter()
            .map(|c| c.column.len())
            .max()
            .unwrap_or(0)
    }
}

/// The worksheets of the preview, or why a file cannot be read.
pub enum ResultPreview {
    Sheets(Vec<ResultSheet>),
    Failed(String),
}

/// The preview and what it was built from.
pub(super) struct Cached {
    from: Vec<(PathBuf, ImportRecipe)>,
    preview: Arc<ResultPreview>,
}

impl AppState {
    /// The files the preview reads, each with the recipe it would be imported
    /// with: the file shown, or all of them when the layout puts files
    /// together in one worksheet.
    fn result_sources(&self) -> Vec<(PathBuf, ImportRecipe)> {
        let Some(state) = self.import_state.as_ref() else {
            return Vec::new();
        };
        let shown = self.import_preview_path();
        let layout = state.recipe.files_layout;
        let paths: Vec<PathBuf> = if layout == FilesLayout::SheetPerFile {
            shown.iter().cloned().collect()
        } else {
            state
                .paths
                .iter()
                .filter(|p| state.auto.choices.contains_key(*p))
                .cloned()
                .collect()
        };
        paths
            .into_iter()
            .map(|path| {
                let mut recipe = if shown.as_ref() == Some(&path) {
                    state.preview_recipe().clone()
                } else {
                    self.recipe_for_path(&path)
                };
                recipe.import_mode = state.recipe.import_mode;
                recipe.files_layout = layout;
                (path, recipe)
            })
            .collect()
    }

    /// What the import would create, rebuilt only when a file or a setting
    /// changed. `None` if no file is shown.
    pub fn import_result(&self) -> Option<Arc<ResultPreview>> {
        let state = self.import_state.as_ref()?;
        let from = self.result_sources();
        if from.is_empty() {
            return None;
        }
        if let Some(cached) = state.result.borrow().as_ref() {
            if cached.from == from {
                return Some(cached.preview.clone());
            }
        }
        let preview = Arc::new(self.build_result(&from));
        *state.result.borrow_mut() = Some(Cached {
            from,
            preview: preview.clone(),
        });
        Some(preview)
    }

    fn build_result(&self, from: &[(PathBuf, ImportRecipe)]) -> ResultPreview {
        let mut items: Vec<ImportItem> = Vec::new();
        for (path, recipe) in from {
            match self.import_bytes(path) {
                Ok(bytes) => items.extend(import_items_from_bytes(path, &bytes, recipe)),
                Err(error) => return ResultPreview::Failed(read_failure(&error)),
            }
        }
        if let Some(Err(failure)) = items.iter().map(|i| &i.table).find(|t| t.is_err()) {
            return ResultPreview::Failed(errors::import::failure_message(failure));
        }
        let layout = from
            .first()
            .map_or(FilesLayout::SheetPerFile, |(_, r)| r.files_layout);
        let sheets = plan_import(&items, layout)
            .into_iter()
            .map(|plan| ResultSheet {
                columns: plan
                    .columns
                    .iter()
                    .filter_map(|planned| make_import_column(&items, *planned, 0))
                    .map(|column| ResultColumn {
                        role: column.meta().role,
                        column,
                    })
                    .collect(),
                name: plan.name,
            })
            .collect();
        ResultPreview::Sheets(sheets)
    }
}

fn read_failure(error: &ImportReadError) -> String {
    errors::import::read_message(error)
}
