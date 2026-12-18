//! The headless CLI: no interface, so usable in batch. The single
//! `import` command reads instrument files with a template (chosen
//! from the file, or named) and writes a `.stf` project. `run` executes a script in a session and saves its result.
//!
//! ```text
//! stokesforge-cli import [--recipe NAME] [--layout per-file|side-by-side|shared-x]
//!                   [--out project.stf] FILE...   # FILE: text, or Origin .opj/.opju
//! stokesforge-cli recipes            # lists the saved templates
//! stokesforge-cli run [--project input.stf] [--out output.stf] script.pyst
//! ```
//!
//! For `import`, the project is built directly (fresh `Project`, `stokesforge-core`
//! primitives): no session and no history, it is the construction of a
//! project before any edit (see `docs/invariants.md` §1). The conversion of
//! files into columns is the application's, `stokesforge-importer`. An Origin
//! project (`.opj`) is recognised by its extension or its content: one
//! workbook per book, one sheet per `Data` sheet, `--recipe` and `--layout`
//! do not apply to it.
//! `run` starts a session without a window: pyst keeps the same actor, commands
//! and undo as in the console. The script runs in a Python process (the uv-managed
//! one of the extensions, or `STOKESFORGE_SCRIPT_PYTHON`, #639). The output file is
//! saved only after a successful run.

use std::io::Write;
use std::path::PathBuf;

use stokesforge_core::Project;
use stokesforge_import::{recipe_for_file, FilesLayout, RecipeStore};

const USAGE: &str = "usage:
  stokesforge-cli import [--recipe NAME] [--layout per-file|side-by-side|shared-x] [--out project.stf] FILE...
      (an Origin .opj or .opju file is imported book by book, Data sheets only; --recipe and --layout do not apply to it)
  stokesforge-cli recipes
  stokesforge-cli run [--project input.stf] [--out output.stf] SCRIPT.pyst\n  stokesforge-cli --version";

/// The warning (English, stderr) about what a read discarded, `None`
/// for a clean file (#309).
fn discarded_warning(
    path: &std::path::Path,
    report: &stokesforge_persistence::LoadReport,
) -> Option<String> {
    if report.is_clean() {
        return None;
    }
    let calculations = report.discarded_calculations.len();
    let corrections = report.discarded_corrections.len();
    Some(format!(
        "warning: {}: {calculations} calculation(s) and {corrections} correction record(s) were discarded",
        path.display()
    ))
}

/// Runs the command line `args` (without the program name), writing
/// the results to `out`. `Err`: a message for standard error (non-zero
/// exit code).
pub fn run(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None => writeln!(
            out,
            "stokesforge-cli: nothing to do without a command.\n{USAGE}"
        )
        .map_err(|err| err.to_string()),
        Some("recipes") => {
            for recipe in RecipeStore::load().recipes() {
                writeln!(out, "{}", recipe.name).map_err(|err| err.to_string())?;
            }
            Ok(())
        }
        Some("import") => import(&args[1..], out),
        Some("run") => run_script(&args[1..], out),
        Some("--version" | "-V") => writeln!(out, "stokesforge-cli {}", env!("CARGO_PKG_VERSION"))
            .map_err(|err| err.to_string()),
        Some("--help" | "help") => writeln!(out, "{USAGE}").map_err(|err| err.to_string()),
        Some(other) => Err(format!("unknown command \"{other}\"\n{USAGE}")),
    }
}

/// "1 column", "2 columns".
fn counted(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("{count} {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

struct ImportArgs {
    recipe: Option<String>,
    layout: Option<FilesLayout>,
    output: Option<PathBuf>,
    files: Vec<PathBuf>,
}

fn parse_import_args(args: &[String]) -> Result<ImportArgs, String> {
    let mut parsed = ImportArgs {
        recipe: None,
        layout: None,
        output: None,
        files: Vec::new(),
    };
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} expects a value\n{USAGE}"))
        };
        match arg.as_str() {
            "--recipe" => parsed.recipe = Some(value("--recipe")?),
            "--out" => parsed.output = Some(PathBuf::from(value("--out")?)),
            "--layout" => {
                parsed.layout = Some(match value("--layout")?.as_str() {
                    "per-file" => FilesLayout::SheetPerFile,
                    "side-by-side" => FilesLayout::SideBySide,
                    "shared-x" => FilesLayout::SharedX,
                    other => return Err(format!("unknown layout \"{other}\"\n{USAGE}")),
                });
            }
            flag if flag.starts_with("--") => {
                return Err(format!("unknown option \"{flag}\"\n{USAGE}"))
            }
            file => parsed.files.push(PathBuf::from(file)),
        }
    }
    if parsed.files.is_empty() {
        return Err(format!("no file to import\n{USAGE}"));
    }
    Ok(parsed)
}

