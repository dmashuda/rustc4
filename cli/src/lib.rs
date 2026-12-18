//! `rustc4`: architecture diagrams from source files, at the command line.

use std::collections::BTreeSet;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};

use c4_model::{Source, Workspace, plural};
use c4_render::SvgOptions;

mod fresh;
mod lsp;
mod mcp;
mod png;
mod review;
mod serve;
mod site;

const USAGE: &str = "rustc4: C4-style architecture diagrams as code

Usage:
  rustc4 check  <path>...                       Report problems in a model
  rustc4 views  <path>...                       List the views
  rustc4 export <svg|png|json> <path>... [options]
                                                Write each view to a file
  rustc4 build  <path>... [-o <dir>] [--review] Write a static site: the viewer,
                                                the model, and every view as SVG
  rustc4 serve  <path>... [--port <n>] [--host <address>] [--review]
                                                Show the model in a browser, and
                                                again whenever a file changes
  rustc4 accept <path>...                       Keep the design as it stands as the
                                                one a review shows changes against
  rustc4 bundle <path>... -o <file.json>        Gather a model into one file
  rustc4 query  <path>... -- <question>         Ask about a model (see below)
  rustc4 mcp    <path>...                       Serve the same questions to a
                                                language model, over MCP on stdio
  rustc4 lsp    [<path>...]                     Problems and outlines for an editor,
                                                over the Language Server Protocol on
                                                stdio (default: the editor's folders)

A <path> is a .c4 (or .likec4) file, a directory searched for them, or a
bundle. Give several, one per repository, to read them as one model.

Questions for query:
  overview                      What is in the model
  search <words> [--kind k] [--tag t]
  element <name>                One element in full
  uses <name> [depth]           What it depends on
  used-by <name> [depth]        What depends on it
  path <from> <to>              How one reaches the other
  views | view <id>             A view, as text
  comments [all]                What has been said in its review
  changes                       What differs from the design last accepted

Options:
  -o, --out <dir>       Where to write (default: the current directory; for build, ./dist)
  --view <id>           Only this view (may be repeated)
  --background <color>  Paint behind the diagram, e.g. '#ffffff' (default: transparent)
  --layout <engine>     Export with classic (default), plan or both.
                        Both writes classic/ and plan/ under the output directory.
  --scale <n>           PNG pixels per diagram pixel (default: 2)
  --port <n>            Where serve listens (default: 8080; 0 for any free port)
  --host <address>      Who serve listens to (default: 127.0.0.1, this machine
                        only, or what RUSTC4_HOST says; 0.0.0.0 for everyone
                        who can reach it, as inside a container)
  --no-legend           Leave out the legend: over each diagram, what its
                        shapes and lines mean, for those whose kind has a
                        'notation' in the specification
  --review              With serve: take comments on the diagrams, and keep
                        them in a file beside the model (rustc4-review.json
                        in a directory, shop.review.json for shop.c4), where
                        an agent reads and answers them through mcp; and
                        show what has changed since the design was accepted
                        (kept beside it, as rustc4-baseline.json).
                        With build: a site that shows what has changed, for
                        somewhere with comments of its own to host
";

/// Runs the command line; returns the exit code.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match run_inner(args, out, err) {
        Ok(code) => code,
        Err(message) => {
            let _ = writeln!(err, "rustc4: {message}");
            2
        }
    }
}

#[derive(Clone, Copy)]
enum Engine {
    Classic,
    Plan,
}

impl Engine {
    fn name(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Plan => "plan",
        }
    }
}

struct Options {
    engines: &'static [Engine],
    paths: Vec<PathBuf>,
    out: PathBuf,
    views: BTreeSet<String>,
    background: Option<String>,
    scale: f32,
    legend: bool,
    port: u16,
    host: IpAddr,
    /// Where `serve` keeps a review, if it is to.
    review: Option<PathBuf>,
}

/// The address `serve` listens on, as `--host` or RUSTC4_HOST gives it.
fn host(text: &str) -> Result<IpAddr, String> {
    text.parse()
        .map_err(|_| format!("'{text}' is not an address to listen on: use one like 127.0.0.1 or 0.0.0.0"))
}

fn options(args: &[String]) -> Result<Options, String> {
    parse_options(args, false)
}

