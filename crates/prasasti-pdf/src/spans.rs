//! Styled text in reading order: the lines of a page, each a list of spans
//! that know their box, font, colour and the operation that drew them, and
//! the page's boxes and rotation.
//!
//! Coordinates are PDF user space: points, y up, before `/Rotate` is applied.
//! [`PageBox`] gives what is needed to turn them into what a viewer shows.

use crate::layout;
use crate::object::ObjRef;
use crate::text::{PageRuns, Shown};

/// A page's boxes and rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageBox {
    /// `/MediaBox` as x0, y0, x1, y1 (x0 < x1, y0 < y1).
    pub media_box: [f64; 4],
    /// `/CropBox` cut to the media box: the part a viewer shows. The media
    /// box when there is none.
    pub crop_box: [f64; 4],
    /// `/Rotate`, clockwise, as 0, 90, 180 or 270.
    pub rotate: u32,
    /// Size of the crop box as shown, rotation applied: width and height
    /// swap at 90 and 270.
    pub width: f64,
    pub height: f64,
}

impl PageBox {
    pub(crate) fn new(media_box: [f64; 4], crop_box: [f64; 4], rotate: i32) -> PageBox {
        let r = ((rotate as i64).rem_euclid(360) as f64 / 90.0).round() as u32 % 4 * 90;
        let (w, h) = (crop_box[2] - crop_box[0], crop_box[3] - crop_box[1]);
        let (width, height) = if r % 180 == 90 { (h, w) } else { (w, h) };
        PageBox { media_box, crop_box, rotate: r, width, height }
    }
}

/// Where a span was drawn: the content stream and the byte range of the
/// text-showing operation (`Tj`, `TJ`, `'` or `"`, operands included) in its
/// decoded data. Removing those bytes, or the strings in them, removes the
/// text. The stream is the page's own (one of its `/Contents`) or a form
/// XObject's, which other pages may share.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextOp {
    /// The stream object; `None` for a stream that is not an indirect object.
    pub stream: Option<ObjRef>,
    pub start: usize,
    pub end: usize,
}

/// Text of one operation in one style, on one baseline.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    /// The glyph box: the baseline from `origin` to `end`, `ascent` above
    /// and `descent` below it, as x0, y0, x1, y1. On turned text it is the
    /// box around the turned glyphs.
    pub bbox: [f32; 4],
    /// Start and end of the baseline, rise included.
    pub origin: [f32; 2],
    pub end: [f32; 2],
    /// Unit vector along the baseline: [1, 0] for upright text.
    pub dir: [f32; 2],
    /// Height of the font's ascent above the baseline and its descent below
    /// it (negative), from the font descriptor.
    pub ascent: f32,
    pub descent: f32,
    /// Font size in user space.
    pub size: f32,
    /// `/BaseFont` without a subset prefix; empty when the font has none.
    pub font: String,
    /// `/Flags` of the font descriptor; 0 when there is none.
    pub font_flags: u32,
    pub bold: bool,
    pub italic: bool,
    /// The font has serifs, by its flags or its name.
    pub serif: bool,
    /// Fixed pitch, by its flags or its name.
    pub mono: bool,
    /// Fill colour as 0xRRGGBB: grey, CMYK and Lab are converted, a
    /// Separation or DeviceN tint is ink on white, a pattern is black.
    pub color: u32,
    /// Text rise (`Ts`) in user space: above 0 for a superscript drawn with it.
    pub rise: f32,
    /// Text render mode (`Tr`): 0 fill, 1 stroke, 2 fill and stroke, 3
    /// invisible (the text layer of a scan); 4 to 7 the same, added to the clip.
    pub render_mode: u8,
    pub op: TextOp,
}

impl Span {
    /// Not painted: render mode 3 or 7.
    pub fn invisible(&self) -> bool {
        self.render_mode == 3 || self.render_mode == 7
    }
}

/// One line of text in reading order.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The line as the page text has it: its spans, with the spaces reading
    /// order puts between them.
    pub text: String,
    /// The box around its spans.
    pub bbox: [f32; 4],
    /// The baseline direction of its first span.
    pub dir: [f32; 2],
    pub spans: Vec<Span>,
}

