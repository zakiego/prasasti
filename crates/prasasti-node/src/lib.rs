//! Node.js bindings for prasasti (also loads in Bun).

use std::collections::HashMap;

use napi::bindgen_prelude::*;
use napi_derive::napi;

fn to_err(e: prasasti::Error) -> Error {
    Error::from_reason(e.to_string())
}

/// "auto" (the default), "geometry" or "tags"; anything else is an error.
fn options(order: Option<String>) -> Result<prasasti::TextOptions> {
    let order = match order {
        Some(o) => o.parse::<prasasti::Order>().map_err(|e| Error::from_reason(e.to_string()))?,
        None => prasasti::Order::Auto,
    };
    Ok(prasasti::TextOptions::with_order(order))
}

fn extract_all(doc: &prasasti::Document, threads: u32, opts: &prasasti::TextOptions) -> Vec<String> {
    if threads == 1 { doc.extract_text_with(opts) } else { doc.extract_text_parallel_with(threads as usize, opts) }
}

/// A stream object: its number and generation.
#[napi(object)]
pub struct StreamRef {
    pub num: u32,
    pub gen: u32,
}

/// The content stream and byte range of the operation that drew a span.
#[napi(object)]
pub struct TextOp {
    /// `null` for a stream that is not an indirect object.
    pub stream: Option<StreamRef>,
    pub start: f64,
    pub end: f64,
}

/// Text of one operation in one style. Coordinates are PDF user space:
/// points, y up, before rotation.
#[napi(object)]
pub struct Span {
    pub text: String,
    /// x0, y0, x1, y1
    pub bbox: Vec<f64>,
    pub origin: Vec<f64>,
    pub end: Vec<f64>,
    pub dir: Vec<f64>,
    pub ascent: f64,
    pub descent: f64,
    pub size: f64,
    pub font: String,
    pub font_flags: u32,
    pub bold: bool,
    pub italic: bool,
    pub serif: bool,
    pub mono: bool,
    /// 0xRRGGBB
    pub color: u32,
    pub rise: f64,
    pub render_mode: u32,
    pub invisible: bool,
    pub op: TextOp,
}

/// One line of text in reading order.
#[napi(object)]
pub struct Line {
    pub text: String,
    pub bbox: Vec<f64>,
    pub dir: Vec<f64>,
    pub spans: Vec<Span>,
}

/// A page's boxes and rotation.
#[napi(object)]
pub struct PageBox {
    pub media_box: Vec<f64>,
    pub crop_box: Vec<f64>,
    /// 0, 90, 180 or 270, clockwise.
    pub rotate: u32,
    /// The crop box as shown, rotation applied.
    pub width: f64,
    pub height: f64,
}

fn f64s(v: &[f32]) -> Vec<f64> {
    v.iter().map(|&x| x as f64).collect()
}

fn to_span(s: &prasasti::pdf::Span) -> Span {
    Span {
        text: s.text.clone(),
        bbox: f64s(&s.bbox),
        origin: f64s(&s.origin),
        end: f64s(&s.end),
        dir: f64s(&s.dir),
        ascent: s.ascent as f64,
        descent: s.descent as f64,
        size: s.size as f64,
        font: s.font.clone(),
        font_flags: s.font_flags,
        bold: s.bold,
        italic: s.italic,
        serif: s.serif,
        mono: s.mono,
        color: s.color,
        rise: s.rise as f64,
        render_mode: s.render_mode as u32,
        invisible: s.invisible(),
        op: TextOp {
            stream: s.op.stream.map(|r| StreamRef { num: r.num, gen: r.gen as u32 }),
            start: s.op.start as f64,
            end: s.op.end as f64,
        },
    }
}

/// An open document (PDF or plain text, detected from the content).
#[napi]
pub struct Document {
    inner: prasasti::Document,
}

#[napi]
impl Document {
    /// Open a file (PDF or plain text).
    #[napi(factory)]
    pub fn open(path: String, password: Option<String>) -> Result<Document> {
        let pw = password.unwrap_or_default();
        prasasti::Document::open_with_password(&path, pw.as_bytes()).map(|inner| Document { inner }).map_err(to_err)
    }

