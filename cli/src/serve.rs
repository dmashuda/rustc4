//! The site of `rustc4 build`, served from memory and following the files:
//! the viewer, `model.json` and `views/<id>.svg` as the sources stand now,
//! and `changes`, an event stream that says when they have changed so the
//! page in the browser reads the model again.
//!
//! Asked to (`--review`), it also keeps a review of the model: `review` is
//! what has been said, read from its file, and what the page posts there
//! is what the reviewer did, written into it. Whatever else writes that
//! file (`rustc4 mcp`, for an agent) is followed as the sources are. The
//! design the reviewer last accepted is kept beside it, the sources as
//! they were when this first showed them until one is, and goes to the
//! page with the model, for it to show what has changed since.
//!
//! Only what the standard library has: a thread per connection, every
//! response closes it, and the files are watched by looking at them.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use c4_model::{Source, Workspace};
use c4_review::{Author, Change, Review};

use crate::review::Failed;
use crate::{inputs, report, review, site};

/// How often the files are looked at.
const POLL: Duration = Duration::from_millis(250);
/// How long an event stream stays silent before a comment goes down it, which
/// is also how a page that has gone away is noticed.
const KEEP_ALIVE: Duration = Duration::from_secs(15);
/// More than anyone types into a comment.
const MAX_BODY: usize = 1 << 20;

/// The sources as last read, and the review.
struct Live {
    /// Counts the changes; what an event carries.
    version: u64,
    sources: Vec<Source>,
    /// `model.json`.
    bundle: Vec<u8>,
    /// The text of the review's file; empty until something is said, and
    /// where there is no review.
    review: String,
    /// The design last accepted; nothing where there is no review.
    baseline: Vec<Source>,
}

impl Live {
    /// The review's file says this now: tell the pages, if it is news.
    fn reviewed(&mut self, text: String, changed: &Condvar) {
        if self.review != text {
            self.review = text;
            self.version += 1;
            changed.notify_all();
        }
    }
}

struct Shared {
    live: Mutex<Live>,
    changed: Condvar,
    legend: bool,
    /// The file what the reviewer says is kept in; `None`: this only
    /// shows the model.
    review: Option<PathBuf>,
}

impl Shared {
    /// `model.json`: the sources, and in a review what they are compared
    /// with.
    fn bundle(&self, sources: &[Source], baseline: &[Source]) -> Result<Vec<u8>, String> {
        match self.review {
            Some(_) => site::bundle_beside(sources, baseline),
            None => site::bundle(sources),
        }
    }
}

fn lock(live: &Mutex<Live>) -> MutexGuard<'_, Live> {
    live.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the files looked like: each one's time of writing and length, `None`
/// for one that is not there.
type Stamp = Vec<(PathBuf, Option<(Option<SystemTime>, u64)>)>;

/// `named`: the files the sources name (icons, descriptions), there or not.
fn stamp(paths: &[PathBuf], named: &[String]) -> (Stamp, Vec<c4_model::Diagnostic>) {
    let mut files = Vec::new();
    for path in paths {
        if inputs::collect(path, &mut files, &mut drop).is_err() {
            files.push(path.clone());
        }
    }
    let errors = inputs::select_files(paths, &mut files, &mut drop);
    let assets = inputs::Assets::new(paths);
    files.extend(named.iter().filter_map(|name| assets.file(name)));
    let times = files
        .into_iter()
        .map(|file| {
            let seen = stamp_of(file.metadata());
            (file, seen)
        })
        .collect();
    (times, errors)
}

/// When a file was written and how long it is; `None` if it is not there.
fn stamp_of(meta: std::io::Result<std::fs::Metadata>) -> Seen {
    meta.ok().map(|m| (m.modified().ok(), m.len()))
}

/// A file as last looked at: when it was written and how long it is.
type Seen = Option<(Option<SystemTime>, u64)>;

/// One of the review's files, as `serve` follows what others write in it.
#[derive(Default)]
struct Followed {
    /// As it was when it was last read.
    read: Seen,
    /// As it was when it last could not be read: said once, however often
    /// it is tried.
    unread: Option<Seen>,
}