/// The lines of a page whose runs were read with their pieces, laid out as
/// `layout_spans` gives: `out` is the page text and `placed` where each run
/// landed in it, in order.
pub(crate) fn lines(page: &PageRuns, out: &str, placed: &[layout::Span]) -> Vec<Line> {
    // start of each output line
    let mut starts = vec![0usize];
    starts.extend(out.match_indices('\n').map(|(i, _)| i + 1));
    let mut lines: Vec<Line> = Vec::new();
    let mut cur: Option<usize> = None;
    for p in placed {
        let k = starts.partition_point(|&s| s <= p.start as usize) - 1;
        if cur != Some(k) {
            let end = starts.get(k + 1).map_or(out.len(), |&s| s - 1);
            lines.push(Line { text: out[starts[k]..end].to_string(), bbox: [0.0; 4], dir: [1.0, 0.0], spans: Vec::new() });
            cur = Some(k);
        }
        let Some(r) = page.runs.get(p.run as usize) else { continue };
        let line = lines.last_mut().expect("a line was pushed");
        let first = page.shown.partition_point(|s| s.end <= r.start);
        for s in page.shown[first..].iter().take_while(|s| s.start < r.end) {
            line.spans.push(span(page, s));
        }
    }
    lines.retain(|l| !l.spans.is_empty());
    for l in &mut lines {
        l.dir = l.spans[0].dir;
        l.bbox = l.spans.iter().skip(1).fold(l.spans[0].bbox, |b, s| {
            [b[0].min(s.bbox[0]), b[1].min(s.bbox[1]), b[2].max(s.bbox[2]), b[3].max(s.bbox[3])]
        });
    }
    lines
}

fn span(page: &PageRuns, s: &Shown) -> Span {
    let font = &page.fonts[s.font as usize];
    let text = page.text.get(s.start as usize..s.end as usize).unwrap_or("").to_string();
    let up = [s.up[0], s.up[1]];
    let up_len = (up[0] * up[0] + up[1] * up[1]).sqrt();
    let (bx, by) = (s.x1 - s.x0, s.y1 - s.y0);
    let base_len = (bx * bx + by * by).sqrt();
    // across the baseline, to the right of `up`
    let right = if up_len > 0.0 { [up[1] / up_len, -up[0] / up_len] } else { [1.0, 0.0] };
    let dir = if base_len > 1e-6 { [bx / base_len, by / base_len] } else if font.vertical { [-up[0] / up_len.max(1e-6), -up[1] / up_len.max(1e-6)] } else { right };
    let corners: [[f32; 2]; 4] = if font.vertical {
        // vertical writing: glyphs are centred on a baseline that runs down
        let half = [right[0] * 0.5 * s.size, right[1] * 0.5 * s.size];
        [
            [s.x0 - half[0], s.y0 - half[1]],
            [s.x0 + half[0], s.y0 + half[1]],
            [s.x1 - half[0], s.y1 - half[1]],
            [s.x1 + half[0], s.y1 + half[1]],
        ]
    } else {
        let (a, d) = (font.ascent, font.descent);
        [
            [s.x0 + up[0] * a, s.y0 + up[1] * a],
            [s.x0 + up[0] * d, s.y0 + up[1] * d],
            [s.x1 + up[0] * a, s.y1 + up[1] * a],
            [s.x1 + up[0] * d, s.y1 + up[1] * d],
        ]
    };
    let bbox = corners.iter().skip(1).fold([corners[0][0], corners[0][1], corners[0][0], corners[0][1]], |b, c| {
        [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[0]), b[3].max(c[1])]
    });
    Span {
        text,
        bbox,
        origin: [s.x0, s.y0],
        end: [s.x1, s.y1],
        dir,
        ascent: font.ascent * up_len,
        descent: font.descent * up_len,
        size: s.size,
        font: font.name.clone(),
        font_flags: font.flags,
        bold: font.style.bold,
        italic: font.style.italic,
        serif: font.style.serif,
        mono: font.style.mono,
        color: s.color,
        rise: s.rise,
        render_mode: s.render,
        op: TextOp { stream: s.stream, start: s.op_start as usize, end: s.op_end as usize },
    }
}

