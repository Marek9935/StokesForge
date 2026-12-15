//! Values drawn in place of a column's own, while an extension previews a
//! gesture (#617).
//!
//! A [`PreviewSet`] belongs to the shell, never to the `Project`: it is not
//! saved, not undoable, not in any snapshot. [`crate::tree::Tree::previewed`]
//! applies it to a tree to **draw** it. An entry is valid only for one
//! `(epoch, base version)`: when the project is replaced (new epoch) or the
//! column is written (new version) the entry is ignored at once, whether or
//! not anybody removed it, so a preview can never outlive the data it was
//! computed from.
//!
//! Several extensions may preview the same column: the entry of the **latest
//! gesture** (highest `stamp`) is the one drawn.

use std::collections::HashMap;
use std::sync::Arc;

use crate::id::NodeId;
use crate::tree::Tree;

/// The values to draw for one column, and what they were computed from.
#[derive(Debug, Clone)]
pub struct PreviewEntry {
    /// Project epoch (`Snapshot::epoch`) the preview was computed in.
    pub epoch: u64,
    /// `Column::version` of the column it was computed from.
    pub base_version: u64,
    /// The values to draw, shared (never copied by the tree).
    pub values: Arc<Vec<f64>>,
    /// Order of the gesture: the highest wins when two entries apply.
    pub stamp: u64,
}

/// Previews by column.
#[derive(Debug, Clone, Default)]
pub struct PreviewSet {
    by_column: HashMap<NodeId, Vec<PreviewEntry>>,
}

impl PreviewSet {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// True if no entry is held.
    pub fn is_empty(&self) -> bool {
        self.by_column.is_empty()
    }

    /// Adds an entry for `column` (entries with another stamp are kept: the
    /// highest one wins at drawing time; the same stamp replaces).
    pub fn insert(&mut self, column: NodeId, entry: PreviewEntry) {
        let entries = self.by_column.entry(column).or_default();
        entries.retain(|e| e.stamp != entry.stamp);
        entries.push(entry);
    }

    /// Drops every entry of the gesture `stamp`.
    pub fn remove_stamp(&mut self, stamp: u64) {
        self.by_column.retain(|_, entries| {
            entries.retain(|e| e.stamp != stamp);
            !entries.is_empty()
        });
    }

    /// Drops everything.
    pub fn clear(&mut self) {
        self.by_column.clear();
    }

    /// The entry drawn for `column` in `epoch`, given its current `version`:
    /// among the entries computed in this epoch from this version, the one of
    /// the highest stamp.
    pub fn entry_for(&self, column: NodeId, epoch: u64, version: u64) -> Option<&PreviewEntry> {
        self.by_column
            .get(&column)?
            .iter()
            .filter(|e| e.epoch == epoch && e.base_version == version)
            .max_by_key(|e| e.stamp)
    }

    /// The columns of `tree` that show a preview, with their values.
    pub(crate) fn applicable(&self, tree: &Tree, epoch: u64) -> Vec<(NodeId, Arc<Vec<f64>>)> {
        self.by_column
            .keys()
            .filter_map(|id| {
                let version = tree.node(*id)?.as_column()?.version();
                let entry = self.entry_for(*id, epoch, version)?;
                Some((*id, Arc::clone(&entry.values)))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column::Column;
    use crate::project::Project;

    fn project() -> (Project, NodeId, NodeId) {
        let mut project = Project::new("P").expect("project");
        let root = project.root();
        project.add_workbook(root, Some("Book1")).expect("book");
        let sheet = project.resolve_path("[Book1]Sheet1").expect("sheet");
        let a = project
            .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0, 3.0]))
            .expect("A");
        let b = project
            .add_column(sheet, None, Some("B"), Column::from_f64(&[7.0, 8.0, 9.0]))
            .expect("B");
        // A written column has a version of the project's counter, not 0.
        project
            .set_values(a, 0, crate::column::ValueBlock::Float(vec![1.0, 2.0, 3.0]))
            .expect("write");
        (project, a, b)
    }

    fn entry(epoch: u64, base: u64, stamp: u64, values: &[f64]) -> PreviewEntry {
        PreviewEntry {
            epoch,
            base_version: base,
            values: Arc::new(values.to_vec()),
            stamp,
        }
    }

    fn version(project: &Project, id: NodeId) -> u64 {
        project
            .tree()
            .node(id)
            .and_then(|n| n.as_column())
            .expect("column")
            .version()
    }