impl Followed {
    fn of(file: &Path) -> Followed {
        Followed { read: stamp_of(file.symlink_metadata()), unread: None }
    }

    /// Has `read` read the file if it is not as it was when last read.
    /// One that cannot be read just now is not taken as read: it is tried
    /// again the next time, as it may be readable then with nothing more
    /// written to it.
    fn follow(&mut self, file: &Path, err: &mut dyn Write, read: impl FnOnce() -> Result<(), String>) {
        let now = stamp_of(file.symlink_metadata());
        if now == self.read {
            return;
        }
        match read() {
            Ok(()) => *self = Followed { read: now, unread: None },
            Err(message) => {
                if self.unread != Some(now) {
                    let _ = writeln!(err, "rustc4: {message}");
                }
                self.unread = Some(now);
            }
        }
    }
}

/// Reads the review again if its file is not as it was when last read,
/// and the design last accepted if its file is not: someone else wrote in
/// one (`rustc4 mcp` for an agent, another `serve` of the same model).
fn follow_review(shared: &Shared, before: &mut (Followed, Followed), err: &mut dyn Write) {
    let Some(file) = &shared.review else { return };
    before.0.follow(file, err, || {
        let text = review::text(file)?;
        review::read(file)?;
        lock(&shared.live).reviewed(text, &shared.changed);
        Ok(())
    });
    before.1.follow(&review::baseline_for(file), err, || {
        let mut live = lock(&shared.live);
        let accepted = review::accepted(file)?.unwrap_or_default();
        let bundle = shared.bundle(&live.sources, &accepted)?;
        // Written by this, for an Accept from the page: already so.
        if bundle != live.bundle {
            live.baseline = accepted;
            live.bundle = bundle;
            live.version += 1;
            shared.changed.notify_all();
        }
        Ok(())
    });
}

fn counts(ws: &Workspace) -> String {
    ws.model.counts().join(", ")
}

pub struct Server {
    listener: TcpListener,
    watched: Vec<String>,
    selection_errors: Vec<c4_model::Diagnostic>,
    paths: Vec<PathBuf>,
    project: Option<String>,
    shared: Arc<Shared>,
}

impl Server {
    /// Reads the model and takes the port (0: any free one) at the address
    /// to listen on. Fails in words if there is nothing to serve or nowhere
    /// to serve it. `review`: the file to keep a review of the model in,
    /// if one is wanted.
    pub fn bind(
        paths: Vec<PathBuf>,
        project: Option<String>,
        host: IpAddr,
        port: u16,
        legend: bool,
        review: Option<PathBuf>,
        err: &mut dyn Write,
    ) -> Result<Server, String> {
        let inputs::Inputs { sources, watched, selection_errors } =
            inputs::read(&paths, project.as_deref(), err)?;
        let (mut said, mut baseline) = (String::new(), Vec::new());
        if let Some(file) = &review {
            // One that is not a review is not written over: say so now.
            review::read(file)?;
            said = review::text(file)?;
            // Until the reviewer accepts a design, the one this first
            // showed is what changes are shown against.
            baseline = match review::accepted(file)? {
                Some(accepted) => accepted,
                None => review::accept(file, &sources)?,
            };
        }
        let listener = TcpListener::bind((host, port))
            .map_err(|e| format!("port {port}: {e} (choose another with --port)"))?;
        let shared = Shared {
            live: Mutex::new(Live { version: 0, sources, bundle: Vec::new(), review: said, baseline }),
            changed: Condvar::new(),
            legend,
            review,
        };
        {
            let mut live = lock(&shared.live);
            live.bundle = shared.bundle(&live.sources, &live.baseline)?;
        }
        Ok(Server { listener, paths, project, shared: Arc::new(shared), watched, selection_errors })
    }

    pub fn addr(&self) -> Result<SocketAddr, String> {
        self.listener.local_addr().map_err(|e| e.to_string())
    }

