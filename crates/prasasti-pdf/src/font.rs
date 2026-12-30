//! Fonts: mapping character codes to Unicode and to glyph widths.

use std::sync::Arc;

use crate::cmap::{CMap, CodeRange, FxMap, Uni};
use crate::document::Document;
use crate::object::{Dict, Object, ObjRef};
use crate::tables;

/// PDFDocEncoding to Unicode.
pub fn pdfdoc_char(b: u8) -> char {
    match b {
        0x18 => '\u{02D8}',
        0x19 => '\u{02C7}',
        0x1A => '\u{02C6}',
        0x1B => '\u{02D9}',
        0x1C => '\u{02DD}',
        0x1D => '\u{02DB}',
        0x1E => '\u{02DA}',
        0x1F => '\u{02DC}',
        0x80 => '\u{2022}',
        0x81 => '\u{2020}',
        0x82 => '\u{2021}',
        0x83 => '\u{2026}',
        0x84 => '\u{2014}',
        0x85 => '\u{2013}',
        0x86 => '\u{0192}',
        0x87 => '\u{2044}',
        0x88 => '\u{2039}',
        0x89 => '\u{203A}',
        0x8A => '\u{2212}',
        0x8B => '\u{2030}',
        0x8C => '\u{201E}',
        0x8D => '\u{201C}',
        0x8E => '\u{201D}',
        0x8F => '\u{2018}',
        0x90 => '\u{2019}',
        0x91 => '\u{201A}',
        0x92 => '\u{2122}',
        0x93 => '\u{FB01}',
        0x94 => '\u{FB02}',
        0x95 => '\u{0141}',
        0x96 => '\u{0152}',
        0x97 => '\u{0160}',
        0x98 => '\u{0178}',
        0x99 => '\u{017D}',
        0x9A => '\u{0131}',
        0x9B => '\u{0142}',
        0x9C => '\u{0153}',
        0x9D => '\u{0161}',
        0x9E => '\u{017E}',
        0xA0 => '\u{20AC}',
        _ => b as char,
    }
}

fn lookup_sorted<'a>(table: &'a [(&'static str, &'static str)], name: &str) -> Option<&'a str> {
    table.binary_search_by(|(k, _)| k.as_bytes().cmp(name.as_bytes())).ok().map(|i| table[i].1)
}

/// Expand ligature code points to plain letters (as most extractors do).
fn expand_ligature(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{FB00}' => "ff",
        '\u{FB01}' => "fi",
        '\u{FB02}' => "fl",
        '\u{FB03}' => "ffi",
        '\u{FB04}' => "ffl",
        '\u{FB05}' | '\u{FB06}' => "st",
        _ => return None,
    })
}

pub(crate) fn normalize_uni(u: Uni) -> Uni {
    match &u {
        Uni::Char(c) => match expand_ligature(*c) {
            Some(s) => Uni::Str(s.into()),
            None => u,
        },
        Uni::Str(s) => {
            if s.chars().any(|c| expand_ligature(c).is_some()) {
                let mut out = String::new();
                for c in s.chars() {
                    match expand_ligature(c) {
                        Some(e) => out.push_str(e),
                        None => out.push(c),
                    }
                }
                Uni::Str(out.into_boxed_str())
            } else {
                u
            }
        }
    }
}