fn parse_options(args: &[String], exporting: bool) -> Result<Options, String> {
    // This machine only, unless told otherwise: the model is not everyone's
    // to read. A container is told by its image, where nothing outside it
    // could reach a server that listened only inside.
    let listen = match std::env::var("RUSTC4_HOST") {
        Ok(text) if !text.is_empty() => host(&text).map_err(|e| format!("RUSTC4_HOST: {e}"))?,
        _ => IpAddr::V4(Ipv4Addr::LOCALHOST),
    };
    let mut o = Options {
        engines: &[Engine::Classic],
        paths: Vec::new(),
        out: PathBuf::from("."),
        views: BTreeSet::new(),
        background: None,
        scale: 2.0,
        legend: true,
        port: 8080,
        host: listen,
        review: None,
    };
    let mut reviewing = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "-o" | "--out" => o.out = PathBuf::from(value("--out")?),
            "--view" => {
                o.views.insert(value("--view")?);
            }
            "--background" => o.background = Some(value("--background")?),
            "--layout" if exporting => {
                o.engines = match value("--layout")?.as_str() {
                    "classic" => &[Engine::Classic],
                    "plan" => &[Engine::Plan],
                    "both" => &[Engine::Classic, Engine::Plan],
                    _ => return Err("--layout expects classic, plan or both".into()),
                };
            }
            "--no-legend" => o.legend = false,
            "--review" => reviewing = true,
            "--scale" => {
                let text = value("--scale")?;
                o.scale = text
                    .parse()
                    .ok()
                    .filter(|s| *s > 0.0 && *s <= 8.0)
                    .ok_or(format!("'{text}' is not a scale: use a number up to 8"))?;
            }
            "--port" => {
                let text = value("--port")?;
                o.port =
                    text.parse().map_err(|_| format!("'{text}' is not a port: use a number up to 65535"))?;
            }
            "--host" => o.host = host(&value("--host")?)?,
            flag if flag.starts_with('-') => return Err(format!("unknown option '{flag}'")),
            path => o.paths.push(PathBuf::from(path)),
        }
    }
    if o.paths.is_empty() {
        return Err("give at least one file or directory".into());
    }
    o.review = reviewing.then(|| review::file_for(&o.paths));
    Ok(o)
}

fn is_source(path: &Path) -> bool {
    matches!(path.extension().and_then(|e| e.to_str()), Some("c4" | "likec4"))
}

fn collect(path: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.is_file() {
        found.push(path.to_path_buf());
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for entry in entries {
        let hidden = entry
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with('.') || n == "node_modules");
        if entry.is_dir() && !hidden {
            collect(&entry, found)?;
        } else if entry.is_file() && is_source(&entry) {
            found.push(entry);
        }
    }
    Ok(())
}

/// A file's name as the model knows it: with `/` between its parts, whatever
/// this platform writes there. The model finds the files a source names
/// (`icon`, `descriptionFile`) by that, a bundle made on one platform is read
/// on another, and Windows opens a path written either way.
fn slashed(name: &str, separator: char) -> String {
    if separator == '/' { name.to_string() } else { name.replace(separator, "/") }
}

/// Every source file under the paths given, in a fixed order.
pub fn read_sources(paths: &[PathBuf]) -> Result<Vec<Source>, String> {
    let mut sources = Vec::new();
    for path in paths {
        // A bundle stands for the files it was made from.
        if path.extension().is_some_and(|e| e == "json") {
            let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            sources.extend(site::unbundle(&bytes).map_err(|e| format!("{}: {e}", path.display()))?);
            continue;
        }
        let mut files = Vec::new();
        collect(path, &mut files)?;
        for file in files {
            let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let name = slashed(&file.display().to_string(), std::path::MAIN_SEPARATOR);
            sources.push(Source { name, text });
        }
    }
    if sources.is_empty() {
        return Err("no .c4 files found".into());
    }
    // The images the sources name for icons, beside them. One that is not
    // there is left for the model to report, where it is asked for.
    for name in c4_model::load(&sources).wanted {
        sources.extend(std::fs::read(&name).ok().and_then(|bytes| Source::from_bytes(name, &bytes)));
    }
    Ok(sources)
}

/// Prints the problems; returns whether any is an error.
fn report(ws: &Workspace, err: &mut dyn Write) -> bool {
    for diagnostic in &ws.diagnostics {
        let _ = writeln!(err, "{diagnostic}");
    }
    let errors = ws.errors().count();
    if errors > 0 {
        let _ = writeln!(err, "{}", plural(errors, "error", "errors"));
    }
    errors > 0
}

/// The sources under the paths, the model they make, and whether anything
/// in it is an error: its problems are printed.
fn read(paths: &[PathBuf], err: &mut dyn Write) -> Result<(Vec<Source>, Workspace, bool), String> {
    let sources = read_sources(paths)?;
    let ws = c4_model::load(&sources);
    let failed = report(&ws, err);
    Ok((sources, ws, failed))
}

