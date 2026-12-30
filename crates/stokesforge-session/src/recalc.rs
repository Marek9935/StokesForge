//! Recalculation of formula columns, replayed by the actor after every request
//! that may have changed the project (see `actor::run`) — outside the history.
//!
//! # Recalculating only what a source changed (#193)
//!
//! Until #193, every successful `Execute`/`Undo`/`Redo`/`AbortMacro`
//! recalculated **all** formula columns of all sheets, on all their rows —
//! changing a curve's color included. The [`Recalculator`] now keeps, for each
//! formula column, a [`Fingerprint`] of what it saw at its last calculation,
//! and rewrites a column only if that fingerprint changed.
//!
//! ## Why a comparison, and not "A notifies B"
//!
//! A real subscription (A keeps the list of the formulas that read it) would
//! require maintaining these lists through every undo, move, copy, deletion
//! and load — so many paths where an oversight leaves a wrong value
//! **silently**. The comparison has nothing to maintain: after each command it
//! rereads the current state and checks it against the memo, which costs only
//! comparisons of integers and short texts. No column data is read for a clean
//! column.
//!
//! ## What the comparison rests on
//!
//! On the column version counter ([`stokesforge_core::Column::
//! version`]) and its doctrine: **a number never names two contents of the
//! same column** (A7, `guide-de-correction-robustesse.md` §F2). Every data
//! write by a command (ordinary, undo, redo), identical or not, gets a fresh
//! number from the project's single counter (`Project::next_column_version`).
//! **The pass itself is the exception (#439):** `write_formula_column` writes
//! nothing when the column already holds the same type, length and values (bit
//! for bit), so a formula column recomputed to the same content keeps its
//! number; that keeps a transposed link over it up to date, and makes the twins
//! of `b22` and `b23` number alike. The count of columns the pass evaluated
//! (`Recalculator::evaluations`, `Snapshot::formula_evaluations`) replaces the
//! version as the witness that a column was not recomputed. A column
//! inserted with a number (`AddColumn`, paste) pushes that counter past it
//! (`Project::insert_node`); a tree restoration (`Entry::Structural`) brings
//! back only a (version, content) pair that really coexisted. Equal version ⇒
//! equal content: this is the assumption the whole module depends on,
//! rechecked in the actor by battery `b22` and on the history by `b14`. The
//! converse is not required: the same content under a fresh number (a user's
//! write of the same value) costs only a useless recalculation.
//!
//! ## What the fingerprint must contain — the rule not to break
//!
//! **Any data that enters the calculation of a formula column enters its
//! fingerprint**: the stored formula (text fragments and the **identifiers**
//! of the columns read, #321: never letters), for each one the version of its
//! content — or `None` when it is no longer in the sheet, because membership
//! of the sheet is read by the calculation —, the length of the result (#194:
//! the longest of the columns read row-wise, failing that the longest of the sheet's
//! ordinary columns, and at least 1 when the formula names no column of its own
//! sheet, #433), the version of the column itself (a direct input into a
//! formula column must be overwritten), and the outcome (unreadable formula,
//! caught in a cycle, calculated). The **displayed** text (the letters) is not
//! read by the calculation: it does not enter the fingerprint, and moving a
//! column rewrites nothing. A calculation that read one more piece of data —
//! a column's name, its unit, another sheet, a `row()` function — without
//! adding it here would be wrongly "clean": the displayed value would stay
//! wrong without an error. (Row-wise functions such as `sqrt(A)` or
//! `if(A>B,A,B)`, #401, read only the columns they name: nothing to add.) What
//! to test then: `docs/tests.md`,
//! "Targeted recalculation".
//!
//! **Other sheets and workbooks (#403).** A formula may read a column of another
//! sheet (`Sheet3!B`, `[Book2]Sheet5!B`). The formula stores the sheet of each
//! remote column (`ColumnFormula::remote_refs`, part of the stored formula in
//! the fingerprint); the sheet each column must be in is one answer for the
//! whole project, `Tree::formula_inputs`: the columns named, where they must be,
//! and the X paired with them. A column that is not in that sheet (deleted,
//! moved to a third sheet, sheet gone) has the version `None` in the
//! fingerprint and computes as `#REF`; the version of a remote column and of its
//! paired X are in the fingerprint like the local ones, and the dependency order
//! is **one order for the whole project** (`recalc_project`), not one per sheet:
//! a formula that reads a column of another sheet comes after the formula that
//! writes it, and a loop between sheets is a cycle (`NaN` blocks, never a
//! hang). A remote column may also be read **row by row** (`Sheet3!B - 1`,
//! #556): the length of the result is then the longest of the columns read
//! row-wise, own or remote (`Formula::row_wise_remotes`, present ones only;
//! `column_len` is read in the order loop, after the dependencies), while a
//! remote column read by a column function (`at(Sheet3!B, 340)`,
//! `max(Sheet3!B)`) does not change it. A formula that names no column of its
//! own sheet has at least one row (#433). The displayed prefix (sheet and workbook names) is not read by the
//! calculation, so a rename or a move of the sheet rewrites nothing.
//!
//! **The paired X is a hidden input (#402).** `at(B, 340)`, `integral(B)` and
//! `max(B, 330, 350)` read, besides `B`, the X column that the plot pairs with
//! `B` (`stokesforge_core::compose::x_for`: the nearest X to its left, by role).
//! Its name is not in the text, and it changes when a role changes or a column
//! moves. The formula's **inputs** are therefore the columns it names **plus**
//! those X (`paired_x_columns`): one set, used for the dependency order (an X
//! computed by a formula is recalculated first; a loop through an X is a
//! cycle), for the fingerprint (`Outcome::Evaluated::paired_x`: the identifier
//! of the X and its version, `None` when `B` has none — the formula then
//! shows `---`, and computes the day an X appears), for the loops through a
//! calculation (`calculations_in_a_cycle`) and for the evaluation. The length
//! of the result (#194) still follows the columns read row-wise only.
//!
//! ## The oracle
//!
//! The full recalculation has not disappeared: it is [`FormulaRecalc::Full`],
//! the same loop whose memo is never consulted. Battery `b22` plays random
//! sequences of commands in two sessions, one targeted, the other full, and
//! requires equal trees after each step. The two modes share all the code
//! except the "clean / to recalculate" decision: that decision, and only it, is
//! what the oracle exercises.