#[cfg(test)]
mod tests {
    use crate::{Document, Order, TextOptions};

    /// A PDF of these objects, numbered from 1; object 1 is the catalog.
    fn pdf(objs: &[String]) -> Document {
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", i + 1, o).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        Document::from_bytes(out).unwrap()
    }

    fn stream(dict: &str, data: &str) -> String {
        format!("<< {dict} /Length {} >>\nstream\n{data}\nendstream", data.len())
    }

    const HELVETICA: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";

    /// One page: objects 1 catalog, 2 pages, 3 page, 4 Helvetica, 5 contents,
    /// then `extra` from 6. `/F1` is Helvetica unless `resources` has its own
    /// `/Font`.
    fn one_page(page: &str, resources: &str, content: &str, extra: &[String]) -> Document {
        let fonts = if resources.contains("/Font") { "" } else { "/Font << /F1 4 0 R >>" };
        let mut objs = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_string(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {page} /Resources << {fonts} {resources} >> /Contents 5 0 R >>"),
            HELVETICA.to_string(),
            stream("", content),
        ];
        objs.extend(extra.iter().cloned());
        pdf(&objs)
    }

    /// The bytes of the operation that drew a span.
    fn op_text(doc: &Document, op: &super::TextOp) -> String {
        let o = doc.get(op.stream.expect("an indirect stream"));
        let data = doc.decode_stream(o.as_stream().unwrap());
        String::from_utf8_lossy(&data[op.start..op.end]).into_owned()
    }

    fn texts(lines: &[super::Line]) -> Vec<Vec<String>> {
        lines.iter().map(|l| l.spans.iter().map(|s| s.text.clone()).collect()).collect()
    }

    #[test]
    fn basic_lines_fonts_boxes_and_operations() {
        let doc = one_page("", "", "BT /F1 12 Tf 72 700 Td (Hello world) Tj 0 -14 Td [(Kern)-20(ing)] TJ ET", &[]);
        let lines = doc.page_spans(0).unwrap();
        assert_eq!(texts(&lines), [vec!["Hello world"], vec!["Kerning"]]);
        let s = &lines[0].spans[0];
        assert_eq!(lines[0].text, "Hello world");
        assert_eq!(s.font, "Helvetica");
        assert_eq!((s.size, s.color, s.render_mode, s.rise), (12.0, 0, 0, 0.0));
        assert!(!s.bold && !s.italic && !s.serif && !s.mono);
        assert_eq!(s.origin, [72.0, 700.0]);
        assert_eq!(s.dir, [1.0, 0.0]);
        // ascent and descent default to 0.8 and -0.2 em without a descriptor
        assert!((s.bbox[1] - 697.6).abs() < 1e-3 && (s.bbox[3] - 709.6).abs() < 1e-3, "{:?}", s.bbox);
        assert_eq!(s.bbox[0], 72.0);
        assert!(s.bbox[2] > 130.0 && s.bbox[2] < 140.0);
        assert_eq!(op_text(&doc, &s.op), "(Hello world) Tj");
        // a TJ that kerns inside a word is one span, the whole operation
        assert_eq!(op_text(&doc, &lines[1].spans[0].op), "[(Kern)-20(ing)] TJ");
    }

    #[test]
    fn spaced_tj_pieces_are_spans_of_one_operation() {
        let doc = one_page("", "", "BT /F1 12 Tf 72 700 Td [(Hello) -3000 (World)] TJ ET", &[]);
        let lines = doc.page_spans(0).unwrap();
        assert_eq!(texts(&lines), [vec!["Hello", "World"]]);
        assert_eq!(lines[0].text, "Hello World");
        assert_eq!(lines[0].spans[0].op, lines[0].spans[1].op);
    }

