//! A spike, not part of the product: what a model looks like beside what
//! the traces saw, with nothing changed in the core.
//!
//! ```bash
//! bazel run //cli/spike:ground -- examples/shop.c4 cli/spike/shop/bindings.c4 \
//!     --traces cli/spike/shop/traces.json -o cli/spike/shop/observed.c4
//! ```
//!
//! reads the model and the calls a tracing backend counted between
//! services, and writes a `.c4` file to read with the model: see
//! `write.rs` for what is in it, `witness.rs` for how it is worked out.

mod witness;
mod write;

use c4_model::{Source, load};
use witness::Call;

struct Args {
    /// The model's files, each named.
    model: Vec<String>,
    traces: String,
    /// Where to write; nowhere given, to stdout.
    out: Option<String>,
}

fn args(args: &[String]) -> Result<Args, String> {
    let (mut model, mut traces, mut out) = (Vec::new(), None, None);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = |name: &str| rest.next().cloned().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--traces" => traces = Some(value("--traces")?),
            "-o" | "--out" => out = Some(value("--out")?),
            flag if flag.starts_with('-') => return Err(format!("unknown option '{flag}'")),
            path => model.push(path.to_string()),
        }
    }
    let traces = traces.ok_or("give the calls the traces saw: --traces <file.json>")?;
    if model.is_empty() {
        return Err("give the model's files".into());
    }
    Ok(Args { model, traces, out })
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

/// The calls between services: `[{"parent", "child", "callCount"}]`, as
/// Jaeger's `/api/dependencies` answers, alone or under `"data"`.
fn calls(path: &str) -> Result<Vec<Call>, String> {
    let json: serde_json::Value = serde_json::from_str(&read(path)?).map_err(|e| format!("{path}: {e}"))?;
    let rows = json
        .get("data")
        .unwrap_or(&json)
        .as_array()
        .ok_or_else(|| format!("{path}: expected a list of calls"))?;
    rows.iter()
        .map(|row| {
            let name = |key: &str| row.get(key).and_then(|v| v.as_str()).map(str::to_string);
            let count = row.get("callCount").and_then(serde_json::Value::as_u64);
            match (name("parent"), name("child"), count) {
                (Some(from), Some(to), Some(count)) => Ok(Call { from, to, count }),
                _ => Err(format!("{path}: a call needs \"parent\", \"child\" and \"callCount\": {row}")),
            }
        })
        .collect()
}

fn run(given: &[String]) -> Result<(), String> {
    let args = args(given)?;
    let mut sources = Vec::new();
    for path in &args.model {
        sources.push(Source { name: path.clone(), text: read(path)? });
    }
    let workspace = load(&sources);
    for problem in &workspace.diagnostics {
        eprintln!("{problem}");
    }
    let findings = witness::findings(&workspace.model, &calls(&args.traces)?);
    let overlay = write::overlay(&workspace.model, &findings, &args.traces);
    match &args.out {
        Some(path) => std::fs::write(path, overlay).map_err(|e| format!("{path}: {e}"))?,
        None => print!("{overlay}"),
    }
    eprint!("{}", write::report(&workspace.model, &findings, &args.traces));
    Ok(())
}

fn main() {
    let given: Vec<String> = std::env::args().skip(1).collect();
    // `bazel run` starts in the runfiles tree; paths are meant from where
    // the command was typed.
    if let Ok(dir) = std::env::var("BUILD_WORKING_DIRECTORY") {
        let _ = std::env::set_current_dir(dir);
    }
    if let Err(message) = run(&given) {
        eprintln!("ground: {message}");
        std::process::exit(2);
    }
}
