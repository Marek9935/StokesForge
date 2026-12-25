//! "Send to Graph", the shell's side (#165): the list of the open graphs. The
//! entries themselves (right-click of a selection, Workbook menu) are drawn by
//! the grid crate (`stokesforge_grid::send_to_graph`).
//!
//! The list of open graphs belongs to `StokesForgeApp`. It is published in the
//! `Context` on every frame ([`publish`]), the only channel shared by the
//! viewports and their duplicated states, like the saved colors. The shell
//! gathers it with each graph's title and active layer ([`targets`]) and hands
//! it to the grid in its inputs record (#700); the grid's drawing functions take
//! that list and read no egui memory.

use eframe::egui;
use stokesforge_core::{NodeId, Tree};
use stokesforge_ui_memory::{Key, Slot};

use super::graph_window::published_active_panel;
use super::tab::{tab_title_from_tree, Tab};
use stokesforge_grid::grid::GraphTarget;

/// The open graphs, in order: docked first, then detached.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct OpenGraphs(Vec<NodeId>);

struct OpenGraphsKey;
impl Key for OpenGraphsKey {
    type Value = OpenGraphs;
}

fn open_graphs_id() -> egui::Id {
    egui::Id::new("stokesforge_open_graphs_for_send_to_graph")
}

/// Publishes the open graphs: called once per frame by
/// `StokesForgeApp::ui`.
pub(super) fn publish<'a>(
    ctx: &egui::Context,
    floating: &[Tab],
    detached: impl Iterator<Item = &'a Tab>,
) {
    let mut graphs: Vec<NodeId> = floating
        .iter()
        .filter_map(|tab| match tab {
            Tab::Graph(graph) => Some(*graph),
            _ => None,
        })
        .collect();
    let mut detached: Vec<NodeId> = detached
        .filter_map(|tab| match tab {
            Tab::Graph(graph) => Some(*graph),
            _ => None,
        })
        .collect();
    // `detached` comes from a `HashMap`: a stable order keeps the menu from
    // changing from one frame to the next.
    detached.sort();
    graphs.extend(detached);
    Slot::<OpenGraphsKey>::set(ctx, open_graphs_id(), OpenGraphs(graphs));
}

/// The open graphs that still exist in the tree, each with its title and the
/// active layer its last painted view published (#161).
pub(super) fn targets(ctx: &egui::Context, tree: &Tree) -> Vec<GraphTarget> {
    let open: OpenGraphs = Slot::<OpenGraphsKey>::get(ctx, open_graphs_id()).unwrap_or_default();
    open.0
        .into_iter()
        .filter(|graph| tree.node(*graph).is_some())
        .map(|graph| GraphTarget {
            graph,
            title: tab_title_from_tree(tree, Tab::Graph(graph)),
            panel: published_active_panel(ctx, graph),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_core::Project;
    use stokesforge_plot::PlotSpec;

    /// Every open graph is a target, docked first then detached. A workbook or
    /// a graph gone from the tree is not one, and with no open graph there is
    /// no target.
    #[test]
    fn every_open_graph_is_a_target() {
        let mut project = Project::new("Targets").unwrap();
        let root = project.root();
        let docked = project.add_graph(root, None, PlotSpec::empty("A")).unwrap();
        let detached = project.add_graph(root, None, PlotSpec::empty("B")).unwrap();
        let book = project.add_empty_workbook(root, None).unwrap();
        let ctx = egui::Context::default();
        let tree = project.tree();

        let graphs = |ctx: &egui::Context| -> Vec<NodeId> {
            targets(ctx, tree)
                .iter()
                .map(|target| target.graph)
                .collect()
        };
        publish(&ctx, &[Tab::Book(book)], [].iter());
        assert!(graphs(&ctx).is_empty());

        publish(
            &ctx,
            &[Tab::Graph(docked), Tab::Book(book)],
            [Tab::Graph(detached), Tab::Book(book)].iter(),
        );
        assert_eq!(graphs(&ctx), vec![docked, detached]);

        // A graph deleted from the tree stays open for a moment in the
        // published list: it is not offered.
        publish(&ctx, &[Tab::Graph(NodeId::from_raw(9999))], [].iter());
        assert!(graphs(&ctx).is_empty());
    }
}