    #[test]
    fn styles_colours_render_mode_and_rise() {
        let f2 = "<< /Type /Font /Subtype /Type1 /BaseFont /Times-BoldItalic >>".to_string();
        let f3 = "<< /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+MyFont /FontDescriptor 8 0 R >>".to_string();
        let fd = "<< /Type /FontDescriptor /FontName /ABCDEF+MyFont /Flags 66 /FontWeight 700 /ItalicAngle -12 /Ascent 900 /Descent -300 >>".to_string();
        let c = "BT /F1 10 Tf 72 700 Td 1 0 0 rg (red) Tj 0 -20 Td 0.5 g (gray) Tj 0 -20 Td 0 1 1 0 k (cmyk red) Tj \
                 0 -20 Td /DeviceCMYK cs 0.2 0 0 0 sc (cyan tint) Tj 0 -20 Td 0 g 3 Tr (ocr layer) Tj 0 Tr \
                 0 -20 Td /F2 10 Tf (times) Tj 0 -20 Td /F3 10 Tf (mine) Tj 5 Ts (sup) Tj ET";
        let doc = one_page("", "/Font << /F1 4 0 R /F2 6 0 R /F3 7 0 R >>", c, &[f2, f3, fd]);
        let all: Vec<super::Span> = doc.page_spans(0).unwrap().into_iter().flat_map(|l| l.spans).collect();
        let by = |t: &str| all.iter().find(|s| s.text == t).unwrap_or_else(|| panic!("no span {t:?} in {all:?}"));
        assert_eq!(by("red").color, 0xFF0000);
        assert_eq!(by("gray").color, 0x808080);
        assert_eq!(by("cmyk red").color, 0xFF0000);
        assert_eq!(by("cyan tint").color, 0xCCFFFF);
        assert_eq!(by("ocr layer").render_mode, 3);
        assert!(by("ocr layer").invisible() && !by("red").invisible());
        let t = by("times");
        assert_eq!(t.font, "Times-BoldItalic");
        assert!(t.bold && t.italic && t.serif && !t.mono);
        let m = by("mine");
        assert_eq!((m.font.as_str(), m.font_flags), ("MyFont", 66));
        assert!(m.bold && m.italic && m.serif);
        assert!((m.ascent - 9.0).abs() < 1e-4 && (m.descent + 3.0).abs() < 1e-4);
        let sup = by("sup");
        assert_eq!(sup.rise, 5.0);
        assert_eq!(sup.origin[1], m.origin[1] + 5.0);
    }

    #[test]
    fn rotated_page_and_turned_text() {
        let c = "BT /F1 10 Tf 0 1 -1 0 100 100 Tm (up the page) Tj ET";
        let doc = one_page("/Rotate 90 /CropBox [10 20 300 400]", "", c, &[]);
        let b = doc.page_box(0).unwrap();
        assert_eq!(b.rotate, 90);
        assert_eq!(b.media_box, [0.0, 0.0, 612.0, 792.0]);
        assert_eq!(b.crop_box, [10.0, 20.0, 300.0, 400.0]);
        assert_eq!((b.width, b.height), (380.0, 290.0));
        let s = &doc.page_spans(0).unwrap()[0].spans[0];
        assert_eq!(s.text, "up the page");
        assert!(s.dir[0].abs() < 1e-6 && (s.dir[1] - 1.0).abs() < 1e-6, "{:?}", s.dir);
        // the glyphs stand to the left of a baseline running up
        assert!((s.bbox[0] - 92.0).abs() < 1e-3 && (s.bbox[2] - 102.0).abs() < 1e-3, "{:?}", s.bbox);
        assert_eq!(s.bbox[1], 100.0);
        assert!(s.bbox[3] > 140.0);
        assert!(doc.page_box(1).is_err());
    }

    #[test]
    fn page_box_rotation_is_normalized() {
        assert_eq!(super::PageBox::new([0.0; 4], [0.0, 0.0, 10.0, 20.0], -90).rotate, 270);
        assert_eq!(super::PageBox::new([0.0; 4], [0.0, 0.0, 10.0, 20.0], 450).rotate, 90);
        let b = super::PageBox::new([0.0; 4], [0.0, 0.0, 10.0, 20.0], 180);
        assert_eq!((b.rotate, b.width, b.height), (180, 10.0, 20.0));
    }