/// Map a glyph name to Unicode using the Adobe Glyph List and the common
/// naming conventions (uniXXXX, uXXXX, ligature underscores, suffixes).
pub fn glyph_name_to_unicode(name: &str) -> Option<Uni> {
    if name.is_empty() || name == ".notdef" {
        return None;
    }
    if let Some(s) = lookup_sorted(tables::GLYPH_LIST, name) {
        return Uni::from_string(s.to_string());
    }
    // strip a suffix like "a.sc" or "one.oldstyle"
    if let Some(dot) = name.find('.') {
        if dot > 0 {
            return glyph_name_to_unicode(&name[..dot]);
        }
        return None;
    }
    if name.contains('_') {
        let mut s = String::new();
        for part in name.split('_') {
            match glyph_name_to_unicode(part) {
                Some(u) => u.push_to(&mut s),
                None => return None,
            }
        }
        return Uni::from_string(s);
    }
    if let Some(hex) = name.strip_prefix("uni") {
        if hex.len() >= 4 && hex.len() % 4 == 0 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            let units: Vec<u16> = (0..hex.len()).step_by(4).filter_map(|i| u16::from_str_radix(&hex[i..i + 4], 16).ok()).collect();
            return Uni::from_utf16(&units);
        }
    }
    if let Some(hex) = name.strip_prefix('u') {
        if (4..=6).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32).map(Uni::Char);
        }
    }
    // TeX-style "a65"/"g65" names carrying a decimal code, and "cid123"/"gid" names: no info.
    None
}

fn std14_metrics(name: &str) -> Option<&'static [(&'static str, u16)]> {
    tables::STANDARD_METRICS.iter().find(|(n, _)| *n == name).map(|(_, m)| *m)
}

/// Map a /BaseFont name to one of the standard 14 fonts.
fn standard_font_name(base: &str) -> Option<&'static str> {
    let base = match base.find('+') {
        Some(i) if i == 6 => &base[7..],
        _ => base,
    };
    let lower: String = base.chars().filter(|c| *c != ' ' && *c != '-' && *c != ',' && *c != '_').collect::<String>().to_ascii_lowercase();
    let bold = lower.contains("bold") || lower.contains("black") || lower.contains("heavy");
    let italic = lower.contains("italic") || lower.contains("oblique");
    if lower.starts_with("courier") || lower.contains("mono") {
        return Some(match (bold, italic) {
            (true, true) => "Courier-BoldOblique",
            (true, false) => "Courier-Bold",
            (false, true) => "Courier-Oblique",
            _ => "Courier",
        });
    }
    if lower.starts_with("helvetica") || lower.starts_with("arial") || lower.contains("sans") {
        return Some(match (bold, italic) {
            (true, true) => "Helvetica-BoldOblique",
            (true, false) => "Helvetica-Bold",
            (false, true) => "Helvetica-Oblique",
            _ => "Helvetica",
        });
    }
    if lower.starts_with("times") || lower.contains("serif") || lower.contains("roman") || lower.contains("georgia") {
        return Some(match (bold, italic) {
            (true, true) => "Times-BoldItalic",
            (true, false) => "Times-Bold",
            (false, true) => "Times-Italic",
            _ => "Times-Roman",
        });
    }
    if lower.starts_with("symbol") {
        return Some("Symbol");
    }
    if lower.starts_with("zapfdingbats") || lower.starts_with("dingbats") {
        return Some("ZapfDingbats");
    }
    None
}

#[derive(Debug)]
pub struct CidWidths {
    default: f32,
    singles: FxMap<u32, f32>,
    ranges: Vec<(u32, u32, f32)>,
}

impl CidWidths {
    fn get(&self, cid: u32) -> f32 {
        if let Some(w) = self.singles.get(&cid) {
            return *w;
        }
        for (lo, hi, w) in &self.ranges {
            if cid >= *lo && cid <= *hi {
                return *w;
            }
        }
        self.default
    }
}

#[derive(Debug)]
enum Kind {
    Simple {
        uni: Box<[Option<Uni>]>,
        widths: Box<[f32; 256]>,
    },
    Composite {
        encoding: CMap,
        identity_cid: bool,
        /// The encoding is a Unicode CMap: codes are UTF-16 code units.
        unicode_codes: bool,
        widths: CidWidths,
        to_unicode: Option<CMap>,
        uni_cache: FxMap<u32, Option<Uni>>,
    },
}

/// A loaded font. Widths are in text space units for a font size of 1.
#[derive(Debug)]
pub struct Font {
    kind: Kind,
    pub vertical: bool,
    pub space_width: f32,
    pub ascent: f32,
    pub descent: f32,
    /// `/BaseFont` without a subset prefix (`ABCDEF+`); empty when missing.
    pub name: String,
    /// `/Flags` of the font descriptor; 0 when there is none.
    pub flags: u32,
    pub style: FontStyle,
}

