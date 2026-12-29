//! Workspace tooling: `cargo xtask <command>`.
//!
//! External tools (`cargo`, `node`, `curl`) are invoked through `std::process::Command`.

mod corpus;
mod perf;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  ci        fmt --check, clippy -D warnings, test, wasm clippy (stops at the first failure)
  wasm      cargo clippy --target wasm32-unknown-unknown -D warnings for the engine crates
  manifest  kition-base's tools/check-manifest.mjs on kit.json (needs node and a kition-base
            checkout: KITION_BASE_DIR, or ../kition-base beside this repository)
  corpus    fetch the round-trip corpus (tools/xtask/corpus.json) into corpus/ by commit
  round-trip
            the round-trip suite on the corpus and the synthetic edges
  perf      the note's timings on 1 MB in a release build (docs/features/performance.md)
  eval [options]
            the real-model layer: eval cases (maintainers only; kition-base tools/eval-cases.mjs)
";

/// The crates the page's WebAssembly engine is built from.
const WASM_CRATES: &[&str] =
    &["kition-note-markdown-file", "kition-note-kdm", "kition-note-markdown", "kition-note-edit", "kition-note-check", "kition-note-kit"];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("ci") => ci(),
        Some("eval") => {
            let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
            eval(&rest)
        }
        Some("wasm") => wasm(),
        Some("manifest") => manifest(),
        Some("corpus") => corpus::corpus(),
        Some("round-trip") => corpus::round_trip(),
        Some("perf") => perf::perf(),
        Some("perf-measure") => {
            println!("Machine: {}\n", perf::machine());
            perf::measure()
        }
        Some("-h" | "--help" | "help") | None => {
            print!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command `{other}`\n\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The workspace root (two levels above the xtask crate, `tools/xtask`).
fn root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir.parent().and_then(Path::parent).map_or_else(|| manifest_dir.to_path_buf(), Path::to_path_buf)
}

fn cargo() -> Command {
    let mut command = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    command.current_dir(root());
    command
}

fn run(mut command: Command, what: &str) -> Result<(), String> {
    eprintln!("$ {what}");
    let status = command.status().map_err(|error| format!("{what}: failed to spawn: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("{what}: exited with {status}")) }
}

fn cargo_step(args: &[&str]) -> Result<(), String> {
    let mut command = cargo();
    command.args(args);
    run(command, &format!("cargo {}", args.join(" ")))
}

fn wasm() -> Result<(), String> {
    let mut args = vec!["clippy", "--target", "wasm32-unknown-unknown"];
    for name in WASM_CRATES {
        args.extend(["-p", name]);
    }
    args.extend(["--", "-D", "warnings"]);
    cargo_step(&args)
}

fn manifest() -> Result<(), String> {
    let base = std::env::var_os("KITION_BASE_DIR").map(PathBuf::from).unwrap_or_else(|| root().join("..").join("kition-base"));
    let tool = base.join("tools").join("check-manifest.mjs");
    if !tool.is_file() {
        return Err(format!("no {} (set KITION_BASE_DIR to a kition-base checkout)", tool.display()));
    }
    let mut command = Command::new("node");
    command.current_dir(root()).arg(tool).arg("kit.json");
    run(command, "node <kition-base>/tools/check-manifest.mjs kit.json")
}

fn ci() -> Result<(), String> {
    type Step = (&'static str, fn() -> Result<(), String>);
    let steps: [Step; 4] = [
        ("fmt", || cargo_step(&["fmt", "--all", "--", "--check"])),
        ("clippy", || cargo_step(&["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])),
        ("test", || cargo_step(&["test", "--workspace"])),
        ("wasm", wasm),
    ];
    let mut done = Vec::new();
    for (name, step) in steps {
        eprintln!("\n=== ci: {name} ===");
        if let Err(error) = step() {
            println!("\nCI summary:");
            for passed in &done {
                println!("  ok    {passed}");
            }
            println!("  FAIL  {name}: {error}");
            return Err(format!("ci failed at `{name}`"));
        }
        done.push(name);
    }
    println!("\nCI summary: all {} steps passed ({})", done.len(), done.join(", "));
    Ok(())
}

/// `cargo xtask eval …`: this repository's real-model `layer: eval` cases, run by kition-base's
/// `tools/eval-cases.mjs` (KITION_BASE_DIR, or ../kition-base beside this repository). Only a
/// maintainer starts it; it asks at the terminal before calling any model. `--dry-run`
/// calls none.
fn eval(args: &[&str]) -> Result<(), String> {
    let root = root();
    let base = std::env::var_os("KITION_BASE_DIR").map(PathBuf::from).unwrap_or_else(|| root.join("..").join("kition-base"));
    let status = Command::new("node")
        .arg(base.join("tools").join("eval-cases.mjs"))
        .arg("--repo")
        .arg(&root)
        .args(args)
        .status()
        .map_err(|e| format!("could not start node: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("eval cases: {status}")) }
}