    /// Serves, and reads the sources again whenever a file changes, until
    /// the process is stopped.
    pub fn run(self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
        let addr = self.addr()?;
        let Server { listener, paths, project, shared, mut watched, mut selection_errors } = self;
        {
            let live = lock(&shared.live);
            let mut ws = c4_model::load(&live.sources);
            ws.diagnostics.extend_from_slice(&selection_errors);
            report(&ws, err);
            let _ = writeln!(out, "http://{addr}: {}; following the files (ctrl-c stops)", counts(&ws));
        }
        if let Some(file) = &shared.review {
            let _ = writeln!(out, "reviewing: what is said is kept in {}", file.display());
            let accepted = review::baseline_for(file);
            let _ = writeln!(out, "           what changes is shown against {}", accepted.display());
        }
        let _ = out.flush();

        // An editor can save as soon as it receives the first response.
        // Record the initial state before accepting requests.
        let mut before = stamp(&paths, &watched);
        let kept = |file: &Path| (Followed::of(file), Followed::of(&review::baseline_for(file)));
        let mut reviewed = shared.review.as_deref().map(kept).unwrap_or_default();

        let serving = Arc::clone(&shared);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = Arc::clone(&serving);
                // A page that went away mid-answer is nothing to report.
                std::thread::spawn(move || handle(stream, &shared));
            }
        });

        loop {
            std::thread::sleep(POLL);
            follow_review(&shared, &mut reviewed, err);
            let now = stamp(&paths, &watched);
            if now == before {
                continue;
            }
            let mut live = lock(&shared.live);
            let read = inputs::read(&paths, project.as_deref(), &mut std::io::sink())
                .and_then(|input| Ok((shared.bundle(&input.sources, &live.baseline)?, input)));
            match read {
                // Written again with the same in it.
                Ok((same, input)) if same == live.bundle && input.selection_errors == selection_errors => {}
                Ok((new, input)) => {
                    let ws = input.workspace();
                    selection_errors = input.selection_errors;
                    let sources = input.sources;
                    report(&ws, err);
                    let _ = writeln!(out, "changed: {}", counts(&ws));
                    watched = input.watched;
                    live.version += 1;
                    live.sources = sources;
                    live.bundle = new;
                    shared.changed.notify_all();
                }
                // Half written, or gone: what was last read stays up.
                Err(message) => {
                    let _ = writeln!(err, "rustc4: {message}");
                }
            }
            drop(live);
            let _ = out.flush();
            // Looked at again, since what the sources name may have changed.
            before = stamp(&paths, &watched);
        }
    }
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        // Must be this, or the browser will not compile it as it arrives.
        Some("wasm") => "application/wasm",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        _ => "text/plain; charset=utf-8",
    }
}

struct Response<'a> {
    status: &'a str,
    content_type: &'a str,
    /// More header lines, each ending in `\r\n`.
    headers: &'a str,
    body: &'a [u8],
}

/// What was asked, as far as anything here reads it.
#[derive(Default)]
struct Request {
    method: String,
    /// Without what follows a `?` or a `#`.
    path: String,
    content_type: String,
    origin: String,
    host: String,
    /// `None`: more was sent than is ever read.
    body: Option<Vec<u8>>,
}

fn request(stream: &TcpStream) -> std::io::Result<Request> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut words = line.split_whitespace();
    let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    let path = target.split(['?', '#']).next().unwrap_or("");
    let mut asked = Request { method: method.into(), path: path.into(), ..Request::default() };
    let mut length = 0;
    let mut header = String::new();
    while reader.read_line(&mut header)? > 0 && !header.trim().is_empty() {
        if let Some((name, value)) = header.split_once(':') {
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "content-type" => asked.content_type = value.to_ascii_lowercase(),
                "content-length" => length = value.parse().unwrap_or(0),
                "origin" => asked.origin = value.to_ascii_lowercase(),
                "host" => asked.host = value.to_ascii_lowercase(),
                _ => {}
            }
        }
        header.clear();
    }
    asked.body = if length > MAX_BODY {
        None
    } else {
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        Some(body)
    };
    Ok(asked)
}