//! # Analysis calculations (#181)
//!
//! The same mechanism tracks the **analysis calculations**
//! (`Tree::calculations`), replayed after the formulas, outside the history
//! (`Project::refresh_calculation_from` rewrites the output columns, the
//! results and the staleness). What changes:
//!
//! - the **fingerprint** of a calculation is `CalcFingerprint` — the version of
//!   each column it reads, and its *definition* (operation, flags, output
//!   columns with their version). The rule of the previous paragraph applies
//!   here too: any data read by `stokesforge_core::compute` enters the
//!   fingerprint;
//! - an **automatic** calculation recalculates when the fingerprint changes
//!   (always in `Full` mode); a **failure** keeps the last values and sets
//!   `Staleness::Failed`, with no new attempt as long as the fingerprint does
//!   not move; a vanished input sets `Staleness::InputMissing`;
//! - a **manual** calculation (reconvolution, deconvolution, batches of more
//!   than 20 series) never reruns by itself: an input change marks it `Manual`.
//!   It compares the **content** of its inputs with that of the last
//!   calculation (`CalcMemo::seen`) rather than their versions — before #439
//!   the full mode rewrote the formula columns on every pass, which changed the
//!   versions without changing the content; since then a pass keeps the version
//!   of unchanged content, and the comparison by content still answers for a
//!   **command** that retypes the same values (fresh version, same content); a
//!   **replaced calculation record** (`UpdateCalculation`, a structural undo or
//!   redo: `CalcMemo::record`) is a user gesture: the result is up to date by
//!   construction (`Trust`). A change of the output versions alone is not one:
//!   `InsertRows` and `DeleteRows` rewrite the output columns with the inputs,
//!   and still mark the calculation (#458). Undoing them leaves the mark until
//!   Recalculate, like an edit followed by Undo. An **automatic** calculation that the file made
//!   `Manual` obeys the same content comparison as long as its inputs do not
//!   really change, in both modes (without it, the full mode erased it and
//!   diverged from the targeted one — latent before #321, found by `b22`);
//! - on load the memo is cleared and **no calculation is rerun** (A1, #316):
//!   automatic and manual ones alike are trusted, the file's values kept
//!   (`Recalculator::run_after_load`, one-shot flag `trust_loaded`, in both
//!   modes), except a calculation that reads a formula column the load pass
//!   itself rewrote (a kept formula that an older version never computed,
//!   #556): an automatic one is recomputed, a manual one marked `Manual`.
//!   Their staleness marker comes from the file, completed by
//!   persistence: it marks `Manual` a calculation whose fingerprint of the
//!   inputs' content (`Calculation::inputs_digest`) no longer matches. The
//!   formula columns, on the other hand, are still recalculated on load; a
//!   column that gets the same values keeps its version (#439), so the
//!   transposed links (#430) over formula columns need no trust step: a link
//!   that was up to date in the file stays so, in both modes;
//! - formulas and calculations feed each other: `run` alternates the two until
//!   a calculation writes nothing more (at most [`MAX_ROUNDS`] rounds). A loop
//!   that crosses a calculation (its output feeds a formula that feeds its
//!   input) would never stabilize: its calculations are marked `Manual` and
//!   left as they are (`calculations_in_a_cycle`).
//!
//! Tests: `tests/analysis.rs` (named cases), battery `b22` (step
//! `AjouterCalcul`, `RetirerCalcul`, `RecalculerPerimes`), mutants in
//! `docs/tests.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use stokesforge_analysis::ops::Operation;
use stokesforge_analysis::AnalysisError;
use stokesforge_core::{
    compute, evaluate_formula_with_x, topological_order, AuxRef, Calculation, ColumnFormula,
    ColumnType, ColumnValues, ComputeError, Formula, FormulaError, FormulaInputs, NodeId,
    NumericStatus, Project, SeriesRef, Staleness, ValueBlock,
};

/// How the actor recalculates formula columns after every request that may
/// have changed the project (see [`crate::Session::spawn_with_recalc`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormulaRecalc {
    /// Rewrites a formula column only if a piece of data of its calculation
    /// changed since the last one (see the module-level docs). The mode of
    /// every production session.
    #[default]
    Targeted,
    /// Rewrites all formula columns of all sheets, every time — the behavior
    /// before #193. Serves as the **oracle** of the differential test
    /// (`stokesforge-robustness`, battery `b22`): no production client uses
    /// it.
    Full,
}

/// The recalculation memo: what the actor saw at the last calculation of each
/// formula column. Lives in the actor, beside the `Project` — neither in the
/// history, nor in the `.stf`.
pub(crate) struct Recalculator {
    mode: FormulaRecalc,
    memo: HashMap<NodeId, Fingerprint>,
    /// Counterpart of the memo for analysis calculations (#181): see the
    /// "Analysis calculations" section of the module-level docs.
    calc_memo: HashMap<NodeId, CalcMemo>,
    /// Stop requested from outside (#239), read between two columns during
    /// [`Recalculator::run_interruptible`]; `None` the rest of the time.
    stop: Option<Box<dyn Fn() -> bool + Send>>,
    /// True as soon as `stop` has answered yes during the current pass.
    interrupted: bool,
    /// **One-shot** flag armed by `Load` (A1, #316): during the following
    /// pass, a calculation without a memo is trusted as is
    /// (`CalcAction::Trust`), even an automatic one. Disarmed at the end of
    /// that pass: a calculation without a memo after `AddCalculation` or an
    /// undo is still recalculated.
    trust_loaded: bool,
    /// Formula columns whose content the load pass changed (#556: a kept
    /// formula that an older version never computed, computing now). A
    /// calculation that reads one is not trusted as saved: the file's values
    /// were computed from the column as it was. Cleared with `trust_loaded`.
    loaded_changed: HashSet<NodeId>,
    /// The followed transposed sheets that were out of date in the file just
    /// opened (#463, same rule as A1): the sheet stays "Out of date" instead of
    /// being rewritten by the next unrelated command. Each entry is the source
    /// as the file had it; the hold ends the moment the source differs from it
    /// (a real change), and the sheet follows from then on. Never in the
    /// history nor the `.stf`.
    follow_hold: HashMap<
        NodeId,
        (
            Vec<stokesforge_core::TransposeSourceColumn>,
            Vec<stokesforge_core::TransposeXInput>,
        ),
    >,
    /// Formula columns the pass decided to compute, monotonic (#439): one per
    /// column written by the pass or rewritten as a `NaN` block (cycle,
    /// unreadable formula), none for a clean column in targeted mode. The
    /// column versions no longer tell whether a column was recomputed (a pass
    /// that finds the same content keeps the version), so this count is the
    /// witness of the economy of the targeted mode. Read through
    /// `Snapshot::formula_evaluations`; never in the history nor the `.stf`.
    evaluations: u64,
}

/// Maximum number of "formulas → calculations" rounds of a pass: a chain
/// formula → calculation → formula → calculation stabilizes in as many rounds
/// as there are links; a cycle (the output of a calculation that feeds its own
/// input through a formula) never stabilizes and stops here, on the last
/// calculated state.
const MAX_ROUNDS: usize = 8;

impl Recalculator {
    pub(crate) fn new(mode: FormulaRecalc) -> Self {
        Self {
            mode,
            memo: HashMap::new(),
            calc_memo: HashMap::new(),
            stop: None,
            interrupted: false,
            trust_loaded: false,
            loaded_changed: HashSet::new(),
            follow_hold: HashMap::new(),
            evaluations: 0,
        }
    }

    /// How many formula columns the passes have computed so far (see the
    /// `evaluations` field).
    pub(crate) fn evaluations(&self) -> u64 {
        self.evaluations
    }

    /// Like [`Recalculator::run`], but stops between two columns (or two
    /// calculations) as soon as `stop` answers yes (#239). Returns `true` if
    /// the pass ran to completion. An interrupted pass leaves a consistent
    /// state: each column is written as a block and noted in the memo
    /// afterwards, those that were not reached are simply seen as stale by the
    /// next pass.
    pub(crate) fn run_interruptible(
        &mut self,
        project: &mut Project,
        stop: impl Fn() -> bool + Send + 'static,
    ) -> bool {
        self.stop = Some(Box::new(stop));
        self.interrupted = false;
        self.run(project);
        self.stop = None;
        !std::mem::take(&mut self.interrupted)
    }

    /// Stop point: true if the pass must stop (sticky).
    fn should_stop(&mut self) -> bool {
        if !self.interrupted {
            self.interrupted = self.stop.as_ref().is_some_and(|stop| stop());
        }
        self.interrupted
    }

    /// Forgets everything: the next [`Recalculator::run`] recalculates every
    /// formula column. Called when the project is replaced (`Load`,
    /// `NewProject`): a `.stf` carries formula values that are not taken on
    /// trust (see `actor::run`, `Load` branch), and its column versions have
    /// nothing to do with those of the previous project.
    ///
    /// Clears only the memo: the **formula columns** are recalculated by the
    /// next pass, but the **analysis calculations** (A1, #316) no longer are
    /// on open — see [`Recalculator::run_after_load`].
    pub(crate) fn forget(&mut self) {
        self.memo.clear();
        self.calc_memo.clear();
        self.follow_hold.clear();
    }