    #[test]
    fn type3_font_boxes_come_from_its_bbox_and_matrix() {
        let t3 = "<< /Type /Font /Subtype /Type3 /FontBBox [0 -30 100 70] /FontMatrix [0.01 0 0 0.01 0 0] \
                  /CharProcs << /a 7 0 R /b 7 0 R >> /Encoding << /Type /Encoding /Differences [97 /a /b] >> \
                  /FirstChar 97 /LastChar 98 /Widths [60 60] /Resources << >> >>"
            .to_string();
        let proc_ = stream("", "60 0 0 -30 60 70 d1 0 0 60 60 re f");
        let doc = one_page("", "/Font << /T3 6 0 R >>", "BT /T3 10 Tf 72 700 Td (abba) Tj ET", &[t3, proc_]);
        let s = &doc.page_spans(0).unwrap()[0].spans[0];
        assert_eq!(s.text, "abba");
        assert!((s.ascent - 7.0).abs() < 1e-4 && (s.descent + 3.0).abs() < 1e-4, "{} {}", s.ascent, s.descent);
        // four glyphs 60 units wide at 0.01: 0.6 em each
        assert!((s.end[0] - (72.0 + 24.0)).abs() < 1e-3, "{:?}", s.end);
        assert_eq!(s.font, "");
    }

    #[test]
    fn text_in_a_form_xobject_points_at_the_form() {
        let form = stream("/Type /XObject /Subtype /Form /BBox [0 0 612 792] /Matrix [1 0 0 1 10 20] /Resources << /Font << /F1 4 0 R >> >>", "BT /F1 9 Tf 50 50 Td (in the form) Tj ET");
        let doc = one_page("", "/XObject << /Fm1 6 0 R >>", "BT /F1 9 Tf 72 700 Td (on the page) Tj ET /Fm1 Do", &[form]);
        let lines = doc.page_spans(0).unwrap();
        assert_eq!(texts(&lines), [vec!["on the page"], vec!["in the form"]]);
        let f = &lines[1].spans[0];
        assert_eq!(f.op.stream, Some(crate::ObjRef::new(6, 0)));
        assert_eq!(op_text(&doc, &f.op), "(in the form) Tj");
        assert_eq!(f.origin, [60.0, 70.0]);
        assert_eq!(lines[0].spans[0].op.stream, Some(crate::ObjRef::new(5, 0)));
    }

    #[test]
    fn operations_in_a_contents_array_point_at_their_own_stream() {
        let objs = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents [5 0 R 6 0 R] >>".to_string(),
            HELVETICA.to_string(),
            stream("", "BT /F1 12 Tf 72 700 Td (first) Tj"),
            stream("", "( and second) Tj ET"),
        ];
        let doc = pdf(&objs);
        let lines = doc.page_spans(0).unwrap();
        assert_eq!(texts(&lines), [vec!["first", " and second"]]);
        let (a, b) = (&lines[0].spans[0].op, &lines[0].spans[1].op);
        assert_eq!(a.stream, Some(crate::ObjRef::new(5, 0)));
        assert_eq!(b.stream, Some(crate::ObjRef::new(6, 0)));
        assert_eq!(op_text(&doc, a), "(first) Tj");
        assert_eq!(op_text(&doc, b), "( and second) Tj");
    }

    #[test]
    fn lines_match_the_geometric_page_text() {
        let mut c = String::from("BT /F1 10 Tf ");
        for (x, col) in [(72, "left"), (320, "right")] {
            for i in 0..8 {
                c.push_str(&format!("1 0 0 1 {x} {} Tm ({col} column line {i} with words) Tj ", 700 - 12 * i));
            }
        }
        c.push_str("ET");
        let doc = one_page("", "", &c, &[]);
        let lines = doc.page_spans(0).unwrap();
        let joined: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(joined.join("\n"), doc.page_text_with(0, &TextOptions::with_order(Order::Geometry)).unwrap());
        assert!(lines[0].text.starts_with("left") && lines[8].text.starts_with("right"));
        assert!(doc.page_spans(3).is_err());
    }
}