fn text<'a>(status: &'a str, body: &'a str) -> Response<'a> {
    Response { status, content_type: "text/plain; charset=utf-8", headers: "", body: body.as_bytes() }
}

fn handle(stream: TcpStream, shared: &Shared) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let asked = request(&stream)?;
    let mut stream = stream;
    match (asked.method.as_str(), &shared.review) {
        ("GET", _) => get(&mut stream, false, &asked.path, shared),
        ("HEAD", _) => get(&mut stream, true, &asked.path, shared),
        ("POST", Some(file)) if asked.path == "/review" => match post_review(&asked, file, shared) {
            Ok(review) => respond(
                &mut stream,
                false,
                &Response {
                    status: "200 OK",
                    content_type: content_type("review.json"),
                    headers: "",
                    body: review.as_bytes(),
                },
            ),
            Err((status, why)) => respond(&mut stream, false, &text(status, &why)),
        },
        _ => respond(&mut stream, false, &text("405 Method Not Allowed", "only GET\n")),
    }
}

/// Whether a post is from the page this serves, opened by an address of
/// this machine's: a browser says where the page that sends something is
/// from, and no other site's page may put words in the reviewer's mouth,
/// nor one that only calls itself by this server's port.
///
/// This stops a browser, which is honest about where a page is from. It
/// stops nothing else: whatever can reach the port and says what a
/// browser would, a script or `curl`, posts as the reviewer. Who can
/// reach the port is `--host`'s to say, and `docs/review.md` says so.
fn from_this_page(asked: &Request) -> bool {
    let name = match asked.host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => asked.host.rsplit_once(':').map_or(asked.host.as_str(), |(name, _)| name),
    };
    let here = name == "localhost" || name.parse::<IpAddr>().is_ok();
    here && (asked.origin.is_empty() || asked.origin == format!("http://{}", asked.host))
}

/// What the reviewer did, as the page posted it, written into the
/// review's file. The review as it then is, or a status and why not.
fn post_review(asked: &Request, file: &Path, shared: &Shared) -> Result<String, (&'static str, String)> {
    if !asked.content_type.starts_with("application/json") {
        return Err(("415 Unsupported Media Type", "send JSON, as application/json\n".into()));
    }
    if !from_this_page(asked) {
        let why = "what is said in a review is taken only from the page this serves, opened as localhost or by a number (http://127.0.0.1:8080)\n";
        return Err(("403 Forbidden", why.into()));
    }
    let Some(body) = &asked.body else {
        return Err(("413 Content Too Large", "that is more than anyone says at once\n".into()));
    };
    let changes: Vec<Change> = serde_json::from_slice(body)
        .map_err(|e| ("400 Bad Request", format!("not a list of what was done: {e}\n")))?;
    // Whoever it says it is from: what comes from the page is the
    // reviewer's, and so only what is the reviewer's to do.
    let changes: Vec<Change> = changes
        .into_iter()
        .map(|c| c.by(Author::Reviewer))
        .collect::<Option<_>>()
        .ok_or(("403 Forbidden", "that is not the reviewer's to do\n".to_string()))?;
    // One at a time: each is done to what the one before left.
    let mut live = lock(&shared.live);
    let failed = |failed: Failed| match failed {
        // What was asked will not be done; or cannot be just now, and
        // may be if it is asked again, which the page does.
        Failed::Refused(why) => ("409 Conflict", format!("{why}\n")),
        Failed::Busy(why) => ("503 Service Unavailable", format!("{why}\n")),
    };
    // A design is accepted by someone who has looked at it: not one that
    // changed here after the page last drew.
    let here = c4_review::fingerprint(&site::as_bundled(&live.sources));
    if changes.iter().any(|c| matches!(c, Change::Accept { design } if *design != here)) {
        let why = "The design has changed since the page showed it. Look at it as it is now, then accept.";
        return Err(("409 Conflict", format!("{why}\n")));
    }
    let review = match changes.iter().any(|c| matches!(c, Change::Accept { .. })) {
        false => review::change(file, &changes).map_err(failed)?.0,
        // The design as it stands is the one to compare with from here,
        // and the agent is told so: both, or neither.
        true => {
            let (review, accepted) =
                review::change_accepting(file, &changes, &live.sources).map_err(failed)?;
            // One that cannot be shown is found by `follow_review`, in
            // its file, which says why.
            if let Ok(bundle) = shared.bundle(&live.sources, &accepted) {
                live.baseline = accepted;
                live.bundle = bundle;
                live.version += 1;
                shared.changed.notify_all();
            }
            review
        }
    };
    let text = review.write();
    live.reviewed(text.clone(), &shared.changed);
    Ok(text)
}

