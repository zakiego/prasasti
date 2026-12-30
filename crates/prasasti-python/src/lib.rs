//! Python bindings for prasasti.

use std::collections::HashMap;
use std::path::PathBuf;

use pyo3::exceptions::{PyIOError, PyIndexError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyByteArray, PyBytes, PyDict};

fn to_py_err(e: prasasti::Error) -> PyErr {
    match e {
        prasasti::Error::Io(e) => PyIOError::new_err(e.to_string()),
        prasasti::Error::PageOutOfRange(i) => PyIndexError::new_err(format!("page {i} out of range")),
        other => PyValueError::new_err(other.to_string()),
    }
}

fn open_source(py: Python<'_>, source: &Bound<'_, PyAny>, password: Option<&str>) -> PyResult<prasasti::Document> {
    let pw = password.unwrap_or("").as_bytes().to_vec();
    if source.is_instance_of::<PyBytes>() || source.is_instance_of::<PyByteArray>() {
        let bytes: Vec<u8> = source.extract()?;
        return py.detach(move || prasasti::Document::from_bytes_with_password(bytes, &pw)).map_err(to_py_err);
    }
    if let Ok(path) = source.extract::<PathBuf>() {
        return py.detach(move || prasasti::Document::open_with_password(&path, &pw)).map_err(to_py_err);
    }
    Err(PyTypeError::new_err("expected a file path or bytes"))
}

/// "auto", "geometry" or "tags"; anything else is a ValueError.
fn options(order: &str) -> PyResult<prasasti::TextOptions> {
    let order: prasasti::Order = order.parse().map_err(|e: prasasti::UnknownOrder| PyValueError::new_err(e.to_string()))?;
    Ok(prasasti::TextOptions::with_order(order))
}

fn rect(v: [f32; 4]) -> (f64, f64, f64, f64) {
    (v[0] as f64, v[1] as f64, v[2] as f64, v[3] as f64)
}

fn point(v: [f32; 2]) -> (f64, f64) {
    (v[0] as f64, v[1] as f64)
}

fn span_dict<'py>(py: Python<'py>, s: &prasasti::pdf::Span) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("text", &s.text)?;
    d.set_item("bbox", rect(s.bbox))?;
    d.set_item("origin", point(s.origin))?;
    d.set_item("end", point(s.end))?;
    d.set_item("dir", point(s.dir))?;
    d.set_item("ascent", s.ascent as f64)?;
    d.set_item("descent", s.descent as f64)?;
    d.set_item("size", s.size as f64)?;
    d.set_item("font", &s.font)?;
    d.set_item("font_flags", s.font_flags)?;
    d.set_item("bold", s.bold)?;
    d.set_item("italic", s.italic)?;
    d.set_item("serif", s.serif)?;
    d.set_item("mono", s.mono)?;
    d.set_item("color", s.color)?;
    d.set_item("rise", s.rise as f64)?;
    d.set_item("render_mode", s.render_mode)?;
    d.set_item("invisible", s.invisible())?;
    let op = PyDict::new(py);
    op.set_item("stream", s.op.stream.map(|r| (r.num, r.gen)))?;
    op.set_item("start", s.op.start)?;
    op.set_item("end", s.op.end)?;
    d.set_item("op", op)?;
    Ok(d)
}

fn line_dict<'py>(py: Python<'py>, l: &prasasti::pdf::Line) -> PyResult<Bound<'py, PyDict>> {
    let d = PyDict::new(py);
    d.set_item("text", &l.text)?;
    d.set_item("bbox", rect(l.bbox))?;
    d.set_item("dir", point(l.dir))?;
    let spans = l.spans.iter().map(|s| span_dict(py, s)).collect::<PyResult<Vec<_>>>()?;
    d.set_item("spans", spans)?;
    Ok(d)
}

fn extract_all(doc: &prasasti::Document, threads: usize, opts: &prasasti::TextOptions) -> Vec<String> {
    if threads == 1 { doc.extract_text_with(opts) } else { doc.extract_text_parallel_with(threads, opts) }
}

/// An open document (PDF or plain text, detected from the content).
///
/// >>> doc = prasasti.Document("paper.pdf")
/// >>> doc.page_count
/// >>> pages = doc.extract_text()
#[pyclass(frozen, module = "prasasti")]
pub struct Document {
    inner: prasasti::Document,
}

#[pymethods]
impl Document {
    #[new]
    #[pyo3(signature = (source, password = None))]
    fn new(py: Python<'_>, source: &Bound<'_, PyAny>, password: Option<&str>) -> PyResult<Self> {
        Ok(Document { inner: open_source(py, source, password)? })
    }

