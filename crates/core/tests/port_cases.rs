//! Runs every recorded call of TcNo's functions against the Rust functions.
//!
//! `cases/<unit>.linux.jsonl` and `cases/<unit>.windows.jsonl` run only on their own system, and
//! `cases/<unit>.jsonl` runs on both. `port/README.md` tells how to record and how to add a unit.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

use serde_json::Value;

/// Makes one test for each unit.
macro_rules! units {
    ($($unit:ident)*) => {
        const UNITS: &[&str] = &[$(stringify!($unit)),*];
        $(
            #[test]
            fn $unit() {
                run_unit(stringify!($unit), $unit::call);
            }
        )*
    };
}
#[path = "port_cases/accounts.rs"]
mod accounts;
#[path = "port_cases/environment.rs"]
mod environment;
#[path = "port_cases/files.rs"]
mod files;
#[path = "port_cases/folder.rs"]
mod folder;
#[path = "port_cases/fsutil.rs"]
mod fsutil;
#[path = "port_cases/import_index.rs"]
mod import_index;
#[path = "port_cases/import_mod.rs"]
mod import_mod;
#[path = "port_cases/import_riot.rs"]
mod import_riot;
#[path = "port_cases/installation.rs"]
mod installation;
#[path = "port_cases/lnk.rs"]
mod lnk;
#[path = "port_cases/paths.rs"]
mod paths;
#[path = "port_cases/recipe_catalog.rs"]
mod recipe_catalog;
#[path = "port_cases/recipe_clear.rs"]
mod recipe_clear;
#[path = "port_cases/recipe_epic.rs"]
mod recipe_epic;
#[path = "port_cases/recipe_install.rs"]
mod recipe_install;
#[path = "port_cases/recipe_launcher_data.rs"]
mod recipe_launcher_data;
#[path = "port_cases/recipe_leveldb.rs"]
mod recipe_leveldb;
#[path = "port_cases/recipe_overrides.rs"]
mod recipe_overrides;
#[path = "port_cases/recipe_pictures.rs"]
mod recipe_pictures;
#[path = "port_cases/recipe_registry_dump.rs"]
mod recipe_registry_dump;
#[path = "port_cases/recipe_restore.rs"]
mod recipe_restore;
#[path = "port_cases/recipe_riot.rs"]
mod recipe_riot;
#[path = "port_cases/recipe_save.rs"]
mod recipe_save;
#[path = "port_cases/recipe_select.rs"]
mod recipe_select;
#[path = "port_cases/recipe_session_paths.rs"]
mod recipe_session_paths;
#[path = "port_cases/recipe_sqlite.rs"]
mod recipe_sqlite;
#[path = "port_cases/recipe_transforms.rs"]
mod recipe_transforms;
#[path = "port_cases/recipe_unique_id.rs"]
mod recipe_unique_id;
#[path = "port_cases/recipe_variables.rs"]
mod recipe_variables;
#[path = "port_cases/registry.rs"]
mod registry;
#[path = "port_cases/safe_delete.rs"]
mod safe_delete;
#[path = "port_cases/steam_login_users.rs"]
mod steam_login_users;
#[path = "port_cases/steam_process.rs"]
mod steam_process;
#[path = "port_cases/steam_root.rs"]
mod steam_root;
#[path = "port_cases/steam_vdf.rs"]
mod steam_vdf;
#[path = "port_cases/vault.rs"]
mod vault;

units! {
    accounts
    fsutil
    import_index
    import_mod
    import_riot
    lnk
    paths
    recipe_catalog
    recipe_launcher_data
    recipe_clear
    recipe_epic
    recipe_install
    recipe_leveldb
    recipe_overrides
    recipe_pictures
    recipe_registry_dump
    recipe_restore
    recipe_riot
    recipe_save
    recipe_select
    recipe_session_paths
    recipe_sqlite
    recipe_transforms
    recipe_variables
    recipe_unique_id
    registry
    safe_delete
    steam_login_users
    steam_process
    steam_root
    steam_vdf
    vault
}

/// What a function returned, or the text of its error.
type Answer = Result<Value, String>;

/// Calls the Rust function that stands for a function of TcNo. `None` if there is no such function
/// or the number of arguments is wrong.
type Call = fn(function: &str, args: &[Value]) -> Option<Answer>;