    /// The pass that follows a `Load` (A1, #316): the formula columns are
    /// recalculated as always, but **no analysis calculation** is — its values
    /// are the file's, recalculation on demand ("Recalculate"). A calculation
    /// whose inputs changed outside StokesForge was already marked stale by
    /// persistence (fingerprint of the inputs' content,
    /// `stokesforge_persistence`), without a calculation either. The flag is
    /// single-use: reset to `false` before returning.
    pub(crate) fn run_after_load(&mut self, project: &mut Project) {
        self.trust_loaded = true;
        self.follow_hold = project
            .tree()
            .transposes()
            .iter()
            .filter(|(_, link)| link.auto_recalc && link.state(project.tree()).stale)
            .map(|(sheet, link)| (*sheet, link.current_inputs(project.tree())))
            .collect();
        self.run(project);
        self.trust_loaded = false;
        self.loaded_changed.clear();
    }

    /// Recalculates the project's formula columns that need it — **direct**
    /// access to `Project` (`Project::set_length`/`Project::set_values`),
    /// never via `History::apply`/`Command::execute`: it is a silent side
    /// effect replayed afterwards, not an undoable mutation (see the
    /// crate-level docs, `docs/commands-and-history.md`) — exactly the same
    /// status as `actor::purge_orphaned_geometries`. The formula text
    /// (`Command::SetColumnMeta`) and the source cells (`Command::SetCells`,
    /// `InsertRows`, `DeleteRows`, ...) stay normally undoable: only the
    /// recalculation never pushes its own entry.
    ///
    /// # Scope of the trigger
    ///
    /// Called after **every** successful `Execute`/`Undo`/`Redo`/`AbortMacro`,
    /// after a revert that failed halfway (`Undo`/`Redo`/`AbortMacro` returning
    /// an error other than a refusal that touched nothing, #448), and after
    /// every `Load` (see `actor::run`, for each call site and its
    /// own justification).
    ///
    /// The whole tree is **inspected**, not only "the sheet the command just
    /// touched": `Undo`/`Redo`/`AbortMacro` carry no command to inspect (only
    /// `History` knows what it just restored, and it does not expose it), and
    /// `Command::Move` can move a column from one sheet to another: the
    /// formulas of the old sheet that read it no longer find it (`#REF`).
    /// Inspecting is not recalculating: a column whose fingerprint did not move
    /// is neither read nor rewritten. The cost of a pass with nothing to
    /// recalculate is linear in the number of nodes, plus the parsing of each
    /// formula text — never the size of the data.
    pub(crate) fn run(&mut self, project: &mut Project) {
        self.run_formulas(project);
        self.run_rounds(project, None);
    }

    /// Reruns analysis calculations, whatever their state ("Recalculate"
    /// action). Empty `ids`: all those that carry a staleness marker
    /// ("Recalculate Out of Date"). Outside the history, like
    /// [`Recalculator::run`], whose propagation it reuses.
    pub(crate) fn recalculate(&mut self, project: &mut Project, ids: &[NodeId]) {
        let forced: HashSet<NodeId> = if ids.is_empty() {
            project
                .tree()
                .calculations()
                .iter()
                .filter(|(_, calc)| calc.stale.is_some())
                .map(|(id, _)| *id)
                .collect()
        } else {
            ids.iter().copied().collect()
        };
        self.run_formulas(project);
        self.run_rounds(project, Some(forced));
    }

    fn run_formulas(&mut self, project: &mut Project) {
        let mut seen = HashSet::new();
        self.recalc_project(project, &mut seen);
        if self.interrupted {
            // Interrupted pass: `seen` may be incomplete, do not prune.
            return;
        }
        // A deleted column, or one that lost its formula, leaves the memo:
        // hygiene, so that the memo stays bounded by the formula columns
        // present. This is not what makes the memo correct — an identifier is
        // never reassigned within a project (invariant 7), and `forget` covers
        // the replaced project; a stale entry could therefore never be taken
        // for another column.
        self.memo.retain(|id, _| seen.contains(id));
    }

    /// True if `column` must be (re)written: full mode, column absent from the
    /// memo, or different fingerprint.
    fn is_stale(&self, column: NodeId, fingerprint: &Fingerprint) -> bool {
        match self.mode {
            FormulaRecalc::Full => true,
            FormulaRecalc::Targeted => self.memo.get(&column) != Some(fingerprint),
        }
    }

    /// Notes what was just written into `column`: the fingerprint receives the
    /// version **after** writing, the one the next pass must find again if
    /// nobody else touched it.
    fn record(&mut self, project: &Project, column: NodeId, mut fingerprint: Fingerprint) {
        if self.mode == FormulaRecalc::Full {
            return;
        }
        match column_version(project, column) {
            Some(version) => {
                fingerprint.own_version = version;
                self.memo.insert(column, fingerprint);
            }
            None => {
                self.memo.remove(&column);
            }
        }
    }