fn run_inner(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    let Some((command, rest)) = args.split_first() else {
        let _ = write!(err, "{USAGE}");
        return Ok(2);
    };
    match command.as_str() {
        "-h" | "--help" | "help" => {
            let _ = write!(out, "{USAGE}");
            Ok(0)
        }
        "check" => check(rest, out, err),
        "views" => views(rest, out, err),
        "export" => export(rest, out, err),
        "build" => build(rest, out, err),
        "bundle" => bundle(rest, out, err),
        "accept" => accept(rest, out, err),
        "query" => query(rest, out, err),
        "serve" => {
            let o = options(rest)?;
            serve::Server::bind(o.paths, o.host, o.port, o.legend, o.review)?.run(out, err)
        }
        "mcp" => {
            let o = options(rest)?;
            // Fail now, in words, rather than serve nothing.
            read_sources(&o.paths)?;
            mcp::serve(o.paths, std::io::BufReader::new(std::io::stdin()), out);
            Ok(0)
        }
        "lsp" => {
            // The editor says which folders are open; paths given here are
            // read instead. `--stdio` is how some editors ask for what is
            // done anyway.
            let paths = rest.iter().filter(|a| *a != "--stdio").map(PathBuf::from).collect();
            lsp::serve(paths, &mut std::io::stdin().lock(), out);
            Ok(0)
        }
        other => Err(format!("unknown command '{other}' (try --help)")),
    }
}

/// `check`: what is wrong with a model, or how big it is.
fn check(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    let o = options(args)?;
    let (_, ws, failed) = read(&o.paths, err)?;
    if failed {
        return Ok(1);
    }
    let _ = writeln!(out, "ok: {}", ws.model.counts().join(", "));
    Ok(0)
}

/// `views`: each view's id and title.
fn views(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    let o = options(args)?;
    let (_, ws, failed) = read(&o.paths, err)?;
    for view in &ws.model.views {
        let _ = writeln!(out, "{}\t{}", view.id, view.path());
    }
    Ok(i32::from(failed))
}

/// What `export` writes each view as.
enum Format {
    Svg,
    Json,
    /// With what draws one.
    Png(png::Renderer),
}

impl Format {
    fn named(word: &str) -> Option<Format> {
        match word {
            "svg" => Some(Format::Svg),
            "json" => Some(Format::Json),
            "png" => Some(Format::Png(png::Renderer::new())),
            _ => None,
        }
    }

    /// As it is asked for, and as its files end.
    fn name(&self) -> &'static str {
        match self {
            Format::Svg => "svg",
            Format::Json => "json",
            Format::Png(_) => "png",
        }
    }
}