fn import(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let args = parse_import_args(args)?;
    let store = RecipeStore::load();
    let named = match &args.recipe {
        Some(name) => Some(
            store
                .recipes()
                .iter()
                .find(|recipe| &recipe.name == name)
                .cloned()
                .ok_or_else(|| {
                    if store.recipes().is_empty() {
                        return format!("unknown template \"{name}\" (no saved template)");
                    }
                    let known: Vec<&str> =
                        store.recipes().iter().map(|r| r.name.as_str()).collect();
                    format!("unknown template \"{name}\" (known: {})", known.join(", "))
                })?,
        ),
        None => None,
    };
    // One template per file: the one named, otherwise the template whose
    // conditions the file meets, otherwise the detector (the same choice as
    // the application and `pyst.import_file`). An Origin project has no template.
    let mut items = Vec::new();
    let mut origin_files = Vec::new();
    let mut partial_files: Vec<String> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    for path in &args.files {
        let bytes = std::fs::read(path).ok();
        let is_origin = stokesforge_importer::is_origin_path(path)
            || bytes
                .as_deref()
                .is_some_and(stokesforge_importer::is_origin_bytes);
        if is_origin {
            match stokesforge_importer::read_origin_file(path) {
                Ok(project) => {
                    if project.partial {
                        partial_files.push(path.display().to_string());
                    }
                    origin_files.push((path, project));
                }
                Err(failure) => refused.push(failure.to_string()),
            }
            continue;
        }
        let mut recipe = match &named {
            Some(recipe) => recipe.clone(),
            None => {
                let chosen = std::fs::read(path)
                    .map_err(|err| err.to_string())
                    .and_then(|bytes| {
                        recipe_for_file(&store, path, &bytes, None).map_err(|err| err.to_string())
                    });
                match chosen {
                    Ok(chosen) => chosen.recipe,
                    // A file nobody can read (missing, NMR, binary) is skipped
                    // and reported; the others go on.
                    Err(message) => {
                        refused.push(format!("{}: {message}", path.display()));
                        continue;
                    }
                }
            }
        };
        if let Some(layout) = args.layout {
            recipe.files_layout = layout;
        }
        items.extend(stokesforge_importer::import_items(path, &recipe));
    }
    let failures: Vec<String> = refused
        .into_iter()
        .chain(
            items
                .iter()
                .filter_map(|item| item.table.as_ref().err())
                .map(ToString::to_string),
        )
        .collect();
    let layout = items
        .iter()
        .find(|item| item.table.is_ok())
        .map_or(FilesLayout::SheetPerFile, |item| item.recipe.files_layout);
    let plans = stokesforge_importer::plan_import(&items, layout);
    // The formulas of an Origin project are set when they give Origin's values;
    // any other formula column keeps its values (#556). Never a question.
    let origin_plans: Vec<_> = origin_files
        .iter()
        .map(|(_, project)| {
            stokesforge_importer::plan_origin_import_formulas(
                project,
                &stokesforge_importer::default_origin_selection(project),
            )
        })
        .collect();
    if plans.is_empty() && origin_plans.iter().all(|plan| plan.plan.books.is_empty()) {
        let reasons: Vec<&str> = failures.iter().map(String::as_str).collect();
        return Err(format!("nothing to import: {}", reasons.join(" ; ")));
    }

    let mut project = Project::new("Import").map_err(|err| err.to_string())?;
    let root = project.root();
    let mut column_count = 0usize;
    let mut sheet_count = plans.len();
    let text_book = if plans.is_empty() {
        None
    } else {
        Some(
            project
                .add_empty_workbook(root, Some("Import"))
                .map_err(|err| err.to_string())?,
        )
    };
    for plan in &plans {
        let book = text_book.expect("a book exists when there is a plan");
        let sheet = project
            .add_worksheet(book, Some(&plan.name))
            .or_else(|_| project.add_worksheet(book, None))
            .map_err(|err| err.to_string())?;
        for &planned in &plan.columns {
            if let Some(column) = stokesforge_importer::make_import_column(&items, planned, 0) {
                project
                    .add_column(sheet, None, None, column)
                    .map_err(|err| err.to_string())?;
                column_count += 1;
            }
        }
        let recipe = &items[plan.items[0]].recipe.name;
        writeln!(
            out,
            "worksheet \"{}\": {}, template \"{recipe}\"",
            plan.name,
            counted(plan.columns.len(), "column")
        )
        .map_err(|err| err.to_string())?;
    }
    for ((_, origin), import) in origin_files.iter().zip(&origin_plans) {
        let mut located = std::collections::BTreeMap::new();
        for book_plan in &import.plan.books {
            // Like the sheets: a name the project refuses keeps an automatic one.
            let book = project
                .add_empty_workbook(root, Some(&book_plan.name))
                .or_else(|_| project.add_empty_workbook(root, None))
                .map_err(|err| err.to_string())?;
            for sheet_plan in &book_plan.sheets {
                let sheet = project
                    .add_worksheet(book, Some(&sheet_plan.name))
                    .or_else(|_| project.add_worksheet(book, None))
                    .map_err(|err| err.to_string())?;
                for planned in &sheet_plan.columns {
                    let Some(column) = stokesforge_importer::make_origin_import_column(
                        origin,
                        planned,
                        &import.decision,
                    ) else {
                        continue;
                    };
                    let id = project
                        .add_column(sheet, None, None, column)
                        .map_err(|err| err.to_string())?;
                    located.insert(planned.key(), (id, sheet));
                    column_count += 1;
                }
                sheet_count += 1;
                writeln!(
                    out,
                    "worksheet \"{}\" of Origin book \"{}\": {}",
                    sheet_plan.name,
                    book_plan.name,
                    counted(sheet_plan.columns.len(), "column")
                )
                .map_err(|err| err.to_string())?;
            }
        }
        let mut set = 0usize;
        for key in &import.decision.set {
            let Some(stokesforge_importer::PlannedFormula {
                verdict: stokesforge_importer::FormulaVerdict::Translated(pieces),
                ..
            }) = import.formulas.get(key)
            else {
                continue;
            };
            let Some(&(column, sheet)) = located.get(key) else {
                continue;
            };
            let locate = |k: stokesforge_importer::OriginColumnKey| located.get(&k).copied();
            let Some(formula) = stokesforge_importer::build_column_formula(pieces, sheet, &locate)
            else {
                continue;
            };
            let mut meta = project
                .tree()
                .node(column)
                .and_then(|node| node.as_column())
                .map(|column| column.meta().clone())
                .unwrap_or_default();
            meta.formula = Some(formula);
            project
                .set_column_meta(column, meta)
                .map_err(|err| err.to_string())?;
            set += 1;
        }
        if set + import.decision.kept.len() > 0 {
            writeln!(
                out,
                "formulas: {} set, {} kept as values",
                set,
                import.decision.kept.len()
            )
            .map_err(|err| err.to_string())?;
        }
    }
    for failure in &failures {
        writeln!(out, "skipped: {failure}").map_err(|err| err.to_string())?;
    }
    for path in &partial_files {
        writeln!(
            out,
            "{path}: part of the file could not be read; long names, units and X/Y roles may be missing"
        )
        .map_err(|err| err.to_string())?;
    }
    writeln!(
        out,
        "{}, {}",
        counted(sheet_count, "worksheet"),
        counted(column_count, "column")
    )
    .map_err(|err| err.to_string())?;
    if let Some(path) = &args.output {
        stokesforge_persistence::save(&project, path).map_err(|err| err.to_string())?;
        writeln!(out, "project written: {}", path.display()).map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn run_script(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let mut input = None;
    let mut output = None;
    let mut script = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--project" | "--out" => {
                let value = iter
                    .next()
                    .ok_or_else(|| format!("{arg} expects a value\n{USAGE}"))?;
                if arg == "--project" {
                    input = Some(PathBuf::from(value));
                } else {
                    output = Some(PathBuf::from(value));
                }
            }
            "--" => {
                for arg in iter.by_ref() {
                    if script.replace(PathBuf::from(arg)).is_some() {
                        return Err("run expects exactly one script file".into());
                    }
                }
            }
            option if option.starts_with("--") => {
                return Err(format!("unknown option \"{option}\"\n{USAGE}"))
            }
            path => {
                if script.replace(PathBuf::from(path)).is_some() {
                    return Err("run expects exactly one script file".into());
                }
            }
        }
    }
    let path = script.ok_or_else(|| format!("run expects a script file\n{USAGE}"))?;
    // Fail before loading anything when the file is missing; the engine reads
    // it again on its own thread (#552).
    std::fs::metadata(&path)
        .map_err(|err| format!("cannot read script {}: {err}", path.display()))?;
    let project = match input {
        Some(path) => {
            let (project, _, report) =
                stokesforge_persistence::load_with_report(&path).map_err(|err| err.to_string())?;
            // What the read discarded is reported on stderr (#309): the
            // script runs anyway, without error.
            if let Some(warning) = discarded_warning(&path, &report) {
                eprintln!("{warning}");
            }
            project
        }
        None => Project::new("Script").map_err(|err| err.to_string())?,
    };
    let actor =
        stokesforge_session::Session::spawn(project, None).map_err(|err| err.to_string())?;
    let session = actor.handle();
    let engine = stokesforge_script::host::ScriptEngine::spawn(
        session.clone(),
        script_python()?.inherit_stderr(),
    )
    .map_err(|err| err.to_string())?;
    let outcome = engine.run_file(&path).map_err(|err| match err {
        stokesforge_script::host::ScriptError::ReadFile { path, source } => {
            format!("cannot read script {}: {source}", path.display())
        }
        other => other.to_string(),
    })?;
    engine.shutdown().map_err(|err| err.to_string())?;
    out.write_all(outcome.stdout.as_bytes())
        .map_err(|err| err.to_string())?;
    std::io::stderr()
        .write_all(outcome.stderr.as_bytes())
        .map_err(|err| err.to_string())?;
    if let Some(error) = outcome.error {
        return Err(error);
    }
    if outcome.interrupted {
        return Err("script interrupted".into());
    }
    if let Some(path) = output {
        session.save(&path).map_err(|err| err.to_string())?;
        writeln!(out, "saved {}", path.display()).map_err(|err| err.to_string())?;
    }
    actor.shutdown().map_err(|err| err.to_string())?;
    Ok(())
}