    /// Recalculates the formula columns of the **whole project** that need it,
    /// in the order of their dependencies (topological sort,
    /// [`stokesforge_core::topological_order`]) — a formula column that
    /// references another reads its **already recalculated** value, never the
    /// one from before this pass, whichever sheet or workbook the other one is
    /// in (#403). A dependency cycle (direct or transitive, across sheets
    /// too) is detected without looping: each column that takes part gets an
    /// entirely `NaN` block rather than a value that would make no sense to
    /// choose anyway.
    ///
    /// Propagation is automatic: recalculating B writes B, so changes its
    /// version, and C = B + 1, which comes after B in the order, sees its
    /// fingerprint change in the same pass. The order of the steps below
    /// (unreadable, then types, then cycles, then the topological order) means
    /// that no column is written after a column that reads it took its
    /// fingerprint: an immediate second pass rewrites nothing.
    fn recalc_project(&mut self, project: &mut Project, seen: &mut HashSet<NodeId>) {
        // The sheets and their columns. Length of a result (#194): that of the
        // longest of the columns the formula reads **row by row**, in its own
        // sheet or in another (calculated below, column by column; a remote
        // column read by a column function does not count, #403, #556). Failing that — unreadable formula, caught in a cycle, or
        // without any resolved reference — that of the longest **ordinary**
        // column of its sheet, with a floor of 1 when the formula names no
        // column of its own sheet (#433). Never a length that counts the formula columns
        // themselves: before #194, `Tree::row_count` counted them, and a
        // formula column once lengthened sustained itself at that length
        // (undoing the lengthening of a source no longer shortened it).
        // Ordinary columns are never written by the pass: this length is fixed
        // during the whole pass.
        let mut sheets: BTreeMap<NodeId, SheetColumns> = BTreeMap::new();
        for (sheet, node) in project.tree().iter() {
            if !node.kind().is_worksheet() {
                continue;
            }
            let columns = node.children().to_vec();
            let ordinary_len = columns
                .iter()
                .filter_map(|&id| project.tree().node(id).and_then(|node| node.as_column()))
                .filter(|column| column.meta().formula.is_none())
                .map(stokesforge_core::Column::len)
                .max()
                .unwrap_or(0);
            sheets.insert(
                sheet,
                SheetColumns {
                    columns,
                    ordinary_len,
                },
            );
        }

        // Formulas parsed in advance: a *parse* error is already a final
        // result (`NaN` block), it takes no part in the dependency graph — a
        // column that referenced it finds it immediately available (as `NaN`),
        // not "pending".
        let mut parsed: BTreeMap<NodeId, Parsed> = BTreeMap::new();
        for (&sheet, info) in &sheets {
            if self.should_stop() {
                // Interrupted pass: `seen` is incomplete, do not prune.
                return;
            }
            for &id in &info.columns {
                let Some(source) = project
                    .tree()
                    .node(id)
                    .and_then(|node| node.as_column())
                    .and_then(|column| column.meta().formula.clone())
                else {
                    continue;
                };
                seen.insert(id);
                match source.compile() {
                    Ok(formula) => {
                        // What it reads, and where: structure that a pass does
                        // not change (#403).
                        let inputs = project.tree().formula_inputs(id, &source, &formula);
                        parsed.insert(
                            id,
                            Parsed {
                                sheet,
                                source,
                                formula,
                                inputs,
                            },
                        );
                    }
                    Err(_error) => {
                        let len = info.ordinary_len;
                        let fingerprint =
                            Fingerprint::new(project, id, source, Outcome::Unparsable, len);
                        if self.is_stale(id, &fingerprint) {
                            self.evaluations += 1;
                            // Empty cells, no `---` (#433): a formula that does
                            // not read is kept and framed, no calculation failed.
                            write_formula_column(project, id, vec![f64::NAN; len], &[]);
                            self.record(project, id, fingerprint);
                        }
                    }
                }
            }
        }

        // Output type of a formula column: see
        // `desired_formula_column_type`. Recalculated on every pass rather than
        // fixed at creation: a formula may reference a column that appears or
        // disappears later. Applied directly to the model rather than through
        // an undoable command, like `write_formula_column` below: it is the
        // same "outside the history" derivation as the recalculation of the
        // values, not a user input that is undoable on its own. No shortcut
        // through the memo here: comparing the types reads no data, and a type
        // change changes the column's version, hence its fingerprint — it will
        // be rewritten below.
        for (&id, entry) in &parsed {
            if let Some(desired) = desired_formula_column_type(&entry.formula, &entry.inputs) {
                let current = project
                    .tree()
                    .node(id)
                    .and_then(|node| node.as_column())
                    .map(stokesforge_core::Column::column_type);
                if current != Some(desired) {
                    let _ = project.set_column_type(id, desired);
                }
            }
        }

        // Dependency graph between formula columns only, over the whole
        // project: a reference to an ordinary column is not an edge to order,
        // it is already available (see the docs of
        // `stokesforge_core::topological_order`). The inputs are the columns
        // the formula names **where they must be** and the X paired with them
        // (#402): a column that left its sheet is no edge.
        let mut edges: BTreeMap<NodeId, BTreeSet<NodeId>> =
            parsed.keys().map(|&id| (id, BTreeSet::new())).collect();
        for (&id, entry) in &parsed {
            for dep_id in entry.inputs.dependencies() {
                if parsed.contains_key(&dep_id) {
                    if let Some(deps) = edges.get_mut(&id) {
                        deps.insert(dep_id);
                    }
                }
            }
        }
        let (order, mut blocked) = topological_order(&edges);
        // The columns of a source that calculate from its own followed
        // transposed sheet (#463, rules 2 and 3 of the issue, kept formulas of
        // an older file, a Move or a paste) are blanked like a loop. Whether
        // a column is one is a function of the structure; the outcome
        // (`Blocked` or `Evaluated`) is in the fingerprint, so a column that
        // starts or stops being one is rewritten in targeted mode as well.
        let readers = project.tree().columns_reading_followed_sheet();
        let order = if readers.is_empty() {
            order
        } else {
            let already: HashSet<NodeId> = blocked.iter().copied().collect();
            blocked.extend(
                readers
                    .keys()
                    .filter(|id| parsed.contains_key(id) && !already.contains(id)),
            );
            order
                .into_iter()
                .filter(|id| !readers.contains_key(id))
                .collect()
        };

        for id in blocked {
            let Some(entry) = parsed.get(&id) else {
                continue;
            };
            // A `NaN` block depends only on the length and the type of the
            // column, already covered by its own version (the type is fixed
            // just above): the sources do not enter the fingerprint. Putting
            // their versions there would make the members of a cycle rewrite
            // each other on every pass, each changing the other's version.
            // Nor their length: in a cycle, it would be defined by itself; it
            // is that of the ordinary columns.
            let len = sheets[&entry.sheet].ordinary_len;
            let fingerprint =
                Fingerprint::new(project, id, entry.source.clone(), Outcome::Blocked, len);
            if self.is_stale(id, &fingerprint) {
                self.evaluations += 1;
                // Empty cells, no `---` (#433): a loop is kept framed, and what
                // depends on it has nothing to show.
                write_formula_column(project, id, vec![f64::NAN; len], &[]);
                self.record(project, id, fingerprint);
            }
        }
        for id in order {
            if self.should_stop() {
                return;
            }
            let Some(entry) = parsed.get(&id) else {
                continue;
            };
            let Parsed {
                sheet,
                source,
                formula,
                inputs,
            } = entry;
            let ordinary_len = sheets[sheet].ordinary_len;
            let remote = source.remote_sheets();
            // Read here, not before the loop: the formula columns already
            // processed in this loop (those `id` depends on, necessarily
            // earlier in `order`) may have been rewritten, hence changed
            // version — this is what propagates the recalculation along a
            // chain. Each identifier is resolved in the **sheet it must be
            // in** (never in the whole tree): `None` means "not there", and
            // enters the fingerprint.
            let sources: Vec<(NodeId, Option<u64>)> = formula
                .referenced_columns()
                .into_iter()
                .map(|column_id| {
                    let present = inputs
                        .named
                        .iter()
                        .any(|input| input.column == column_id && input.present);
                    let version = present
                        .then(|| column_version(project, column_id))
                        .flatten();
                    (column_id, version)
                })
                .collect();
            // The longest of the columns read row by row: those of the own
            // sheet and the remote ones read row-wise (#556), present ones
            // only; a remote column read as the column of a column function
            // does not count. Read after the formula columns `id` depends on;
            // their length follows their version, already in the fingerprint.
            let row_wise_remotes = formula.row_wise_remotes();
            let target_len = sources
                .iter()
                .filter(|(column_id, version)| {
                    version.is_some()
                        && (!remote.contains_key(column_id) || row_wise_remotes.contains(column_id))
                })
                .filter_map(|(column_id, _)| column_len(project, *column_id))
                .max()
                .unwrap_or(ordinary_len);
            // A formula that names no column of its own sheet (constant, or
            // reading other sheets only, even row by row) has at least one row
            // (#433): the sheet
            // would otherwise show nothing. A local reference, even gone to
            // `#REF`, gets no floor. Still a function of `target_len`'s inputs.
            let names_own_column = sources
                .iter()
                .any(|(column_id, _)| !remote.contains_key(column_id));
            let target_len = if names_own_column {
                target_len
            } else {
                target_len.max(1)
            };
            // The X paired with each column whose X is read (#402), with its
            // version: it is not named in the formula, so nothing else would
            // tell that it changed.
            let paired = &inputs.paired_x;
            let paired_x: Vec<(NodeId, Option<NodeId>, Option<u64>)> = formula
                .columns_needing_x()
                .into_iter()
                .map(|column_id| {
                    let x = paired.get(&column_id).copied();
                    let version = x.and_then(|x| column_version(project, x));
                    (column_id, x, version)
                })
                .collect();
            let fingerprint = Fingerprint::new(
                project,
                id,
                source.clone(),
                Outcome::Evaluated { sources, paired_x },
                target_len,
            );
            if !self.is_stale(id, &fingerprint) {
                continue;
            }
            self.evaluations += 1;
            // The columns the evaluation may read: those of the own sheet
            // (except one that the formula reads in another sheet), the remote
            // columns that are in their sheet, and the paired X. A column
            // absent from the list is a `#REF` (`DeletedColumn`).
            let mut wanted: Vec<NodeId> = sheets[sheet]
                .columns
                .iter()
                .copied()
                .filter(|column_id| !remote.contains_key(column_id))
                .collect();
            wanted.extend(
                inputs
                    .named
                    .iter()
                    .filter(|input| input.present && remote.contains_key(&input.column))
                    .map(|input| input.column),
            );
            let listed: HashSet<NodeId> = wanted.iter().copied().collect();
            wanted.extend(paired.values().filter(|x| !listed.contains(x)).copied());
            let values: Vec<_> = wanted
                .iter()
                .map(|&column_id| {
                    project
                        .tree()
                        .node(column_id)
                        .and_then(|node| node.as_column())
                        .map(|column| (column_id, column.values().clone()))
                })
                .collect();
            // A column of `wanted` vanished between reading it and now: cannot
            // happen (this function never touches the tree's structure), a
            // defensive guard rather than a panic if the assumption were ever
            // wrong (invariant 10). Nothing is written, so nothing is noted:
            // the memo forgets it, and the next pass will retry.
            if values.iter().any(Option::is_none) {
                self.memo.remove(&id);
                continue;
            }
            let values: Vec<_> = values.into_iter().flatten().collect();
            let evaluation = evaluate_formula_with_x(formula, &values, paired, target_len);
            // A column read that is no longer where it must be (`#REF`) leaves
            // **empty** cells, not `---`: no calculation failed, the formula
            // has nothing left to read. Empty statuses = no row marked
            // (`write_formula_column`).
            let statuses: &[NumericStatus] = match evaluation.error {
                Some(FormulaError::DeletedColumn) => &[],
                _ => &evaluation.statuses,
            };
            let before = column_version(project, id);
            write_formula_column(project, id, evaluation.values, statuses);
            if self.trust_loaded && column_version(project, id) != before {
                self.loaded_changed.insert(id);
            }
            self.record(project, id, fingerprint);
        }
    }
}