/// How a font looks, from its descriptor and its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FontStyle {
    pub bold: bool,
    pub italic: bool,
    /// Has serifs.
    pub serif: bool,
    /// Fixed pitch.
    pub mono: bool,
}

/// Descriptor flags (PDF 32000-1, table 123).
const FLAG_FIXED_PITCH: u32 = 1;
const FLAG_SERIF: u32 = 1 << 1;
const FLAG_ITALIC: u32 = 1 << 6;
const FLAG_FORCE_BOLD: u32 = 1 << 18;

/// `name` without a subset prefix: six capital letters and a plus.
pub(crate) fn strip_subset(name: &str) -> &str {
    let b = name.as_bytes();
    if b.len() > 7 && b[6] == b'+' && b[..6].iter().all(u8::is_ascii_uppercase) { &name[7..] } else { name }
}

impl FontStyle {
    /// From the descriptor's `/Flags`, `/FontWeight` and `/ItalicAngle`, and
    /// the font name (a standard 14 font has no descriptor; many others leave
    /// the flags at 0 or 32).
    pub fn of(name: &str, flags: u32, weight: Option<f64>, italic_angle: Option<f64>) -> FontStyle {
        let lower: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        let has = |w: &[&str]| w.iter().any(|k| lower.contains(k));
        let bold = flags & FLAG_FORCE_BOLD != 0
            || weight.is_some_and(|w| w >= 600.0)
            || has(&["bold", "black", "heavy", "semibold", "demi", "extrab", "ultrab"]);
        let italic = flags & FLAG_ITALIC != 0 || italic_angle.is_some_and(|a| a.abs() >= 1.0) || has(&["italic", "oblique", "slanted"]);
        let mono = flags & FLAG_FIXED_PITCH != 0 || has(&["courier", "mono", "consola", "menlo", "typewriter", "fixed"]);
        let sans = has(&["sans", "helvetica", "arial", "gothic", "grotesk", "verdana", "calibri", "segoe", "roboto"]);
        let serif = !mono
            && (flags & FLAG_SERIF != 0
                || (!sans && has(&["times", "serif", "roman", "georgia", "garamond", "cambria", "minion", "palatino", "baskerville", "caslon", "cmr", "lmroman", "nimbusrom"])));
        FontStyle { bold, italic, serif, mono }
    }
}

impl Font {
    /// A fallback for text shown without a usable font.
    pub fn fallback() -> Font {
        let mut uni: Vec<Option<Uni>> = Vec::with_capacity(256);
        for c in 0..256u32 {
            uni.push(if (32..127).contains(&c) || c >= 160 { char::from_u32(c).map(Uni::Char) } else { None });
        }
        Font {
            kind: Kind::Simple { uni: uni.into_boxed_slice(), widths: Box::new([0.5; 256]) },
            vertical: false,
            space_width: 0.25,
            ascent: 0.8,
            descent: -0.2,
            name: String::new(),
            flags: 0,
            style: FontStyle::default(),
        }
    }

    #[inline]
    pub fn is_multibyte(&self) -> bool {
        matches!(self.kind, Kind::Composite { .. })
    }