    fn values(tree: &Tree, id: NodeId) -> Vec<f64> {
        let column = tree.node(id).and_then(|n| n.as_column()).expect("column");
        column.float_values().expect("floats").as_ref().clone()
    }

    #[test]
    fn a_preview_replaces_the_values_without_touching_the_source() {
        let (project, a, b) = project();
        let v = version(&project, a);
        let before = Arc::clone(
            project
                .tree()
                .node(a)
                .and_then(|n| n.as_column())
                .and_then(|c| c.float_values())
                .expect("floats"),
        );
        let mut set = PreviewSet::new();
        let shown = entry(4, v, 1, &[10.0, 20.0, 30.0]);
        let shared = Arc::clone(&shown.values);
        set.insert(a, shown);
        let tree = project.tree().previewed(&set, 4).expect("previewed");
        assert_eq!(values(&tree, a), vec![10.0, 20.0, 30.0]);
        // Zero copy, same version, other columns untouched and shared.
        let drawn = tree.node(a).and_then(|n| n.as_column()).expect("A");
        assert!(Arc::ptr_eq(drawn.float_values().expect("floats"), &shared));
        assert_eq!(drawn.version(), v);
        assert_eq!(values(&tree, b), vec![7.0, 8.0, 9.0]);
        // The model keeps its own buffer.
        let source = project
            .tree()
            .node(a)
            .and_then(|n| n.as_column())
            .and_then(|c| c.float_values())
            .expect("floats");
        assert!(Arc::ptr_eq(source, &before));
        assert_eq!(source.as_slice(), &[1.0, 2.0, 3.0]);
    }

    #[test]
    fn nothing_applies_returns_none() {
        let (project, a, _) = project();
        assert!(project.tree().previewed(&PreviewSet::new(), 1).is_none());
        let mut set = PreviewSet::new();
        set.insert(a, entry(1, version(&project, a), 1, &[0.0]));
        // Another epoch: the project was replaced since.
        assert!(project.tree().previewed(&set, 2).is_none());
    }

    #[test]
    fn an_entry_of_another_base_version_is_ignored() {
        let (project, a, _) = project();
        let mut set = PreviewSet::new();
        set.insert(a, entry(1, version(&project, a) + 1, 1, &[0.0, 0.0, 0.0]));
        assert!(project.tree().previewed(&set, 1).is_none());
        assert!(set.entry_for(a, 1, version(&project, a)).is_none());
    }

    #[test]
    fn two_entries_on_a_column_show_the_latest_gesture() {
        let (project, a, _) = project();
        let v = version(&project, a);
        let mut set = PreviewSet::new();
        set.insert(a, entry(1, v, 5, &[5.0, 5.0, 5.0]));
        set.insert(a, entry(1, v, 9, &[9.0, 9.0, 9.0]));
        set.insert(a, entry(1, v, 2, &[2.0, 2.0, 2.0]));
        let tree = project.tree().previewed(&set, 1).expect("previewed");
        assert_eq!(values(&tree, a), vec![9.0, 9.0, 9.0]);
        // Dropping the winner's gesture falls back to the next latest.
        set.remove_stamp(9);
        let tree = project.tree().previewed(&set, 1).expect("previewed");
        assert_eq!(values(&tree, a), vec![5.0, 5.0, 5.0]);
    }

    #[test]
    fn a_mixed_or_unknown_column_is_left_alone() {
        let (mut project, a, _) = project();
        let sheet = project.resolve_path("[Book1]Sheet1").expect("sheet");
        let mixed = project
            .add_column(
                sheet,
                None,
                Some("M"),
                Column::from_mixed(&[crate::column::MixedCell::Number(1.0)]),
            )
            .expect("M");
        let mut set = PreviewSet::new();
        set.insert(NodeId::from_raw(9999), entry(1, 0, 1, &[1.0]));
        set.insert(mixed, entry(1, version(&project, mixed), 1, &[1.0]));
        assert!(project.tree().previewed(&set, 1).is_none());
        // A usable entry next to them still applies.
        set.insert(a, entry(1, version(&project, a), 1, &[4.0, 4.0, 4.0]));
        let tree = project.tree().previewed(&set, 1).expect("previewed");
        assert_eq!(values(&tree, a), vec![4.0, 4.0, 4.0]);
        assert!(tree
            .node(mixed)
            .and_then(|n| n.as_column())
            .and_then(|c| c.float_values())
            .is_none());
    }
}