/// The columns of a sheet, and the length of its ordinary ones (see
/// [`Recalculator::recalc_project`]).
struct SheetColumns {
    columns: Vec<NodeId>,
    ordinary_len: usize,
}

/// A formula column that parses, with its sheet and what it reads.
struct Parsed {
    sheet: NodeId,
    source: ColumnFormula,
    formula: Formula,
    inputs: FormulaInputs,
}

/// What the actor saw at the last calculation of a formula column: **all** the
/// data on which what is written there depends (see the module-level docs,
/// "What the fingerprint must contain"). Two equal fingerprints guarantee that
/// recalculating would write exactly the same content.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Fingerprint {
    /// The stored formula: text fragments and identifiers of the columns read
    /// (#321). Never the displayed letters, which the calculation does not
    /// read.
    source: ColumnFormula,
    /// The outcome of the calculation, and the sources it read.
    outcome: Outcome,
    /// Length of the result: the longest of the columns read row by row (own or
    /// remote, #556), or failing that
    /// the longest ordinary column of the sheet (#194), at least 1 when the
    /// formula names no column of its own sheet (#433). For a calculated
    /// formula, it follows from the versions of the sources; for the other
    /// outcomes, it is the only trace of the sheet in the fingerprint.
    target_len: usize,
    /// Version of the formula column itself. Compared with the current version
    /// before writing, replaced by the after-write version in the memo
    /// ([`Recalculator::record`]): a direct input into the column, the undo of
    /// such an input or a type change makes it change, and the column is
    /// rewritten.
    own_version: u64,
}

impl Fingerprint {
    fn new(
        project: &Project,
        column: NodeId,
        source: ColumnFormula,
        outcome: Outcome,
        target_len: usize,
    ) -> Self {
        Self {
            source,
            outcome,
            target_len,
            own_version: column_version(project, column).unwrap_or(0),
        }
    }
}

/// The outcome of a formula calculation, with what it read.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    /// The formula does not parse: empty cells everywhere (#433), nothing read.
    Unparsable,
    /// Caught in a cycle, or dependent on a cycle: empty cells everywhere
    /// (#433), nothing read. The output type, which depends on the columns named, is fixed
    /// before writing and changing type changes the column's version.
    Blocked,
    /// Calculated. Each column read, with the version of its content — or
    /// `None`: it is not in the sheet (deleted, or in another sheet), the
    /// calculation degrades (`FormulaError::DeletedColumn`, empty cells).
    /// Membership of the sheet is read by the calculation: it therefore enters
    /// the fingerprint, and a column that comes back (undo) triggers a
    /// recalculation.
    ///
    /// `paired_x` (#402): for each column whose X the formula reads (`at`,
    /// `integral`, a range), the identifier of its paired X and the version of
    /// that X — `None` and `None` while it has none. A hidden input: a role
    /// change or a move changes the identifier, an edit of the X its version.
    Evaluated {
        sources: Vec<(NodeId, Option<u64>)>,
        paired_x: Vec<(NodeId, Option<NodeId>, Option<u64>)>,
    },
}

/// Current length of `column`, `None` if it is not (or no longer) a column of
/// the tree.
fn column_len(project: &Project, column: NodeId) -> Option<usize> {
    project
        .tree()
        .node(column)
        .and_then(|node| node.as_column())
        .map(stokesforge_core::Column::len)
}

/// Current version of `column`, `None` if it is not (or no longer) a column of
/// the tree.
fn column_version(project: &Project, column: NodeId) -> Option<u64> {
    project
        .tree()
        .node(column)
        .and_then(|node| node.as_column())
        .map(stokesforge_core::Column::version)
}

/// Type that the result column of `formula` should carry, from the columns it
/// references, or `None` when it cannot be decided (reference outside the
/// sheet it must be read in, or to a column that vanished) — in that case, the caller leaves the
/// column's type unchanged rather than choosing at random.
///
/// `Mixed` as soon as the formula references at least one column — not only if
/// one of them is already `Mixed`. Any column, even a purely `Numeric` one, can
/// have an empty cell on some row; yet a `Numeric` column can store only
/// numbers, never the text `"---"` that [`write_formula_column`] now writes for
/// [`NumericStatus::Failed`] as well as for [`NumericStatus::Missing`] (missing
/// cell, not only failure) — otherwise a missing operand would stay a mute
/// cell rather than a result marked as not calculated. Only a formula without
/// any reference (a pure constant, which can never be missing nor fail) stays
/// `Numeric`.
fn desired_formula_column_type(formula: &Formula, inputs: &FormulaInputs) -> Option<ColumnType> {
    let mut any_reference = false;
    for column_id in formula.referenced_columns() {
        // Every column named must be in the sheet it is read in (the own sheet,
        // or the remote one, #403).
        let input = inputs
            .named
            .iter()
            .find(|input| input.column == column_id)?;
        if !input.present {
            return None;
        }
        any_reference = true;
    }
    Some(if any_reference {
        ColumnType::Mixed
    } else {
        ColumnType::Numeric
    })
}