    /// Decode a string into (code, byte length) pairs and call `f` with the
    /// code, its Unicode text and width.
    #[inline]
    pub fn for_each_char(&self, bytes: &[u8], mut f: impl FnMut(u32, usize, Option<&Uni>, f32)) {
        match &self.kind {
            Kind::Simple { uni, widths } => {
                for &b in bytes {
                    f(b as u32, 1, uni[b as usize].as_ref(), widths[b as usize]);
                }
            }
            Kind::Composite { encoding, identity_cid, unicode_codes, widths, to_unicode, uni_cache } => {
                let mut i = 0;
                while i < bytes.len() {
                    let (code, n) = encoding.next_code(&bytes[i..]);
                    i += n;
                    let cid = if *identity_cid { code } else { encoding.cid(code).unwrap_or(code) };
                    let w = widths.get(cid);
                    let u: Option<Uni> = match uni_cache.get(&code) {
                        Some(u) => u.clone(),
                        None => {
                            let from_map = to_unicode.as_ref().and_then(|m| m.lookup(code));
                            from_map.map(normalize_uni).or_else(|| {
                                if *unicode_codes {
                                    char::from_u32(code).map(Uni::Char)
                                } else {
                                    None
                                }
                            })
                        }
                    };
                    f(code, n, u.as_ref(), w);
                }
            }
        }
    }

    pub fn load(doc: &Document, dict: &Dict) -> Font {
        let subtype = dict.get_name(b"Subtype").unwrap_or(b"Type1");
        if subtype == b"Type0" {
            return Self::load_type0(doc, dict);
        }
        Self::load_simple(doc, dict, subtype == b"Type3", subtype == b"TrueType")
    }

    fn descriptor(doc: &Document, dict: &Dict) -> Option<Dict> {
        doc.dict_get(dict, b"FontDescriptor").and_then(|o| o.as_dict().cloned())
    }

    /// Name, flags and style of a font whose descriptor is `fd`.
    fn identity(doc: &Document, base_font: &str, fd: Option<&Dict>) -> (String, u32, FontStyle) {
        let name = strip_subset(base_font).to_string();
        let num = |k: &[u8]| fd.and_then(|d| doc.dict_get(d, k)).and_then(|v| v.as_f64()).filter(|v| v.is_finite());
        let flags = num(b"Flags").map_or(0, |f| f.clamp(0.0, u32::MAX as f64) as u32);
        let style = FontStyle::of(&name, flags, num(b"FontWeight"), num(b"ItalicAngle"));
        (name, flags, style)
    }

    fn metrics_from_descriptor(fd: Option<&Dict>) -> (f32, f32) {
        let a = fd.and_then(|d| d.get_f64(b"Ascent")).unwrap_or(800.0);
        let d = fd.and_then(|d| d.get_f64(b"Descent")).unwrap_or(-200.0);
        let a = if a <= 0.0 || a > 2000.0 { 800.0 } else { a };
        let d = if d >= 0.0 || d < -1500.0 { -200.0 } else { d };
        ((a / 1000.0) as f32, (d / 1000.0) as f32)
    }

    fn to_unicode(doc: &Document, dict: &Dict) -> Option<CMap> {
        let o = doc.dict_get(dict, b"ToUnicode")?;
        let s = o.as_stream()?;
        let data = doc.decode_stream(s);
        let cm = CMap::parse(&data);
        if cm.is_empty_unicode() { None } else { Some(cm) }
    }

