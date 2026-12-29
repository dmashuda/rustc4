//! wasm-bindgen surface over `c4_ui` for the web front end.
//!
//! The screen crosses as JSON, which the page parses into plain objects; the
//! diagram crosses as SVG text, the same the CLI exports. What the user did
//! comes back as the id of what they touched.

use c4_model::Source;
use wasm_bindgen::prelude::*;

/// The viewer.
#[wasm_bindgen]
pub struct C4Ui {
    inner: c4_ui::C4Ui,
}

#[derive(serde::Deserialize)]
struct SourceJson {
    name: String,
    text: String,
}

fn parse(sources: &str) -> Vec<Source> {
    let sources: Vec<SourceJson> = serde_json::from_str(sources).unwrap_or_default();
    sources.into_iter().map(|s| Source { name: s.name, text: s.text }).collect()
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("the screen is plain data")
}

#[wasm_bindgen]
impl C4Ui {
    /// `sources` is JSON: `[{"name": "shop.c4", "text": "model { ... }"}]`.
    /// `editable`: whether the screen offers the source for editing.
    ///
    /// Cannot fail: sources that cannot be read as JSON are no sources, and
    /// the screen says there is nothing to draw.
    #[wasm_bindgen(constructor)]
    pub fn new(sources: &str, editable: bool) -> C4Ui {
        C4Ui { inner: c4_ui::C4Ui::new(parse(sources), editable) }
    }

    /// What to draw around the diagram: a `Screen`, as JSON.
    pub fn screen(&self) -> String {
        json(&self.inner.screen())
    }

    /// The user activated the thing with this id; returns the screen.
    pub fn tap(&mut self, id: &str) -> String {
        json(&self.inner.tap(id))
    }

    /// The text of source file `file` changed; returns the screen.
    #[wasm_bindgen(js_name = setSource)]
    pub fn set_source(&mut self, file: usize, text: &str) -> String {
        json(&self.inner.set_source(file, text))
    }

    /// Other sources altogether, as the constructor takes them: the files
    /// changed where they are kept. What was showing stays if it still
    /// exists; returns the screen.
    #[wasm_bindgen(js_name = setSources)]
    pub fn set_sources(&mut self, sources: &str, editable: bool) -> String {
        json(&self.inner.set_sources(parse(sources), editable))
    }

    /// The sources as they stand, as the constructor takes them: for the
    /// page to keep between visits.
    pub fn sources(&self) -> String {
        let sources: Vec<_> = self
            .inner
            .sources()
            .iter()
            .map(|s| serde_json::json!({ "name": s.name, "text": s.text }))
            .collect();
        json(&sources)
    }

    /// The review of the model as it is kept, in the text of its file:
    /// from now on the screen shows it and offers to add to it. Returns
    /// the screen.
    #[wasm_bindgen(js_name = setReview)]
    pub fn set_review(&mut self, text: &str) -> String {
        json(&self.inner.set_review(text))
    }

    /// The design last accepted, as the constructor takes sources: from
    /// now on the screen shows what differs from it. Returns the screen.
    #[wasm_bindgen(js_name = setBaseline)]
    pub fn set_baseline(&mut self, sources: &str) -> String {
        json(&self.inner.set_baseline(parse(sources)))
    }

    /// The user typed `text` where the screen said to pass this id;
    /// returns the screen.
    pub fn say(&mut self, id: &str, text: &str) -> String {
        json(&self.inner.say(id, text))
    }

    /// Whoever keeps the review would not have `changes`, a list as
    /// [`C4Ui::take_changes`] gave it (or several of them joined); `why`
    /// is what it said. The screen then says so; returns the screen.
    #[wasm_bindgen(js_name = notKept)]
    pub fn not_kept(&mut self, changes: &str, why: &str) -> String {
        let changes: Vec<c4_review::Change> = serde_json::from_str(changes).unwrap_or_default();
        json(&self.inner.not_kept(&changes, why))
    }

    /// What has been done to the review here since this was last asked,
    /// as JSON: a list to send, as it is, to wherever the review is kept.
    /// `[]` when nothing has.
    #[wasm_bindgen(js_name = takeChanges)]
    pub fn take_changes(&mut self) -> String {
        json(&self.inner.take_changes())
    }

    /// For a host that keeps comments itself: the place to comment that a
    /// tap on `id` means, as JSON (`anchor`, `label`, `detail`), or `null`
    /// with no view showing.
    pub fn spot(&self, id: &str) -> String {
        json(&self.inner.spot(id))
    }

    /// Where a comment kept under `anchor` belongs on the diagram showing,
    /// as JSON (`x`, `y`, in the diagram's coordinates), or `null` if it
    /// is not on it.
    pub fn place(&self, anchor: &str) -> String {
        json(&self.inner.place(anchor))
    }

    /// Shows what a comment kept under `anchor` is on; returns the screen.
    pub fn reveal(&mut self, anchor: &str) -> String {
        json(&self.inner.reveal(anchor))
    }

    /// The showing diagram as SVG, or an empty string when there is none.
    /// `background`: a color to paint behind it, for an export; `undefined`
    /// leaves it transparent.
    pub fn svg(&self, background: Option<String>) -> String {
        match self.inner.diagram() {
            Some(diagram) => match background {
                Some(color) => c4_render::svg(&diagram.on_background(color)),
                None => c4_render::svg(diagram),
            },
            None => String::new(),
        }
    }
}
