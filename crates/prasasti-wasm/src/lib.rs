//! WebAssembly build of prasasti's PDF engine, for browsers and Cloudflare
//! Workers. Built without the `mmap` and `parallel` features: a document is
//! opened from bytes and read on one thread.
//!
//! ```js
//! import init, { Document } from "./prasasti_wasm.js";
//! await init();
//! const doc = new Document(new Uint8Array(await file.arrayBuffer()));
//! doc.pageCount;          // number of pages
//! doc.extractText();      // ["page 1 text", ...]
//! doc.spans(0);           // lines of styled spans
//! doc.free();             // release the memory now, not at garbage collection
//! ```
//!
//! A panic can't be caught on this target: it ends the call with a
//! `RuntimeError` ("unreachable"), and the instance should be dropped.

use serde::Serialize;
use wasm_bindgen::prelude::*;

fn err(e: prasasti_pdf::Error) -> JsError {
    JsError::new(&e.to_string())
}

fn order(order: Option<String>) -> Result<prasasti_pdf::TextOptions, JsError> {
    let order = match order {
        Some(o) => o.parse::<prasasti_pdf::Order>().map_err(|e| JsError::new(&e.to_string()))?,
        None => prasasti_pdf::Order::Auto,
    };
    Ok(prasasti_pdf::TextOptions::with_order(order))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StreamRef {
    num: u32,
    gen: u16,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TextOp {
    stream: Option<StreamRef>,
    start: usize,
    end: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Span<'a> {
    text: &'a str,
    bbox: [f32; 4],
    origin: [f32; 2],
    end: [f32; 2],
    dir: [f32; 2],
    ascent: f32,
    descent: f32,
    size: f32,
    font: &'a str,
    font_flags: u32,
    bold: bool,
    italic: bool,
    serif: bool,
    mono: bool,
    color: u32,
    rise: f32,
    render_mode: u8,
    invisible: bool,
    op: TextOp,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Line<'a> {
    text: &'a str,
    bbox: [f32; 4],
    dir: [f32; 2],
    spans: Vec<Span<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PageBox {
    media_box: [f64; 4],
    crop_box: [f64; 4],
    rotate: u32,
    width: f64,
    height: f64,
}

fn span(s: &prasasti_pdf::Span) -> Span<'_> {
    Span {
        text: &s.text,
        bbox: s.bbox,
        origin: s.origin,
        end: s.end,
        dir: s.dir,
        ascent: s.ascent,
        descent: s.descent,
        size: s.size,
        font: &s.font,
        font_flags: s.font_flags,
        bold: s.bold,
        italic: s.italic,
        serif: s.serif,
        mono: s.mono,
        color: s.color,
        rise: s.rise,
        render_mode: s.render_mode,
        invisible: s.invisible(),
        op: TextOp { stream: s.op.stream.map(|r| StreamRef { num: r.num, gen: r.gen }), start: s.op.start, end: s.op.end },
    }
}

fn to_js<T: Serialize>(v: &T) -> Result<JsValue, JsError> {
    v.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).map_err(|e| JsError::new(&e.to_string()))
}

/// An open PDF document.
#[wasm_bindgen]
pub struct Document {
    inner: prasasti_pdf::Document,
}

#[wasm_bindgen]
impl Document {
    /// Open a PDF from its bytes. The bytes are copied into the module's
    /// memory. `password` opens an encrypted file.
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8], password: Option<String>) -> Result<Document, JsError> {
        let pw = password.unwrap_or_default();
        prasasti_pdf::Document::from_bytes_with_password(bytes.to_vec(), pw.as_bytes()).map(|inner| Document { inner }).map_err(err)
    }

    #[wasm_bindgen(getter, js_name = pageCount)]
    pub fn page_count(&self) -> usize {
        self.inner.page_count()
    }

    #[wasm_bindgen(getter, js_name = isEncrypted)]
    pub fn is_encrypted(&self) -> bool {
        self.inner.is_encrypted()
    }

    #[wasm_bindgen(getter, js_name = wasRecovered)]
    pub fn was_recovered(&self) -> bool {
        self.inner.was_recovered()
    }

    /// Text of one page (0-based) in reading order. `order`: "auto" (the
    /// default), "geometry" or "tags".
    #[wasm_bindgen(js_name = pageText)]
    pub fn page_text(&self, index: usize, order_name: Option<String>) -> Result<String, JsError> {
        self.inner.page_text_with(index, &order(order_name)?).map_err(err)
    }

    /// Text of every page, in reading order.
    #[wasm_bindgen(js_name = extractText)]
    pub fn extract_text(&self, order_name: Option<String>) -> Result<Vec<String>, JsError> {
        Ok(self.inner.extract_text_with(&order(order_name)?))
    }

    /// The lines of one page (0-based) in reading order ("geometry"), each
    /// `{ text, bbox, dir, spans }`. Coordinates are PDF user space: points,
    /// y up, before rotation.
    pub fn spans(&self, index: usize) -> Result<JsValue, JsError> {
        let lines = self.inner.page_spans(index).map_err(err)?;
        let out: Vec<Line> = lines
            .iter()
            .map(|l| Line { text: &l.text, bbox: l.bbox, dir: l.dir, spans: l.spans.iter().map(span).collect() })
            .collect();
        to_js(&out)
    }

    /// `{ mediaBox, cropBox, rotate, width, height }` of one page (0-based).
    #[wasm_bindgen(js_name = pageBox)]
    pub fn page_box(&self, index: usize) -> Result<JsValue, JsError> {
        let b = self.inner.page_box(index).map_err(err)?;
        to_js(&PageBox { media_box: b.media_box, crop_box: b.crop_box, rotate: b.rotate, width: b.width, height: b.height })
    }
}

/// Library version.
#[wasm_bindgen]
pub fn version() -> String {
    prasasti_pdf::VERSION.to_string()
}