    fn load_simple(doc: &Document, dict: &Dict, type3: bool, truetype: bool) -> Font {
        let base_font = dict.get_name(b"BaseFont").map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
        let std_name = standard_font_name(&base_font);
        let fd = Self::descriptor(doc, dict);
        let flags = fd.as_ref().and_then(|d| d.get_i64(b"Flags")).unwrap_or(0);
        let symbolic = flags & 4 != 0 && flags & 32 == 0;
        let embedded =
            fd.as_ref().is_some_and(|d| d.contains(b"FontFile") || d.contains(b"FontFile2") || d.contains(b"FontFile3"));

        // Encoding: base table plus /Differences
        let enc = doc.dict_get(dict, b"Encoding");
        let (enc_name, differences): (Option<Vec<u8>>, Option<Vec<Object>>) = match &enc {
            Some(Object::Name(n)) => (Some(n.clone()), None),
            Some(Object::Dict(d)) => (
                d.get_name(b"BaseEncoding").map(|n| n.to_vec()),
                d.get(b"Differences").map(|o| doc.resolve(o)).and_then(|o| o.as_array().map(|a| a.to_vec())),
            ),
            _ => (None, None),
        };
        let base: Option<&[&str; 256]> = match enc_name.as_deref() {
            Some(b"WinAnsiEncoding") => Some(&tables::WIN_ANSI_ENCODING),
            Some(b"MacRomanEncoding") => Some(&tables::MAC_ROMAN_ENCODING),
            Some(b"StandardEncoding") => Some(&tables::STANDARD_ENCODING),
            Some(b"MacExpertEncoding") => Some(&tables::MAC_EXPERT_ENCODING),
            _ => match std_name {
                Some("Symbol") => Some(&tables::SYMBOL_SET_ENCODING),
                Some("ZapfDingbats") => Some(&tables::ZAPF_DINGBATS_ENCODING),
                _ if symbolic && (truetype || embedded) => None,
                _ if truetype => Some(&tables::WIN_ANSI_ENCODING),
                _ => Some(&tables::STANDARD_ENCODING),
            },
        };
        let mut names: Vec<Option<String>> = (0..256).map(|i| base.map(|b| b[i]).filter(|s| !s.is_empty()).map(String::from)).collect();
        if let Some(diffs) = differences {
            let mut code: usize = 0;
            for o in diffs {
                match o {
                    Object::Int(i) => code = i.clamp(0, 255) as usize,
                    Object::Real(r) => code = (r as i64).clamp(0, 255) as usize,
                    Object::Name(n) => {
                        if code < 256 {
                            names[code] = Some(String::from_utf8_lossy(&n).into_owned());
                        }
                        code += 1;
                    }
                    _ => {}
                }
            }
        }

        let to_unicode = Self::to_unicode(doc, dict);
        let dingbats = std_name == Some("ZapfDingbats");
        let mut uni: Vec<Option<Uni>> = Vec::with_capacity(256);
        for code in 0..256u32 {
            let mut u = to_unicode.as_ref().and_then(|m| m.lookup(code));
            if u.is_none() {
                if let Some(n) = &names[code as usize] {
                    u = if dingbats {
                        lookup_sorted(tables::DINGBATS_GLYPH_LIST, n)
                            .and_then(|s| Uni::from_string(s.to_string()))
                            .or_else(|| glyph_name_to_unicode(n))
                    } else {
                        glyph_name_to_unicode(n)
                    };
                    if u.is_none() {
                        // names like "g65", "a65", "c65", "G41": decimal or hex codes
                        u = code_from_odd_name(n);
                    }
                }
            }
            if u.is_none() && (symbolic || base.is_none()) && (32..127).contains(&code) {
                u = char::from_u32(code).map(Uni::Char);
            }
            if u.is_none() && base.is_none() && code >= 0xA0 {
                u = char::from_u32(code).map(Uni::Char);
            }
            uni.push(u.map(normalize_uni));
        }

        // Widths
        let mut widths = Box::new([0f32; 256]);
        let font_matrix_x = if type3 {
            doc.dict_get(dict, b"FontMatrix")
                .and_then(|o| o.as_array().and_then(|a| a.first().and_then(|v| v.as_f64())))
                .unwrap_or(0.001) as f32
        } else {
            0.001
        };
        let first = doc.dict_get(dict, b"FirstChar").and_then(|o| o.as_i64()).unwrap_or(0).clamp(0, 255) as usize;
        let missing = fd.as_ref().and_then(|d| d.get_f64(b"MissingWidth")).unwrap_or(0.0) as f32 * font_matrix_x;
        let wlist = doc.dict_get(dict, b"Widths").and_then(|o| o.as_array().map(|a| a.to_vec()));
        let metrics = std_name.and_then(std14_metrics);
        let courier = std_name.is_some_and(|n| n.starts_with("Courier"));
        let mut have = [false; 256];
        if let Some(w) = &wlist {
            for (i, o) in w.iter().enumerate() {
                let code = first + i;
                if code > 255 {
                    break;
                }
                if let Some(v) = doc.resolve(o).as_f64() {
                    widths[code] = v as f32 * font_matrix_x;
                    have[code] = true;
                }
            }
        }
        for code in 0..256 {
            if have[code] {
                continue;
            }
            let from_std = if courier {
                Some(0.6)
            } else {
                metrics.and_then(|m| {
                    let n = names[code].as_deref()?;
                    m.binary_search_by(|(k, _)| k.as_bytes().cmp(n.as_bytes())).ok().map(|i| m[i].1 as f32 / 1000.0)
                })
            };
            widths[code] = match from_std {
                Some(w) => w,
                None if wlist.is_some() => missing,
                None => {
                    if missing > 0.0 {
                        missing
                    } else {
                        0.5
                    }
                }
            };
        }
        let mut space_width = widths[32];
        if space_width <= 0.0 {
            let nz: Vec<f32> = widths.iter().copied().filter(|w| *w > 0.0).collect();
            space_width = if nz.is_empty() { 0.25 } else { nz.iter().sum::<f32>() / nz.len() as f32 * 0.45 };
        }
        let (mut ascent, mut descent) = Self::metrics_from_descriptor(fd.as_ref());
        if type3 {
            // glyph space is the font's own: its /FontBBox through /FontMatrix
            if let Some((a, d)) = type3_extent(doc, dict) {
                (ascent, descent) = (a, d);
            }
        }
        let (name, flags, style) = Self::identity(doc, &base_font, fd.as_ref());
        Font { kind: Kind::Simple { uni: uni.into_boxed_slice(), widths }, vertical: false, space_width, ascent, descent, name, flags, style }
    }

