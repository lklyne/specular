//! The layout of the text being edited, kept on the edit.
//!
//! A Document's source is laid out as one row per source line, stacked top
//! to bottom, each set in the size its syntax gives it. [`source_rows`] is
//! the one description of those rows: the editor measures them here into a
//! single [`TextLayout`], so every caret and selection query works on a
//! Document as it does on a sticky, and `view` draws the same rows, so the
//! caret sits on the glyphs. Any other text is one layout of its own.
//!
//! The layout is state the edit holds, like its text: [`Laid::refresh`]
//! brings it up to date when the text or how it is set changes, measuring
//! only the rows that changed, and every reader reads it as it stands.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use super::measure::{LayoutLine, TextLayout, TextMeasure, TextSpec};
use super::source::{self, SourceSpan};

/// Sizes of the first three heading levels as multiples of the body size.
/// Deeper headings are body size.
const HEADING_SCALE: [f32; 3] = [1.4, 1.2, 1.1];

/// One source line of a Document being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceRow {
    /// The bytes of the text the row holds, without its line break.
    pub range: Range<usize>,
    /// How the row is set: the body's spec, at a heading's size on a heading.
    pub spec: TextSpec,
    /// The stretches styled over it, in bytes from the row's start.
    pub spans: Vec<SourceSpan>,
}

/// The rows of `text` when its body text is set as `body` says.
fn source_rows(text: &str, body: &TextSpec) -> Vec<SourceRow> {
    let mut start = 0;
    (text.split('\n').zip(source::style_lines(text)))
        .map(|(line, styled)| {
            let level = usize::from(styled.heading);
            let scale = (level.checked_sub(1))
                .and_then(|at| HEADING_SCALE.get(at))
                .unwrap_or(&1.0);
            let range = start..start + line.len();
            start = range.end + 1;
            SourceRow {
                range,
                spec: TextSpec {
                    size: body.size * scale,
                    line_height: body.line_height * scale,
                    ..*body
                },
                spans: styled.spans,
            }
        })
        .collect()
}

/// The text being edited, laid out.
#[derive(Debug, Clone)]
pub(crate) struct Layout {
    /// Every line, with offsets into the whole text.
    pub(crate) whole: Arc<TextLayout>,
    /// A Document's source rows, top to bottom. Empty for other text.
    pub(crate) rows: Arc<[SourceRow]>,
}

/// What sets one row apart from another with the same text.
type RowKey = (String, [u32; 3]);

fn row_key(text: &str, spec: &TextSpec) -> RowKey {
    let wrap = spec.wrap_width.map_or(u32::MAX, f32::to_bits);
    let bits = [spec.size.to_bits(), spec.line_height.to_bits(), wrap];
    (text.to_owned(), bits)
}

#[derive(Debug, Clone)]
struct Kept {
    /// What the layout is of: the measure, the text and the body's spec.
    measure: Arc<dyn TextMeasure>,
    text: String,
    spec: TextSpec,
    layout: Layout,
    /// Each row's own layout, so a change measures only the rows it made.
    measured: HashMap<RowKey, Arc<TextLayout>>,
}

impl Kept {
    fn is_of(&self, text: &str, spec: &TextSpec, measure: &Arc<dyn TextMeasure>) -> bool {
        Arc::ptr_eq(&self.measure, measure) && self.spec == *spec && self.text == text
    }
}

/// An edit's text as last laid out, and what it was laid out from.
#[derive(Debug, Clone, Default)]
pub(crate) struct Laid(Option<Kept>);

/// The layout follows from the text and the frame, which are compared
/// where they are held.
impl PartialEq for Laid {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Laid {
    /// Lays `text` out as `spec` says, as stacked source rows when
    /// `stacked`, measuring only what differs from the layout held.
    pub(crate) fn refresh(
        &mut self,
        text: &str,
        spec: &TextSpec,
        stacked: bool,
        measure: &Arc<dyn TextMeasure>,
    ) {
        if (self.0.as_ref()).is_some_and(|kept| kept.is_of(text, spec, measure)) {
            return;
        }
        let mut measured = match self.0.take() {
            Some(kept) if Arc::ptr_eq(&kept.measure, measure) => kept.measured,
            Some(_) | None => HashMap::new(),
        };
        let layout = lay_out(text, spec, stacked, measure, &mut measured);
        self.0 = Some(Kept {
            measure: Arc::clone(measure),
            text: text.to_owned(),
            spec: *spec,
            layout,
            measured,
        });
    }

    /// `text` laid out as `spec` says: the layout held when it is of them.
    /// Otherwise it is laid out from scratch and not kept, which is right
    /// but slow; `update` refreshes the layout before anything reads it.
    pub(crate) fn get(
        &self,
        text: &str,
        spec: &TextSpec,
        stacked: bool,
        measure: &Arc<dyn TextMeasure>,
    ) -> Layout {
        match &self.0 {
            Some(kept) if kept.is_of(text, spec, measure) => kept.layout.clone(),
            Some(_) | None => lay_out(text, spec, stacked, measure, &mut HashMap::new()),
        }
    }
}

fn lay_out(
    text: &str,
    spec: &TextSpec,
    stacked: bool,
    measure: &Arc<dyn TextMeasure>,
    measured: &mut HashMap<RowKey, Arc<TextLayout>>,
) -> Layout {
    if stacked {
        return stack(text, spec, measure, measured);
    }
    measured.clear();
    Layout {
        whole: Arc::new(measure.layout(text, spec)),
        rows: Arc::from([]),
    }
}

/// `text` as stacked source rows, in one layout: offsets are into the whole
/// text and tops are measured from the first row. A row found in `measured`
/// is not measured again, and `measured` is left holding this layout's rows.
fn stack(
    text: &str,
    body: &TextSpec,
    measure: &Arc<dyn TextMeasure>,
    measured: &mut HashMap<RowKey, Arc<TextLayout>>,
) -> Layout {
    let rows = source_rows(text, body);
    let mut kept = HashMap::with_capacity(rows.len());
    let mut lines = Vec::new();
    let mut top = 0.0;
    for row in &rows {
        let line = &text[row.range.clone()];
        let key = row_key(line, &row.spec);
        let laid = (measured.remove(&key))
            .or_else(|| kept.get(&key).cloned())
            .unwrap_or_else(|| Arc::new(measure.layout_styled(line, &row.spec, &row.spans)));
        lines.extend(laid.lines.iter().map(|line| {
            LayoutLine {
                range: line.range.start + row.range.start..line.range.end + row.range.start,
                top: line.top + top,
                height: line.height,
                stops: (line.stops.iter())
                    .map(|stop| super::CaretStop {
                        offset: stop.offset + row.range.start,
                        x: stop.x,
                    })
                    .collect(),
            }
        }));
        top += row_height(&laid, &row.spec);
        kept.insert(key, laid);
    }
    *measured = kept;
    Layout {
        whole: Arc::new(TextLayout { lines }),
        rows: rows.into(),
    }
}

/// How tall a row is: its lines, and never less than one line. The renderer
/// stacks rows by the same rule.
fn row_height(measured: &TextLayout, spec: &TextSpec) -> f32 {
    measured.height().max(spec.line_height)
}