    /// Load a document from a Buffer or Uint8Array.
    #[napi(factory)]
    pub fn from_buffer(data: Buffer, password: Option<String>) -> Result<Document> {
        let pw = password.unwrap_or_default();
        prasasti::Document::from_bytes_with_password(data.to_vec(), pw.as_bytes())
            .map(|inner| Document { inner })
            .map_err(to_err)
    }

    /// The detected format: "pdf" or "txt".
    #[napi(getter)]
    pub fn format(&self) -> String {
        self.inner.format().name().to_string()
    }

    #[napi(getter)]
    pub fn page_count(&self) -> u32 {
        self.inner.page_count() as u32
    }

    #[napi(getter)]
    pub fn is_encrypted(&self) -> bool {
        self.inner.is_encrypted()
    }

    #[napi(getter)]
    pub fn was_recovered(&self) -> bool {
        self.inner.was_recovered()
    }

    /// True if the file is a tagged PDF whose structure tree can be used.
    #[napi(getter)]
    pub fn is_tagged(&self) -> bool {
        self.inner.is_tagged()
    }

    /// Document information (Title, Author, ...).
    #[napi]
    pub fn metadata(&self) -> HashMap<String, String> {
        self.inner.metadata().into_iter().collect()
    }

    /// Text of every page, in reading order. `threads = 0` uses every core.
    /// `order`: "auto" (tag order on pages whose tags can be trusted,
    /// positions elsewhere), "geometry" (positions only) or "tags" (tag order
    /// wherever there are tags).
    #[napi]
    pub fn extract_text(&self, threads: Option<u32>, order: Option<String>) -> Result<Vec<String>> {
        let opts = options(order)?;
        Ok(extract_all(&self.inner, threads.unwrap_or(1), &opts))
    }

    /// Text of all pages joined by form feeds.
    #[napi]
    pub fn text(&self, threads: Option<u32>, order: Option<String>) -> Result<String> {
        let opts = options(order)?;
        Ok(extract_all(&self.inner, threads.unwrap_or(1), &opts).join("\x0c"))
    }

    /// Text of one page (0-based).
    #[napi]
    pub fn page_text(&self, index: u32, order: Option<String>) -> Result<String> {
        let opts = options(order)?;
        self.inner.page_text_with(index as usize, &opts).map_err(to_err)
    }

    /// The lines of one page (0-based) in reading order ("geometry"), each
    /// with its styled spans. PDF only.
    #[napi]
    pub fn spans(&self, index: u32) -> Result<Vec<Line>> {
        let lines = self.inner.page_spans(index as usize).map_err(to_err)?;
        Ok(lines
            .iter()
            .map(|l| Line { text: l.text.clone(), bbox: f64s(&l.bbox), dir: f64s(&l.dir), spans: l.spans.iter().map(to_span).collect() })
            .collect())
    }

    /// The boxes and rotation of one page (0-based). PDF only.
    #[napi]
    pub fn page_box(&self, index: u32) -> Result<PageBox> {
        let b = self.inner.page_box(index as usize).map_err(to_err)?;
        Ok(PageBox { media_box: b.media_box.to_vec(), crop_box: b.crop_box.to_vec(), rotate: b.rotate, width: b.width, height: b.height })
    }
}

/// Extract all text from a file, pages joined by form feeds.
#[napi]
pub fn extract_text(path: String, password: Option<String>, threads: Option<u32>, order: Option<String>) -> Result<String> {
    let opts = options(order)?;
    let pw = password.unwrap_or_default();
    let doc = prasasti::Document::open_with_password(&path, pw.as_bytes()).map_err(to_err)?;
    Ok(extract_all(&doc, threads.unwrap_or(1), &opts).join("\x0c"))
}

/// Count pages without extracting anything.
#[napi]
pub fn page_count(path: String, password: Option<String>) -> Result<u32> {
    let pw = password.unwrap_or_default();
    let doc = prasasti::Document::open_with_password(&path, pw.as_bytes()).map_err(to_err)?;
    Ok(doc.page_count() as u32)
}

/// Library version.
#[napi]
pub fn version() -> String {
    prasasti::VERSION.to_string()
}
