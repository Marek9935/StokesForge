# Sheet: layer choice, graph gestures, layers

Read when the feature touches a graph (continuous gesture, free text, adding series, export) or when hesitating between `state.rs` and `src/app/`.

## Where the rule lives

- State / shell split: `docs/application/shell-and-code.md` § The UI crates: the state, the kit, the pieces, the panels and the shell ; `.claude/rules/app.md` § Application (`stokesforge-app` and `stokesforge-app-state`): building blocks and guards.
- Action that needs the view state (zoom): `docs/application/graph.md` § Graph properties (`GraphView::framed_spec`, `Action::ExportGraph`).
- Continuous gesture, in-place text editing: `docs/application/graph.md` § Graph properties (`annotation_interactions`) ; `docs/rendering.md` § Text and scale colors: automatic ink.
- Layer by index, active layer, adding series: `.claude/rules/windows.md` § Interface: wiring not to forget (detached window, layer, dialog) ; `docs/application/graph.md` § Dragging a column selection to a graph.
- Figure size, plot area size and position (#394, #405): `docs/application/graph.md` § Graph size ; `docs/rendering.md` § Figure size, frames and bands ; a gesture that grows the figure on its left or top edge keeps the plot area still by moving the window (`FigureFollow::origin_follow` and `shifted_corner` in `app/window_placement.rs`, shell only).
- New graph without a title: `.claude/rules/windows.md` § New graphs and detached windows.
- Composing series from columns: `.claude/rules/windows.md` § New graphs and detached windows (point "Graph composition (#257)").

## Check

- [ ] an action that reads the view state receives it in the `Action` (never read in `state.rs`)
- [ ] a continuous gesture emits one action, at validation; the preview lives in `GraphView`
- [ ] the layer is addressed as `.claude/rules/windows.md` says (point Layer)
- [ ] adding series reuses `drop_payload_action` / `drop_rows_action`
- [ ] new graph: `PlotSpec::title` empty
- [ ] no business rule in `app`: it would be unverifiable in CI
