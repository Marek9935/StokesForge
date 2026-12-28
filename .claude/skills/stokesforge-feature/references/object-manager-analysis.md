# Sheet: Object Manager, content selection, analysis corrections

Read when the task touches the Object Manager, a graph selection, object drag-and-drop, or a definitive analysis correction.

## Where the rule lives

- Object Manager (#81-85), view settings (#139), shared selection, `with_graph_view`: `.claude/rules/menus-panels.md` § Object Manager, fixed panels, menus ; `docs/application/managers.md` § Object Manager (#81–85).
- Series, group, drag by the handle: `.claude/rules/series.md` § Series and groups.
- Preference isolation in tests: `.claude/rules/app.md` § Application (`stokesforge-app` and `stokesforge-app-state`): building blocks and guards, pitfall `cfg(test)`.
- Definitive corrections (#212), `ReplaceAnalysisData`: `.claude/rules/analysis.md` § Analysis (#181) ; tests: `docs/tests.md` § Final replacement of a correction (#212).

## Check

- [ ] no parallel selection in the panel: the selection stays in `GraphView`
- [ ] a layer, "Series" or "Axes" header (and an axis row) is selected through the node of `GraphView` (`TreeNode`, read by `selected_tree_target`, never by `selected_manager_target`), painted like a row and set as the lead; the graph and "Objects" headers are never selected (#737)
- [ ] one action on drag release (`PlaceSeries`, `PlaceSeriesGroup`, `ReorderObject`); the shell follows every selected target through the replayed drop (`object_drag::Replay::map`, not a match by content) and selects the moved item as the lead (#705)
- [ ] several objects selected (curves; texts and shapes; groups, one kind and one layer; linked texts across layers, `ObjectRef::kind` and `same_selection`): a gesture on an object of the set is **one** multi-target action (`PlaceSeries.also`, `MoveSeriesBlock`, `RemoveSeriesSet`, `SetSeriesSetVisibility`, `RemovePlotObjects`, `SetPlotVisibilitySet`, `SetFreeObjects`, `ReorderObject.also`, `PlaceSeriesGroup.also`, `MoveGroupsBlock`, `ReorderShapes`, `SetLinkedTexts` for linked texts), the set and the anchor stay in `GraphView`, `object_node_menu` receives the set (`&[VisibilityTarget]`) as a parameter (#705)
- [ ] the Series list of Graph Properties has its own set in `PlotEdit::series_click` (draft ranks, the same `click_select` rule, block drag through `step_block_panel`, `list_selection` hands the set to the figure), never egui memory (#705)
- [ ] `AppState` test built with `new_with_preferences`, never the real configuration
- [ ] correction: versions of every input required, trace undone with the values