fn get(stream: &mut TcpStream, head: bool, path: &str, shared: &Shared) -> std::io::Result<()> {
    if path == "/changes" && !head {
        return changes(stream, shared);
    }
    if path == "/model.json" {
        let bundle = lock(&shared.live).bundle.clone();
        // Where the page hears that there is a newer one, and where what
        // is said about it is, if it is being reviewed.
        let headers = match shared.review {
            Some(_) => "x-rustc4-changes: changes\r\nx-rustc4-review: review\r\n",
            None => "x-rustc4-changes: changes\r\n",
        };
        return respond(
            stream,
            head,
            &Response { status: "200 OK", content_type: content_type(path), headers, body: &bundle },
        );
    }
    if path == "/review" && shared.review.is_some() {
        let said = lock(&shared.live).review.clone();
        // Nothing said yet is a review with nothing in it.
        let said = if said.is_empty() { Review::default().write() } else { said };
        return respond(
            stream,
            head,
            &Response {
                status: "200 OK",
                content_type: content_type("review.json"),
                headers: "",
                body: said.as_bytes(),
            },
        );
    }
    if let Some(id) = path.strip_prefix("/views/").and_then(|file| file.strip_suffix(".svg")) {
        let sources = lock(&shared.live).sources.clone();
        return match site::svg(&c4_model::load(&sources), id, shared.legend) {
            Some(svg) => respond(
                stream,
                head,
                &Response {
                    status: "200 OK",
                    content_type: content_type(path),
                    headers: "",
                    body: svg.as_bytes(),
                },
            ),
            None => respond(stream, head, &text("404 Not Found", "there is no such view\n")),
        };
    }
    let name = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
    match site::VIEWER.iter().find(|(file, _)| *file == name) {
        Some((file, bytes)) => respond(
            stream,
            head,
            &Response { status: "200 OK", content_type: content_type(file), headers: "", body: bytes },
        ),
        None => respond(stream, head, &text("404 Not Found", "not found\n")),
    }
}

fn respond(stream: &mut TcpStream, head: bool, response: &Response) -> std::io::Result<()> {
    // Nothing is kept by the browser: the next request may have another answer.
    write!(
        stream,
        "HTTP/1.1 {}\r\ncontent-type: {}\r\ncontent-length: {}\r\ncache-control: no-store\r\n{}connection: close\r\n\r\n",
        response.status,
        response.content_type,
        response.body.len(),
        response.headers
    )?;
    if !head {
        stream.write_all(response.body)?;
    }
    stream.flush()
}

/// The event stream: one event now, so a page that was away catches up, and
/// one for every change after. Ends when the page stops listening.
fn changes(stream: &mut TcpStream, shared: &Shared) -> std::io::Result<()> {
    stream.write_all(
        b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncache-control: no-store\r\nconnection: close\r\n\r\n",
    )?;
    let mut told = None;
    loop {
        let version = {
            let mut live = lock(&shared.live);
            if told == Some(live.version) {
                live = shared.changed.wait_timeout(live, KEEP_ALIVE).unwrap_or_else(|e| e.into_inner()).0;
            }
            live.version
        };
        if told == Some(version) {
            stream.write_all(b": still here\n\n")?;
        } else {
            write!(stream, "data: {version}\n\n")?;
            told = Some(version);
        }
        stream.flush()?;
    }
}

#[cfg(test)]
#[path = "../tests/serve.rs"]
mod tests;
