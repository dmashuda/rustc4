//! What a PNG with icons in it asks the allocator for.
//!
//! resvg draws an SVG picture inside another, as a box's icon is, on a
//! canvas of its own as large as the one it is given, and lays all of that
//! over it: an icon costs what the whole diagram does, in memory and in
//! time. `png::Renderer` keeps it from that by setting each icon apart,
//! which resvg gives a canvas of the icon's size. Nothing promises it will
//! go on doing so: this says so when resvg is updated and it no longer does.
//!
//! A test target of its own, so that nothing else runs on an allocator
//! that counts.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The bytes asked for so far.
static ASKED: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every call goes to the system's allocator just as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ASKED.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ASKED.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ASKED.fetch_add(new_size.saturating_sub(layout.size()), Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

const ICONS: usize = 40;

/// A model of boxes with an icon each, in a directory of its own: a new
/// one, where Bazel gives each run of a test a place that is its alone.
/// Nothing is cleared away to make room for it, anywhere.
fn model() -> std::path::PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").expect("run this test through Bazel");
    let dir = std::path::PathBuf::from(root).join("icons");
    std::fs::create_dir(&dir).unwrap();
    let boxes: String = (0..ICONS).map(|i| format!("  b{i} = part 'Part {i}'\n")).collect();
    let source = format!(
        "specification {{ element part {{ style {{ icon ./dot.svg }} }} }}\n\
         model {{\n{boxes}}}\n\
         views {{ view index {{ include * }} }}\n"
    );
    std::fs::write(dir.join("model.c4"), source).unwrap();
    let dot = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="#fff"/></svg>"##;
    std::fs::write(dir.join("dot.svg"), dot).unwrap();
    dir
}

#[test]
fn an_icon_costs_what_it_covers_not_what_the_picture_does() {
    let dir = model();
    let args = ["export", "png", dir.to_str().unwrap(), "-o", dir.to_str().unwrap()];
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());

    let before = ASKED.load(Ordering::Relaxed);
    let code = rustc4_cli::run(&args, &mut out, &mut err);
    let asked = ASKED.load(Ordering::Relaxed) - before;
    assert_eq!((code, String::from_utf8(err).unwrap().as_str()), (0, ""));

    // How large the picture is, from where a PNG says so.
    let png = std::fs::read(dir.join("index.png")).unwrap();
    let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
    let picture = side(16) * side(20) * 4;
    assert!(picture > 1_000_000, "a picture of {picture} bytes is too small to tell by");

    // The picture's own pixels once, and half as much again to read the
    // model, lay it out and write the PNG. With a canvas of the picture's
    // size for each icon it is ICONS times the picture and more. The line
    // between is drawn far from both, five times over either way, so that
    // neither a new encoder nor a few icons more or fewer moves it across.
    println!("{asked} bytes asked for, to draw a picture of {picture}");
    assert!(
        asked < 8 * picture,
        "{asked} bytes asked for, to draw a picture of {picture} with {ICONS} icons"
    );
}