// Cargo starts tests in the folder of the package. The sandbox does the same, but its absolute path
// is another one.
const CASES: &str = "tests/cases";

const SHOWN_DIFFERENCES: usize = 20;

#[test]
fn every_recording_belongs_to_a_unit() {
    for entry in std::fs::read_dir(CASES).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let unit = name.split('.').next().unwrap();
        assert!(
            UNITS.contains(&unit),
            "{name} is never compared: add `{unit}` to `units!`"
        );
    }
}

fn run_unit(unit: &str, call: Call) {
    let files = [
        format!("{unit}.jsonl"),
        format!("{unit}.{}.jsonl", std::env::consts::OS),
    ];
    let files: Vec<_> = files
        .iter()
        .filter(|file| Path::new(CASES).join(file).exists())
        .collect();
    assert!(
        !files.is_empty(),
        "no recording of `{unit}` for this system"
    );
    for file in files {
        run_file(file, call);
    }
}

/// More cases at once would not make Wine faster.
const AT_ONCE: usize = 8;

fn run_file(file: &str, call: Call) {
    let text = std::fs::read_to_string(Path::new(CASES).join(file)).unwrap();
    let lines: Vec<_> = text.lines().zip(1..).collect();
    let run = |(line, number): &(&str, usize)| run_case(&format!("{file}:{number}"), line, call);
    let results = std::thread::scope(|scope| {
        let parts = lines.chunks(lines.len().div_ceil(AT_ONCE).max(1));
        let threads: Vec<_> = parts
            .map(|part| scope.spawn(move || part.iter().map(run).collect::<Vec<_>>()))
            .collect();
        let results = threads.into_iter().map(|thread| thread.join());
        results.collect::<Result<Vec<_>, _>>()
    });
    let results = results.expect("a case has made its thread panic");

    let mut counts = BTreeMap::<String, usize>::new();
    let mut differences = Vec::new();
    for (function, difference) in results.into_iter().flatten() {
        *counts.entry(function).or_default() += 1;
        differences.extend(difference);
    }

    let total: usize = counts.values().sum();
    assert!(total > 0, "{file} is empty");
    // Not `eprintln!`, because Cargo hides what a passing test prints with it.
    let mut terminal = std::io::stderr();
    writeln!(
        terminal,
        "{file}: {} of {total} cases match {counts:?}",
        total - differences.len()
    )
    .unwrap();
    assert!(
        differences.is_empty(),
        "{} of {total} cases differ from TcNo:\n{}",
        differences.len(),
        differences[..differences.len().min(SHOWN_DIFFERENCES)].join("\n")
    );
}

/// The name of the function, and what is different.
fn run_case(place: &str, line: &str, call: Call) -> (String, Option<String>) {
    let case = Case::read(line).unwrap_or_else(|problem| panic!("{place}: {problem}"));
    let Some(answer) = call(&case.function, &case.args) else {
        panic!(
            "{place}: no Rust function for this call of {}",
            case.function
        );
    };
    let difference = (answer != case.expected).then(|| {
        format!(
            "{place}: {}({})\n    TcNo: {:?}\n    Rust: {answer:?}",
            case.function,
            Value::from(case.args),
            case.expected,
        )
    });
    (case.function, difference)
}

struct Case {
    function: String,
    args: Vec<Value>,
    expected: Answer,
}

impl Case {
    fn read(line: &str) -> Result<Self, String> {
        let Ok(Value::Object(mut fields)) = serde_json::from_str(line) else {
            return Err("not a JSON object".into());
        };
        let (Some(Value::String(function)), Some(Value::Array(args))) =
            (fields.remove("fn"), fields.remove("args"))
        else {
            return Err("`fn` or `args` is missing".into());
        };
        let expected = match (fields.remove("ok"), fields.remove("error")) {
            (Some(result), None) => Ok(result),
            (None, Some(Value::String(error))) => Err(error),
            _ => return Err("needs either `ok` or `error`".into()),
        };
        // Where the case comes from, and a mark that rust-anything also looked for changed
        // arguments and printed text. If there were any, other fields hold them.
        fields.remove("from");
        fields.remove("post");
        if let Some(field) = fields.keys().next() {
            return Err(format!("this test does not compare `{field}` yet"));
        }
        Ok(Self {
            function,
            args,
            expected,
        })
    }
}