    fn load_type0(doc: &Document, dict: &Dict) -> Font {
        let enc = doc.dict_get(dict, b"Encoding");
        let mut identity_cid = true;
        let mut unicode_codes = false;
        let mut vertical = false;
        let encoding = match &enc {
            Some(Object::Name(n)) => {
                let n = n.as_slice();
                vertical = n.ends_with(b"-V");
                if n.starts_with(b"Identity") {
                    CMap::identity_2byte()
                } else if n.starts_with(b"Uni") && (n.windows(4).any(|w| w == b"UCS2") || n.windows(5).any(|w| w == b"UTF16")) {
                    unicode_codes = true;
                    let mut cm = CMap::identity_2byte();
                    if n.windows(5).any(|w| w == b"UTF16") {
                        cm.codespace.push(CodeRange { len: 4, lo: 0xD800DC00, hi: 0xDBFFDFFF });
                    }
                    cm
                } else {
                    // Other predefined CMaps: assume two-byte codes.
                    CMap::identity_2byte()
                }
            }
            Some(Object::Stream(s)) => {
                let data = doc.decode_stream(s);
                let mut cm = CMap::parse(&data);
                if cm.codespace.is_empty() {
                    cm.codespace.push(CodeRange { len: 2, lo: 0, hi: 0xFFFF });
                }
                identity_cid = !cm.has_cid_map();
                vertical = s.dict.get_i64(b"WMode") == Some(1);
                cm
            }
            _ => CMap::identity_2byte(),
        };
        let desc = doc
            .dict_get(dict, b"DescendantFonts")
            .and_then(|o| o.as_array().and_then(|a| a.first().cloned()))
            .map(|o| doc.resolve(&o))
            .and_then(|o| o.as_dict().cloned())
            .unwrap_or_default();
        let dw = desc.get(b"DW").map(|o| doc.resolve(o)).and_then(|o| o.as_f64()).unwrap_or(1000.0) as f32 / 1000.0;
        let mut widths = CidWidths { default: dw, singles: FxMap::default(), ranges: Vec::new() };
        if let Some(Object::Array(w)) = desc.get(b"W").map(|o| doc.resolve(o)) {
            let mut i = 0;
            while i < w.len() {
                let Some(c1) = doc.resolve(&w[i]).as_i64() else {
                    i += 1;
                    continue;
                };
                match w.get(i + 1).map(|o| doc.resolve(o)) {
                    Some(Object::Array(list)) => {
                        for (k, v) in list.iter().enumerate() {
                            if let Some(v) = doc.resolve(v).as_f64() {
                                widths.singles.insert(c1 as u32 + k as u32, v as f32 / 1000.0);
                            }
                        }
                        i += 2;
                    }
                    Some(o) => {
                        let c2 = o.as_i64().unwrap_or(c1);
                        let v = w.get(i + 2).map(|o| doc.resolve(o)).and_then(|o| o.as_f64()).unwrap_or(dw as f64 * 1000.0);
                        if c2 >= c1 && c2 - c1 < 1 << 20 {
                            widths.ranges.push((c1 as u32, c2 as u32, v as f32 / 1000.0));
                        }
                        i += 3;
                    }
                    None => break,
                }
            }
        }
        let to_unicode = Self::to_unicode(doc, dict);
        let fd = Self::descriptor(doc, &desc);
        let (ascent, descent) = Self::metrics_from_descriptor(fd.as_ref());
        let base_font = dict
            .get_name(b"BaseFont")
            .or_else(|| desc.get_name(b"BaseFont"))
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .unwrap_or_default();
        // a Type0 name is often "Base-Identity-H": drop the CMap
        let base_font = match base_font.rsplit_once('-') {
            Some((b, cmap)) if cmap.starts_with("Identity") || cmap.starts_with("Uni") => b.to_string(),
            _ => base_font,
        };
        let (name, flags, style) = Self::identity(doc, &base_font, fd.as_ref());
        let mut space_width = 0.0;
        // Find the code for U+0020 to learn the space width.
        if let Some(tu) = &to_unicode {
            for code in 0..=0xFFu32 {
                if tu.lookup(code) == Some(Uni::Char(' ')) {
                    let cid = if identity_cid { code } else { encoding.cid(code).unwrap_or(code) };
                    space_width = widths.get(cid);
                    break;
                }
            }
        }
        if space_width <= 0.0 {
            space_width = (dw * 0.3).max(0.2);
        }
        Font {
            kind: Kind::Composite { encoding, identity_cid, unicode_codes, widths, to_unicode, uni_cache: FxMap::default() },
            vertical,
            space_width,
            ascent,
            descent,
            name,
            flags,
            style,
        }
    }
}