/// `export <format>`: a file for each view.
fn export(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    let word = args.first().map(String::as_str).unwrap_or("");
    let Some(format) = Format::named(word) else {
        return Err(format!("export what? 'svg', 'png' or 'json', not '{word}'"));
    };
    let o = parse_options(&args[1..], true)?;
    // Problems are reported, and whatever could be understood is
    // still drawn: a diagram with a gap says more than no diagram.
    let (_, ws, failed) = read(&o.paths, err)?;
    for wanted in &o.views {
        if ws.model.view_def(wanted).is_none() {
            return Err(format!(
                "there is no view '{wanted}' (there are: {})",
                ws.model.view_ids().join(", ")
            ));
        }
    }
    for engine in o.engines {
        let dir = o.directory(*engine);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    // Every written view, or just those asked for (which may be
    // the generated view of an element nobody wrote one for).
    let ids: Vec<&str> =
        if o.views.is_empty() { ws.model.view_ids() } else { o.views.iter().map(String::as_str).collect() };
    for id in ids {
        let view = ws.model.compute_view(id).expect("listed views exist");
        for &engine in o.engines {
            let layout = match engine {
                Engine::Classic => c4_layout::layout_with,
                Engine::Plan => c4_layout_plan::layout_with,
            };
            let diagram = layout(&view, &ws.model.colors, c4_layout::Options { legend: o.legend });
            let path = o.directory(engine).join(format!("{id}.{}", format.name()));
            export_view(&diagram, &path, &format, &o, err)?;
            let _ = writeln!(out, "{}", path.display());
        }
    }
    Ok(i32::from(failed))
}

impl Options {
    fn directory(&self, engine: Engine) -> PathBuf {
        if self.engines.len() == 1 { self.out.clone() } else { self.out.join(engine.name()) }
    }
}

fn export_view(
    diagram: &c4_layout::Diagram,
    path: &Path,
    format: &Format,
    o: &Options,
    err: &mut dyn Write,
) -> Result<(), String> {
    let id = &diagram.id;
    let svg = || c4_render::svg(diagram, &SvgOptions { background: o.background.clone() });
    // Nothing here fetches: an icon kept elsewhere is left out.
    let fetched =
        diagram.nodes.iter().filter_map(|n| n.icon.as_ref()).filter(|i| !i.href.starts_with("data:"));
    if matches!(format, Format::Png(_)) && fetched.clone().next().is_some() {
        let _ = writeln!(
            err,
            "warning: {id}.png is without {}: a PNG has only icons from SVG files, not from URLs.",
            plural(fetched.count(), "icon", "icons")
        );
    }

    let bytes = match format {
        Format::Svg => svg().into_bytes(),
        Format::Json => serde_json::to_vec_pretty(diagram).map_err(|e| e.to_string())?,
        Format::Png(renderer) => {
            return write_png(renderer, &svg(), o.scale, path);
        }
    };
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// A PNG is written as it is drawn, since a large one is not held whole:
/// beside the file, which has it once all of it is there. A picture that
/// could not be drawn leaves no half of one, and what was there before.
fn write_png(renderer: &png::Renderer, svg: &str, scale: f32, path: &Path) -> Result<(), String> {
    let (fresh, file) = fresh::Fresh::create(path)?;
    let mut file = std::io::BufWriter::new(file);
    renderer.render(svg, scale, &mut file).map_err(|e| fresh.wrong(&e))?;
    file.flush().map_err(|e| fresh.wrong(&e))?;
    drop(file);
    fresh.place()
}

/// `build`: the model as a site.
fn build(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    let mut o = options(args)?;
    if !args.iter().any(|a| a == "-o" || a == "--out") {
        o.out = PathBuf::from("dist");
    }
    let (sources, ws, failed) = read(&o.paths, err)?;
    // For a review: with the design last accepted, which until one is
    // accepted is the design as it is first built.
    let baseline = match &o.review {
        Some(file) => Some(match review::accepted(file)? {
            Some(accepted) => accepted,
            None => review::accept(file, &sources)?,
        }),
        None => None,
    };
    let written = site::write(&o.out, &sources, &ws, o.legend, baseline.as_deref())?;
    let _ = writeln!(
        out,
        "{}: {} files, {}",
        o.out.display(),
        written,
        plural(ws.model.views.len(), "view", "views")
    );
    Ok(i32::from(failed))
}

/// `accept`: the design as it stands is the one changes are shown against
/// from here. For a review that is not through `serve`, whose page has a
/// button for it: the reviewer says so, and whoever works with them runs
/// this. A `serve` that is running follows the file, and shows it.
fn accept(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    let o = options(args)?;
    let (sources, ws, failed) = read(&o.paths, err)?;
    let file = review::file_for(&o.paths);
    review::accept(&file, &sources)?;
    let kept = review::baseline_for(&file);
    let _ = writeln!(out, "accepted: {}, kept in {}", ws.model.counts().join(", "), kept.display());
    Ok(i32::from(failed))
}

/// `bundle`: the sources as one file.
fn bundle(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    let o = options(args)?;
    if o.out.extension().is_none_or(|e| e != "json") {
        return Err("bundle needs somewhere to write: -o <file.json>".into());
    }
    let (sources, _, failed) = read(&o.paths, err)?;
    if let Some(parent) = o.out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&o.out, site::bundle(&sources)?).map_err(|e| format!("{}: {e}", o.out.display()))?;
    let _ = writeln!(out, "{}: {}", o.out.display(), plural(sources.len(), "file", "files"));
    Ok(i32::from(failed))
}

/// `query <path>... -- <question>`: an answer about the model, in words.
fn query(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    let split = args
        .iter()
        .position(|a| a == "--")
        .ok_or("put the question after '--': rustc4 query <path>... -- overview")?;
    let paths: Vec<PathBuf> = args[..split].iter().map(PathBuf::from).collect();
    if paths.is_empty() {
        return Err("give at least one file or directory".into());
    }
    let ws = c4_model::load(&read_sources(&paths)?);
    let question = mcp::question(&args[split + 1..])?;
    let reviewed = mcp::Reviewed::of(&review::file_for(&paths), &question)?;
    match mcp::answer(&ws, &reviewed, &question) {
        Ok(text) => {
            let _ = writeln!(out, "{text}");
            Ok(0)
        }
        Err(text) => {
            let _ = writeln!(err, "{text}");
            Ok(1)
        }
    }
}

#[cfg(test)]
#[path = "../tests/lib.rs"]
mod tests;