    /// The detected format: "pdf" or "txt".
    #[getter]
    fn format(&self) -> &'static str {
        self.inner.format().name()
    }

    /// Number of pages.
    #[getter]
    fn page_count(&self) -> usize {
        self.inner.page_count()
    }

    fn __len__(&self) -> usize {
        self.inner.page_count()
    }

    /// True if the file is encrypted (it was opened with the given password).
    #[getter]
    fn is_encrypted(&self) -> bool {
        self.inner.is_encrypted()
    }

    /// True if the file was damaged and its structure had to be rebuilt.
    #[getter]
    fn was_recovered(&self) -> bool {
        self.inner.was_recovered()
    }

    /// True if the file is a tagged PDF whose structure tree can be used.
    #[getter]
    fn is_tagged(&self, py: Python<'_>) -> bool {
        let doc = &self.inner;
        py.detach(move || doc.is_tagged())
    }

    /// Document information (Title, Author, ...).
    #[getter]
    fn metadata(&self) -> HashMap<String, String> {
        self.inner.metadata().into_iter().collect()
    }

    /// Text of every page as a list of strings, in reading order.
    /// `threads=0` uses every core; the default is one thread. `order`:
    /// "auto" (tag order on pages whose tags can be trusted, positions
    /// elsewhere), "geometry" (positions only) or "tags" (tag order wherever
    /// there are tags).
    #[pyo3(signature = (threads = 1, order = "auto"))]
    fn extract_text(&self, py: Python<'_>, threads: usize, order: &str) -> PyResult<Vec<String>> {
        let opts = options(order)?;
        let doc = &self.inner;
        Ok(py.detach(move || extract_all(doc, threads, &opts)))
    }

    /// Text of all pages joined by form feeds.
    #[pyo3(signature = (threads = 1, order = "auto"))]
    fn text(&self, py: Python<'_>, threads: usize, order: &str) -> PyResult<String> {
        let opts = options(order)?;
        let doc = &self.inner;
        Ok(py.detach(move || extract_all(doc, threads, &opts).join("\x0c")))
    }

    /// Text of one page (0-based).
    #[pyo3(signature = (index, order = "auto"))]
    fn page_text(&self, py: Python<'_>, index: usize, order: &str) -> PyResult<String> {
        let opts = options(order)?;
        let doc = &self.inner;
        py.detach(move || doc.page_text_with(index, &opts)).map_err(to_py_err)
    }

    /// The lines of one page (0-based) in reading order, as dicts with
    /// "text", "bbox", "dir" and "spans". Each span is a dict with "text",
    /// "bbox", "origin", "end", "dir", "ascent", "descent", "size", "font",
    /// "font_flags", "bold", "italic", "serif", "mono", "color" (0xRRGGBB),
    /// "rise", "render_mode", "invisible" and "op" (the content stream as
    /// (object number, generation) or None, and the "start" and "end" byte
    /// offsets of the operation that drew it in its decoded data).
    /// Coordinates are PDF user space: points, y up, before rotation. The
    /// order is "geometry"'s. PDF only.
    fn spans<'py>(&self, py: Python<'py>, index: usize) -> PyResult<Vec<Bound<'py, PyDict>>> {
        let doc = &self.inner;
        let lines = py.detach(move || doc.page_spans(index)).map_err(to_py_err)?;
        lines.iter().map(|l| line_dict(py, l)).collect()
    }

    /// The boxes and rotation of one page (0-based): a dict with
    /// "media_box", "crop_box" (x0, y0, x1, y1), "rotate" (0, 90, 180 or
    /// 270, clockwise), "width" and "height" (the crop box as shown,
    /// rotation applied). PDF only.
    fn page_box<'py>(&self, py: Python<'py>, index: usize) -> PyResult<Bound<'py, PyDict>> {
        let b = self.inner.page_box(index).map_err(to_py_err)?;
        let d = PyDict::new(py);
        d.set_item("media_box", (b.media_box[0], b.media_box[1], b.media_box[2], b.media_box[3]))?;
        d.set_item("crop_box", (b.crop_box[0], b.crop_box[1], b.crop_box[2], b.crop_box[3]))?;
        d.set_item("rotate", b.rotate)?;
        d.set_item("width", b.width)?;
        d.set_item("height", b.height)?;
        Ok(d)
    }

    /// (width, height) of one page (0-based) as shown: the crop box,
    /// rotation applied. PDF only.
    fn page_size(&self, index: usize) -> PyResult<(f64, f64)> {
        let b = self.inner.page_box(index).map_err(to_py_err)?;
        Ok((b.width, b.height))
    }

    fn __repr__(&self) -> String {
        format!("<prasasti.Document format={} pages={}>", self.inner.format(), self.inner.page_count())
    }
}

/// Extract all text from a path or bytes, pages joined by form feeds.
#[pyfunction]
#[pyo3(signature = (source, password = None, threads = 1, order = "auto"))]
fn extract_text(py: Python<'_>, source: &Bound<'_, PyAny>, password: Option<&str>, threads: usize, order: &str) -> PyResult<String> {
    let opts = options(order)?;
    let doc = open_source(py, source, password)?;
    Ok(py.detach(move || extract_all(&doc, threads, &opts).join("\x0c")))
}

/// Count pages without extracting anything.
#[pyfunction]
#[pyo3(signature = (source, password = None))]
fn page_count(py: Python<'_>, source: &Bound<'_, PyAny>, password: Option<&str>) -> PyResult<usize> {
    let doc = open_source(py, source, password)?;
    Ok(doc.page_count())
}

#[pymodule]
mod _prasasti {
    #[pymodule_export]
    use super::{Document, extract_text, page_count};

    #[pymodule_export]
    const __version__: &str = prasasti::VERSION;
}