/// Where the script runs: the interpreter named by `STOKESFORGE_SCRIPT_PYTHON`
/// (an absolute path; the tests use it), else the one of the default uv
/// environment (numpy and scipy), prepared on first use and shared with the
/// application's console and the extensions without a PEP 723 block.
fn script_python() -> Result<stokesforge_script::host::ScriptPython, String> {
    let root = stokesforge_import::config_dir::python_dir()
        .ok_or_else(|| "no folder for the Python environment of the scripts".to_owned())?;
    let logs = root.join("logs");
    std::fs::create_dir_all(&logs)
        .map_err(|err| format!("cannot create {}: {err}", logs.display()))?;
    let log = logs.join("script.log");
    let runtime = root.join("runtime");
    let explicit = std::env::var_os("STOKESFORGE_SCRIPT_PYTHON")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let python = match explicit {
        Some(python) => python,
        None => {
            let uv = stokesforge_extensions::environment::find_uv().ok_or_else(|| {
                format!(
                    "uv was not found: set {} to its absolute path, or put it next to the executable",
                    stokesforge_extensions::environment::UV_VARIABLE
                )
            })?;
            stokesforge_extensions::environment::UvEnvironment::new(uv, &root)
                .with_python_dist(stokesforge_extensions::environment::find_python_dist())
                .prepare_default(&log)?
        }
    };
    Ok(stokesforge_script::host::ScriptPython::new(
        python, runtime, log,
    ))
}