/// Writes `values`/`statuses` into `column`, first truncating/extending it to
/// its length (`Project::set_length`) since `Project::set_values` never
/// overwrites a column tail longer than the written block. Silently ignores a
/// failure (`column` vanished meanwhile, which nothing in this function
/// causes) rather than panicking — invariant 10.
///
/// Writes **nothing** when the column already holds this exact content (#439):
/// see the comment at the comparison.
///
/// For a **mixed** formula column, a row with status [`NumericStatus::Failed`]
/// **or** [`NumericStatus::Missing`] is written as `MixedCell::Text("---")`
/// rather than `MixedCell::Empty`: a result not calculated, whether because a
/// referenced column holds non-numeric text (`Failed`) or because an operand
/// is simply missing (`Missing`), is always flagged rather than leaving a mute
/// cell that would be mistaken for a value not yet entered. `statuses` must
/// have the same length as `values`; otherwise the values alone govern (no row
/// is marked), as before this parameter was added.
fn write_formula_column(
    project: &mut Project,
    column: NodeId,
    values: Vec<f64>,
    statuses: &[NumericStatus],
) {
    // The block must match the column's type, otherwise `set_values` refuses
    // and the recalculation would be silently lost. A formula column without
    // reference (pure constant) stays numeric, but as soon as it references a
    // column, `desired_formula_column_type` has already retyped it as mixed:
    // `ValueBlock::into_mixed` then turns the `NaN`s into empty cells, which is
    // what the formula meant (invariant 10 — degrade, do not swallow); a
    // `Failed` or `Missing` row is written there as `"---"` rather than an
    // empty cell, see the docs above.
    let is_mixed = project
        .tree()
        .node(column)
        .and_then(|node| node.as_column())
        .is_some_and(|target| target.column_type() == ColumnType::Mixed);
    let length = values.len();
    let block = if is_mixed {
        let mut cells = ValueBlock::Float(values).into_mixed();
        if statuses.len() == cells.len() {
            for (cell, status) in cells.iter_mut().zip(statuses) {
                if matches!(status, NumericStatus::Failed | NumericStatus::Missing) {
                    *cell = stokesforge_core::MixedCell::Text("---".to_string());
                }
            }
        }
        ValueBlock::Mixed(cells)
    } else {
        ValueBlock::Float(values)
    };
    // The pass keeps the number (#439): a column that already holds this very
    // content (same type, same length, same values bit for bit, text exact:
    // the equality of `ColumnValues`) is left untouched, so it keeps its
    // version and what read that version (a transposed link, a manual
    // calculation) stays up to date. A user's write draws a fresh version even
    // for an identical content; only this pass compares.
    let unchanged = project
        .tree()
        .node(column)
        .and_then(|node| node.as_column())
        .is_some_and(|target| {
            target.len() == length
                && match (target.values(), &block) {
                    (ColumnValues::Float(held), ValueBlock::Float(new)) => {
                        held.len() == new.len()
                            && held
                                .iter()
                                .zip(new)
                                .all(|(a, b)| a.to_bits() == b.to_bits())
                    }
                    (ColumnValues::Mixed(held), ValueBlock::Mixed(new)) => held[..] == new[..],
                    _ => false,
                }
        });
    if unchanged {
        return;
    }
    if project.set_length(column, length).is_err() {
        return;
    }
    let _ = project.set_values(column, 0, block);
}

// ── Analysis calculations (#181) ────────────────────────────────────────

/// What the recalculation saw of an analysis calculation at its last pass: the
/// versions of the columns it **reads**, and what **defines** it (operation,
/// output columns and their version).
///
/// The separation serves the automatic calculations (their outputs are
/// rewritten when a row is removed under them) and the memo of the manual ones.
/// For a manual calculation the gesture is not read from `definition` but from
/// `CalcMemo::record`: output versions move on `DeleteRows` too (#458).
#[derive(Debug, Clone, PartialEq)]
struct CalcFingerprint {
    inputs: Vec<(NodeId, u64)>,
    definition: CalcDefinition,
}

#[derive(Debug, Clone, PartialEq)]
struct CalcDefinition {
    operation: Operation,
    /// The structure of the inputs, not only the flat list of their columns:
    /// `{x: None, y: A, σ: B}` and `{x: A, y: B, σ: None}` read the same
    /// columns in different roles.
    series: Vec<SeriesRef>,
    aux: Option<AuxRef>,
    references: Vec<AuxRef>,
    auto_recalc: bool,
    outputs: Vec<(NodeId, Option<u64>)>,
}

/// The fingerprint of `calc`, or the first input column that no longer exists.
fn calc_fingerprint(project: &Project, calc: &Calculation) -> Result<CalcFingerprint, NodeId> {
    let mut inputs = Vec::new();
    for column in calc.input_columns() {
        match column_version(project, column) {
            Some(version) => inputs.push((column, version)),
            None => return Err(column),
        }
    }
    Ok(CalcFingerprint {
        inputs,
        definition: CalcDefinition {
            operation: calc.operation.clone(),
            series: calc.series.clone(),
            aux: calc.aux.clone(),
            references: calc.references.clone(),
            auto_recalc: calc.auto_recalc,
            outputs: calc
                .outputs
                .iter()
                .filter_map(|o| o.column)
                .map(|c| (c, column_version(project, c)))
                .collect(),
        },
    })
}

/// The memo of a calculation: its fingerprint, its record, and, for a **manual**
/// calculation only, the content of its inputs at its last calculation (a cloned `Arc`, not
/// a copy as long as the column is not modified). Without it, a column rewritten
/// identically by a command (retyping the same values draws a fresh version)
/// would make stale a calculation whose inputs did not change.
struct CalcMemo {
    fingerprint: CalcFingerprint,
    seen: Vec<ColumnValues>,
    /// The calculation record at the last pass. Every gesture on the
    /// calculation itself (`UpdateCalculation`, a structural undo or redo)
    /// replaces the `Arc`; a row insertion or deletion, which only rewrites
    /// the columns, does not (#458). The output versions of the definition
    /// cannot tell the two apart: both move them.
    /// A mark written outside the pass (a refitted output, #448) also replaces
    /// it: `Trust` keeps that mark and only refreshes `seen`.
    record: Arc<Calculation>,
}

/// Is the content of each input the one that was seen?
fn same_contents(project: &Project, inputs: &[(NodeId, u64)], seen: &[ColumnValues]) -> bool {
    inputs.len() == seen.len()
        && inputs.iter().zip(seen).all(|((column, _), before)| {
            project
                .tree()
                .node(*column)
                .and_then(|n| n.as_column())
                .is_some_and(|c| c.values() == before)
        })
}

fn snapshot_inputs(project: &Project, inputs: &[(NodeId, u64)]) -> Vec<ColumnValues> {
    inputs
        .iter()
        .filter_map(|(column, _)| {
            project
                .tree()
                .node(*column)
                .and_then(|n| n.as_column())
                .map(|c| c.values().clone())
        })
        .collect()
}

enum CalcAction {
    Skip,
    /// The versions changed, not the content: the new ones are kept.
    Renumber,
    /// Trusts the data present (manual calculation never seen, or redefined):
    /// notes the fingerprint, calculates nothing.
    Trust,
    /// A manual calculation fed by a column the load pass rewrote (#556):
    /// marked out of date, memo noted.
    MarkNew,
    /// An input changed under a manual calculation.
    MarkStale,
    Recompute,
}

impl Recalculator {
    /// The rounds that follow the first formula pass: the followed transposed
    /// sheets catch up with their source (#463), then the calculations are
    /// walked in the order of their dependencies (the output of one can be the
    /// input of another); if one of the two wrote data, goes over the formulas
    /// again — which can read these columns — then starts over, within the
    /// limit of [`MAX_ROUNDS`]. A chain source formula → followed row →
    /// formula of another sheet → automatic analysis settles in one pass. With
    /// no calculation and no followed sheet in the project, costs nothing.
    fn run_rounds(&mut self, project: &mut Project, forced: Option<HashSet<NodeId>>) {
        let mut forced = forced;
        for _ in 0..MAX_ROUNDS {
            if self.should_stop() {
                return;
            }
            let mut changed = self.run_follows(project);
            if !project.tree().calculations().is_empty() {
                changed |= self.run_calculations(project, forced.take().as_ref());
            }
            if !changed {
                break;
            }
            self.run_formulas(project);
        }
        let present = project.tree().calculations();
        self.calc_memo.retain(|id, _| present.contains_key(id));
    }

    /// The follow step (#463): every transposed sheet whose box is checked
    /// catches up with its source (`Project::follow_transpose`), outside the
    /// history. A sheet whose source calculates from it is not followed (that
    /// is a loop; the formulas in the way are blanked by the formula pass), nor
    /// is one held since the file was opened. Returns `true` if a column was
    /// written.
    fn run_follows(&mut self, project: &mut Project) -> bool {
        self.follow_hold
            .retain(|sheet, _| project.tree().transpose_link(*sheet).is_some());
        let followed: Vec<NodeId> = project
            .tree()
            .transposes()
            .iter()
            .filter(|(_, link)| link.auto_recalc)
            .map(|(sheet, _)| *sheet)
            .collect();
        if followed.is_empty() {
            return false;
        }
        let looped: HashSet<NodeId> = project
            .tree()
            .columns_reading_followed_sheet()
            .into_values()
            .collect();
        let mut changed = false;
        for sheet in followed {
            if self.should_stop() {
                break;
            }
            if looped.contains(&sheet) {
                continue;
            }
            if let Some(held) = self.follow_hold.get(&sheet) {
                let unchanged = project
                    .tree()
                    .transpose_link(sheet)
                    .is_some_and(|link| link.current_inputs(project.tree()) == *held);
                if unchanged {
                    continue;
                }
                self.follow_hold.remove(&sheet);
            }
            // A source that cannot be followed (text, no x') is not an error
            // of the pass: the sheet keeps its numbers and stays out of date.
            changed |= project.follow_transpose(sheet).unwrap_or(false);
        }
        changed
    }