/// Ascent and descent of a Type3 font per unit of font size: the top and
/// bottom of its `/FontBBox` through its `/FontMatrix`. `None` when the box is
/// missing or empty.
fn type3_extent(doc: &Document, dict: &Dict) -> Option<(f32, f32)> {
    let nums = |k: &[u8], n: usize| -> Option<Vec<f64>> {
        let a = doc.dict_get(dict, k)?;
        let v: Vec<f64> = a.as_array()?.iter().filter_map(|o| doc.resolve(o).as_f64()).collect();
        (v.len() == n && v.iter().all(|x| x.is_finite())).then_some(v)
    };
    let bbox = nums(b"FontBBox", 4)?;
    let m = nums(b"FontMatrix", 6).unwrap_or_else(|| vec![0.001, 0.0, 0.0, 0.001, 0.0, 0.0]);
    let (lo, hi) = (bbox[1].min(bbox[3]), bbox[1].max(bbox[3]));
    let (a, d) = ((hi * m[3] + m[5]) as f32, (lo * m[3] + m[5]) as f32);
    let (a, d) = if m[3] < 0.0 { (-d, -a) } else { (a, d) };
    (a > d && a.is_finite() && d.is_finite()).then_some((a, d))
}

fn code_from_odd_name(n: &str) -> Option<Uni> {
    let b = n.as_bytes();
    if b.len() < 2 {
        return None;
    }
    let (prefix_len, radix) = if n.starts_with("cid") || n.starts_with("gid") || n.starts_with("glyph") {
        return None;
    } else if b[0].is_ascii_alphabetic() && b[1..].iter().all(|c| c.is_ascii_digit()) {
        (1, 10)
    } else if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1].is_ascii_alphabetic() && b[2..].iter().all(|c| c.is_ascii_digit()) {
        (2, 10)
    } else {
        return None;
    };
    let v = u32::from_str_radix(&n[prefix_len..], radix).ok()?;
    if (32..0x10000).contains(&v) { char::from_u32(v).map(Uni::Char) } else { None }
}