    /// One round over all calculations. Returns `true` if data changed.
    fn run_calculations(
        &mut self,
        project: &mut Project,
        forced: Option<&HashSet<NodeId>>,
    ) -> bool {
        // Who produces which column; a calculation depends on those whose output it reads.
        let mut producer: HashMap<NodeId, NodeId> = HashMap::new();
        for (&id, calc) in project.tree().calculations() {
            for column in calc.outputs.iter().filter_map(|o| o.column) {
                producer.insert(column, id);
            }
        }
        let mut edges: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
        for (&id, calc) in project.tree().calculations() {
            let deps = calc
                .input_columns()
                .into_iter()
                .filter_map(|c| producer.get(&c).copied())
                .filter(|&p| p != id)
                .collect();
            edges.insert(id, deps);
        }
        let (order, blocked) = topological_order(&edges);
        let mut blocked: HashSet<NodeId> = blocked.into_iter().collect();
        blocked.extend(calculations_in_a_cycle(project));

        let mut changed = false;
        for id in order {
            if blocked.contains(&id) {
                continue;
            }
            if self.should_stop() {
                return changed;
            }
            changed |=
                self.update_calculation(project, id, forced.is_some_and(|f| f.contains(&id)));
        }
        // A cycle (between calculations, or calculation → formula →
        // calculation) has no calculation order, and rerunning it would never
        // stabilize: they are flagged stale without touching them.
        for id in blocked {
            let _ = project.set_calculation_stale(id, Some(Staleness::Manual));
        }
        changed
    }

    /// Notes the fingerprint seen of `calc` (and the content of its inputs if it is manual).
    fn remember(
        &mut self,
        project: &Project,
        id: NodeId,
        calc: &Calculation,
        fingerprint: CalcFingerprint,
    ) {
        // The record is read back from the project: the command may have
        // replaced the one `calc` was cloned from.
        let Some(record) = project.tree().calculation(id).cloned() else {
            return;
        };
        // The content of the inputs is kept for a manual calculation, and for
        // an automatic one that the file made stale (`Manual`, or
        // `InputMissing` that `Trust` brings back to `Manual`): see
        // `update_calculation`.
        let waits_for_a_gesture = !calc.auto_recalc
            || matches!(
                calc.stale,
                Some(Staleness::Manual) | Some(Staleness::InputMissing)
            );
        let seen = if waits_for_a_gesture {
            snapshot_inputs(project, &fingerprint.inputs)
        } else {
            Vec::new()
        };
        self.calc_memo.insert(
            id,
            CalcMemo {
                fingerprint,
                seen,
                record,
            },
        );
    }

    fn update_calculation(&mut self, project: &mut Project, id: NodeId, force: bool) -> bool {
        let Some(calc) = project.tree().calculation(id).cloned() else {
            return false;
        };
        let fingerprint = match calc_fingerprint(project, &calc) {
            Ok(fingerprint) => fingerprint,
            Err(_missing) => {
                // A column read vanished: the last values stay, the calculation
                // is stale. Finding the column again (undo) restarts from
                // zero.
                let _ = project.set_calculation_stale(id, Some(Staleness::InputMissing));
                self.calc_memo.remove(&id);
                return false;
            }
        };
        let previous = self.calc_memo.get(&id);
        // First pass after a load, and an input that this very pass has just
        // rewritten (#556): the file's values do not match it.
        let fed_by_load_change = self.trust_loaded
            && previous.is_none()
            && fingerprint
                .inputs
                .iter()
                .any(|(column, _)| self.loaded_changed.contains(column));
        let action = if force {
            CalcAction::Recompute
        } else if fed_by_load_change {
            if calc.auto_recalc {
                CalcAction::Recompute
            } else {
                CalcAction::MarkNew
            }
        } else if self.trust_loaded && previous.is_none() {
            // First pass after a `Load`, in both modes (otherwise the `Full`
            // oracle would diverge): the file's values are authoritative.
            CalcAction::Trust
        } else if calc.auto_recalc {
            match (self.mode, previous) {
                (FormulaRecalc::Targeted, Some(p)) if p.fingerprint == fingerprint => {
                    CalcAction::Skip
                }
                // An automatic calculation marked `Manual` (read from a file
                // where it was stale or failed, A1 #316) waits for a gesture:
                // as long as the **content** of its inputs is the one it saw,
                // recalculating it would move it from `Manual` to `Failed` or
                // to "up to date" without anybody asking — and the full mode,
                // which used to rewrite the formula columns (hence their
                // versions) on every pass, diverged from the targeted one
                // (battery `b22`, latent before #321; harmless since #439). A real modification of an input
                // recalculates it like any automatic one.
                (_, Some(p))
                    if calc.stale == Some(Staleness::Manual)
                        && p.fingerprint.definition == fingerprint.definition
                        && p.fingerprint.inputs == fingerprint.inputs =>
                {
                    CalcAction::Skip
                }
                (_, Some(p))
                    if calc.stale == Some(Staleness::Manual)
                        && p.fingerprint.definition == fingerprint.definition
                        && same_contents(project, &fingerprint.inputs, &p.seen) =>
                {
                    CalcAction::Renumber
                }
                _ => CalcAction::Recompute,
            }
        } else {
            // A manual calculation does not obey the mode: its inputs are
            // compared by content, in both modes (see `CalcMemo`).
            match previous {
                None => CalcAction::Trust,
                // A replaced record is a gesture on the calculation. A changed
                // definition alone is not: rows inserted or deleted in the
                // sheet rewrite the output columns, hence their versions (#458).
                Some(p) if !Arc::ptr_eq(&p.record, &calc) => CalcAction::Trust,
                Some(p) if p.fingerprint.inputs == fingerprint.inputs => CalcAction::Skip,
                Some(p) if same_contents(project, &fingerprint.inputs, &p.seen) => {
                    CalcAction::Renumber
                }
                Some(_) => CalcAction::MarkStale,
            }
        };
        match action {
            CalcAction::Skip => false,
            CalcAction::Renumber => {
                if let Some(memo) = self.calc_memo.get_mut(&id) {
                    memo.fingerprint = fingerprint;
                }
                false
            }
            CalcAction::Trust => {
                if calc.stale == Some(Staleness::InputMissing) {
                    // The columns came back but nothing says the kept values
                    // correspond to them.
                    let _ = project.set_calculation_stale(id, Some(Staleness::Manual));
                }
                self.remember(project, id, &calc, fingerprint);
                false
            }
            CalcAction::MarkNew => {
                // A manual calculation fed by a column that changed at load:
                // marked out of date, values kept, until "Recalculate".
                if !matches!(calc.stale, Some(Staleness::Failed(_))) {
                    let _ = project.set_calculation_stale(id, Some(Staleness::Manual));
                }
                self.remember(project, id, &calc, fingerprint);
                false
            }
            CalcAction::MarkStale => {
                if !matches!(calc.stale, Some(Staleness::Failed(_))) {
                    let _ = project.set_calculation_stale(id, Some(Staleness::Manual));
                }
                // The memo keeps the content it saw, and moves to the current
                // record: the next pass must not take the marking itself for a
                // gesture.
                if let (Some(memo), Some(record)) =
                    (self.calc_memo.get_mut(&id), project.tree().calculation(id))
                {
                    memo.record = Arc::clone(record);
                }
                false
            }
            CalcAction::Recompute => {
                match compute(
                    project.tree(),
                    &calc.operation,
                    &calc.series,
                    calc.aux.as_ref(),
                    &calc.references,
                ) {
                    Ok(computed) => {
                        let changed = match project.refresh_calculation_from(id, computed) {
                            Ok(changed) => changed,
                            Err(_) => {
                                // An output refuses the result (type changed,
                                // protected column): say so, instead of
                                // memorizing a fingerprint and leaving the
                                // column frozen with no sign.
                                let _ = project.set_calculation_stale(
                                    id,
                                    Some(Staleness::Failed(AnalysisError::OutputUnwritable)),
                                );
                                self.remember(project, id, &calc, fingerprint);
                                return false;
                            }
                        };
                        // The after-write fingerprint: the one the next pass
                        // must find again if nobody touches it.
                        if let Some((after, fresh)) = project
                            .tree()
                            .calculation(id)
                            .cloned()
                            .and_then(|c| Some((calc_fingerprint(project, &c).ok()?, c)))
                        {
                            self.remember(project, id, &fresh, after);
                        }
                        changed
                    }
                    Err(ComputeError::MissingInput(_)) => {
                        let _ = project.set_calculation_stale(id, Some(Staleness::InputMissing));
                        self.calc_memo.remove(&id);
                        false
                    }
                    Err(ComputeError::Analysis(error)) => {
                        // The last valid values stay; no new attempt as long
                        // as no input changes.
                        let _ = project.set_calculation_stale(id, Some(Staleness::Failed(error)));
                        self.remember(project, id, &calc, fingerprint);
                        false
                    }
                }
            }
        }
    }
}