/// Load a font through the document-wide cache.
pub fn load_font(doc: &Document, obj: &Object) -> Arc<Font> {
    if let Object::Ref(r) = obj {
        if let Some(f) = doc.fonts.lock().unwrap().get(r) {
            return f.clone();
        }
        let resolved = doc.get(*r);
        let font = Arc::new(match resolved.as_dict() {
            Some(d) => Font::load(doc, d),
            None => Font::fallback(),
        });
        doc.fonts.lock().unwrap().insert(*r, font.clone());
        return font;
    }
    match obj.as_dict() {
        Some(d) => Arc::new(Font::load(doc, d)),
        None => Arc::new(Font::fallback()),
    }
}

#[allow(dead_code)]
pub(crate) fn font_cache_key(r: ObjRef) -> u64 {
    ((r.num as u64) << 16) | r.gen as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_names() {
        assert_eq!(glyph_name_to_unicode("A"), Some(Uni::Char('A')));
        assert_eq!(glyph_name_to_unicode("space"), Some(Uni::Char(' ')));
        assert_eq!(glyph_name_to_unicode("eacute"), Some(Uni::Char('é')));
        assert_eq!(glyph_name_to_unicode("uni0041"), Some(Uni::Char('A')));
        assert_eq!(glyph_name_to_unicode("u1F600"), Some(Uni::Char('\u{1F600}')));
        assert_eq!(glyph_name_to_unicode("f_i").map(normalize_uni), Some(Uni::Str("fi".into())));
        assert_eq!(glyph_name_to_unicode("a.sc"), Some(Uni::Char('a')));
    }

    #[test]
    fn standard_names() {
        assert_eq!(standard_font_name("Helvetica"), Some("Helvetica"));
        assert_eq!(standard_font_name("ABCDEF+Arial-BoldMT"), Some("Helvetica-Bold"));
        assert_eq!(standard_font_name("TimesNewRomanPS-ItalicMT"), Some("Times-Italic"));
        assert_eq!(standard_font_name("Times-Roman"), Some("Times-Roman"));
    }

    #[test]
    fn styles_from_flags_and_names() {
        let s = FontStyle::of("Times-BoldItalic", 0, None, None);
        assert_eq!(s, FontStyle { bold: true, italic: true, serif: true, mono: false });
        assert_eq!(FontStyle::of("Helvetica", 0, None, None), FontStyle::default());
        let s = FontStyle::of("Courier-Oblique", 0, None, None);
        assert!(s.mono && s.italic && !s.serif && !s.bold);
        // flags win over a name that says nothing
        let s = FontStyle::of("F12", FLAG_SERIF | FLAG_ITALIC | FLAG_FORCE_BOLD, None, None);
        assert_eq!(s, FontStyle { bold: true, italic: true, serif: true, mono: false });
        assert!(FontStyle::of("Foo", 0, Some(700.0), Some(-12.0)).bold);
        assert!(FontStyle::of("Foo", 0, Some(700.0), Some(-12.0)).italic);
        assert!(FontStyle::of("Foo", FLAG_FIXED_PITCH, None, None).mono);
        assert!(!FontStyle::of("NotoSans-Regular", 0, None, None).serif);
        assert_eq!(strip_subset("ABCDEF+Arial-BoldMT"), "Arial-BoldMT");
        assert_eq!(strip_subset("Arial"), "Arial");
        assert_eq!(strip_subset("abcdef+X"), "abcdef+X");
    }

    #[test]
    fn metrics_present() {
        let m = std14_metrics("Helvetica").unwrap();
        let i = m.binary_search_by(|(k, _)| k.as_bytes().cmp(b"space".as_slice())).unwrap();
        assert_eq!(m[i].1, 278);
    }
}