/// The calculations caught in a loop that crosses formula columns: the output
/// of a calculation feeds a formula that feeds (step by step) an input of the
/// same calculation. A loop made of formulas alone is already handled by
/// `recalc_sheet` (`NaN` columns); here we look for those that go through a
/// calculation — the full graph minus the graph of the formulas.
fn calculations_in_a_cycle(project: &Project) -> HashSet<NodeId> {
    let tree = project.tree();
    let mut formula_edges: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
    for (sheet, node) in tree.iter() {
        if !node.kind().is_worksheet() {
            continue;
        }
        let Ok(columns) = tree.children(sheet) else {
            continue;
        };
        for &id in columns {
            let deps = formula_edges.entry(id).or_default();
            let source = tree
                .node(id)
                .and_then(|n| n.as_column())
                .and_then(|c| c.meta().formula.clone());
            if let Some((source, Ok(formula))) = source
                .as_ref()
                .map(|source| (source, ColumnFormula::compile(source)))
            {
                // The columns the formula reads where they must be, in any
                // sheet (#403), and the X paired with the columns whose X it
                // reads (#402).
                deps.extend(tree.formula_inputs(id, source, &formula).dependencies());
            }
        }
    }
    let mut full_edges = formula_edges.clone();
    for calc in tree.calculations().values() {
        let inputs = calc.input_columns();
        for output in calc.outputs.iter().filter_map(|o| o.column) {
            full_edges
                .entry(output)
                .or_default()
                .extend(inputs.iter().copied());
        }
    }
    let (_, blocked_full) = topological_order(&full_edges);
    let (_, blocked_formulas) = topological_order(&formula_edges);
    tree.calculations()
        .iter()
        .filter(|(_, calc)| {
            calc.outputs
                .iter()
                .filter_map(|o| o.column)
                .any(|c| blocked_full.contains(&c) && !blocked_formulas.contains(&c))
        })
        .map(|(id, _)| *id)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use stokesforge_core::{Column, ColumnMeta, ColumnType, ColumnValues};

    use super::*;

    /// Numeric cells of a column; `None` for what is not numeric (the "---" of
    /// a formula column not yet calculated).
    fn numbers(project: &Project, column: NodeId) -> Vec<Option<f64>> {
        let column = project
            .tree()
            .node(column)
            .and_then(|n| n.as_column())
            .expect("column");
        match column.values() {
            ColumnValues::Float(values) => values.iter().map(|v| Some(*v)).collect(),
            ColumnValues::Mixed(cells) => cells
                .iter()
                .map(|cell| match cell {
                    stokesforge_core::MixedCell::Number(v) => Some(*v),
                    _ => None,
                })
                .collect(),
        }
    }

    fn values_of(expected: &[f64]) -> Vec<Option<f64>> {
        expected.iter().map(|v| Some(*v)).collect()
    }

    /// `A [1,2,3]` then `B = A*2`, `C = B+1`, `D = C+1` (a chain: each column
    /// waits for the previous one).
    fn chain() -> (Project, [NodeId; 3]) {
        let mut project = Project::new("Demo").expect("project");
        let root = project.root();
        project.add_workbook(root, Some("Book1")).expect("workbook");
        let sheet = project.resolve_path("[Book1]Sheet1").expect("sheet");
        project
            .add_column(sheet, None, Some("A"), Column::from_f64(&[1.0, 2.0, 3.0]))
            .expect("A");
        let mut formulas = Vec::new();
        for (name, text) in [("B", "A*2"), ("C", "B+1"), ("D", "C+1")] {
            let column = project
                .add_column(sheet, None, Some(name), Column::new(ColumnType::Numeric))
                .expect("column");
            let formula = project
                .tree()
                .formula_from_letters(column, text)
                .expect("formula entered");
            project
                .set_column_meta(
                    column,
                    ColumnMeta {
                        formula: Some(formula),
                        ..Default::default()
                    },
                )
                .expect("formula");
            formulas.push(column);
        }
        (project, [formulas[0], formulas[1], formulas[2]])
    }

    fn version(project: &Project, column: NodeId) -> u64 {
        column_version(project, column).expect("version")
    }

    /// #239: the stop falls between two columns. What was written stays, the
    /// rest waits; the next pass completes without rewriting what is already
    /// written (the memo stayed correct) and ends up at the complete result.
    #[test]
    fn a_stop_between_two_columns_leaves_a_state_that_the_next_pass_completes() {
        let (mut project, [c, d, e]) = chain();
        let polls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&polls);
        let mut recalc = Recalculator::new(FormulaRecalc::Targeted);
        // 1st check: before the sheet; 2nd: before C; 3rd: before D.
        let completed = recalc.run_interruptible(&mut project, move || {
            counter.fetch_add(1, Ordering::SeqCst) + 1 >= 3
        });
        assert!(!completed, "the pass should have been interrupted");
        assert_eq!(
            numbers(&project, c),
            values_of(&[2.0, 4.0, 6.0]),
            "C is written"
        );
        assert!(
            numbers(&project, d).iter().all(Option::is_none)
                && numbers(&project, e).iter().all(Option::is_none),
            "D and E were not reached"
        );
        let c_version = version(&project, c);
        assert_eq!(recalc.evaluations(), 1, "only C was evaluated");

        recalc.run(&mut project);
        assert_eq!(numbers(&project, d), values_of(&[3.0, 5.0, 7.0]));
        assert_eq!(numbers(&project, e), values_of(&[4.0, 6.0, 8.0]));
        // The version cannot tell any more (a pass that finds the same content
        // keeps it, #439): the count does. D and E only.
        assert_eq!(
            recalc.evaluations(),
            3,
            "C, already up to date, is not evaluated again"
        );
        assert_eq!(version(&project, c), c_version);
    }

    /// Witness: without a stop request, the interruptible pass runs to the end.
    #[test]
    fn without_a_stop_the_interruptible_pass_runs_to_the_end() {
        let (mut project, [_, _, e]) = chain();
        let mut recalc = Recalculator::new(FormulaRecalc::Targeted);
        assert!(recalc.run_interruptible(&mut project, || false));
        assert_eq!(numbers(&project, e), values_of(&[4.0, 6.0, 8.0]));
    }
}
