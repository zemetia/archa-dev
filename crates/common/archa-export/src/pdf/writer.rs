//! Minimal, spec-compliant PDF 1.4 writer with FlateDecode compression and exact xref offsets.

use std::io::Write as _;

use flate2::{Compression, write::ZlibEncoder};

/// Encoded image payload ready to embed as a PDF Image XObject.
pub struct PdfImage {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub color_space: &'static str,
    pub filter: &'static str,
    pub data: Vec<u8>,
    /// Optional 8-bit grayscale SMask (FlateDecode) for images with transparency.
    pub smask: Option<Vec<u8>>,
}

/// One rendered PDF page in PDF points (72 pt/in).
pub struct PdfPage {
    pub width_pt: f64,
    pub height_pt: f64,
    /// Uncompressed PDF content stream operators.
    pub content: Vec<u8>,
    /// Names of Image XObjects referenced by this page (`Im0`, `Im1`, ...).
    pub images: Vec<String>,
    /// Opacity values (`ExtGState` `/GS...`) referenced by this page (quantized to integer %).
    pub opacities: Vec<u8>,
}

/// Serializes pages and deduplicated images into a compact PDF byte vector.
#[allow(clippy::too_many_lines)]
pub fn write_pdf(
    pages: &[PdfPage],
    images: &[PdfImage],
    title: Option<&str>,
    strip_metadata: bool,
) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    let reserve = |objs: &mut Vec<Vec<u8>>| -> usize {
        objs.push(Vec::new());
        objs.len() // 1-based PDF object number
    };

    // 1: Catalog, 2: Pages, 3: Helvetica, 4: Helvetica-Bold
    let catalog_id = reserve(&mut objects);
    let pages_id = reserve(&mut objects);
    let font_reg_id = reserve(&mut objects);
    let font_bold_id = reserve(&mut objects);

    objects[font_reg_id - 1] =
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec();
    objects[font_bold_id - 1] =
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .to_vec();

    // Embed each unique image ONCE across the entire document.
    let mut img_obj_ids = std::collections::BTreeMap::<String, usize>::new();
    for img in images {
        let smask_id = img.smask.as_ref().map(|smask| {
            let id = reserve(&mut objects);
            let mut body = format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                img.width,
                img.height,
                smask.len()
            )
            .into_bytes();
            body.extend_from_slice(smask);
            body.extend_from_slice(b"\nendstream");
            objects[id - 1] = body;
            id
        });
        let id = reserve(&mut objects);
        let smask_entry = smask_id
            .map(|sid| format!(" /SMask {sid} 0 R"))
            .unwrap_or_default();
        let mut body = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {} /BitsPerComponent 8 /Filter {} /Length {}{} >>\nstream\n",
            img.width,
            img.height,
            img.color_space,
            img.filter,
            img.data.len(),
            smask_entry
        )
        .into_bytes();
        body.extend_from_slice(&img.data);
        body.extend_from_slice(b"\nendstream");
        objects[id - 1] = body;
        img_obj_ids.insert(img.name.clone(), id);
    }

    // Shared ExtGState opacity objects (deduplicated across pages).
    let mut gs_obj_ids = std::collections::BTreeMap::<u8, usize>::new();
    for page in pages {
        for &alpha_pct in &page.opacities {
            if let std::collections::btree_map::Entry::Vacant(e) = gs_obj_ids.entry(alpha_pct) {
                let id = reserve(&mut objects);
                let a = f64::from(alpha_pct) / 100.0;
                objects[id - 1] =
                    format!("<< /Type /ExtGState /ca {a:.3} /CA {a:.3} >>").into_bytes();
                e.insert(id);
            }
        }
    }

    let mut page_ids = Vec::with_capacity(pages.len());
    for page in pages {
        let compressed = deflate_level9(&page.content);
        let (stream_data, filter_entry) = if compressed.len() < page.content.len() {
            (compressed, " /Filter /FlateDecode")
        } else {
            (page.content.clone(), "")
        };
        let content_id = reserve(&mut objects);
        let mut cbody = format!(
            "<< /Length {}{} >>\nstream\n",
            stream_data.len(),
            filter_entry
        )
        .into_bytes();
        cbody.extend_from_slice(&stream_data);
        cbody.extend_from_slice(b"\nendstream");
        objects[content_id - 1] = cbody;

        let xobj_dict = if page.images.is_empty() {
            String::new()
        } else {
            let entries: Vec<String> = page
                .images
                .iter()
                .filter_map(|name| img_obj_ids.get(name).map(|id| format!("/{name} {id} 0 R")))
                .collect();
            format!(" /XObject << {} >>", entries.join(" "))
        };
        let gs_dict = if page.opacities.is_empty() {
            String::new()
        } else {
            let entries: Vec<String> = page
                .opacities
                .iter()
                .filter_map(|pct| gs_obj_ids.get(pct).map(|id| format!("/GS{pct} {id} 0 R")))
                .collect();
            format!(" /ExtGState << {} >>", entries.join(" "))
        };

        let page_obj_id = reserve(&mut objects);
        objects[page_obj_id - 1] = format!(
            "<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {:.2} {:.2}] /Contents {content_id} 0 R /Resources << /Font << /F1 {font_reg_id} 0 R /F2 {font_bold_id} 0 R >>{xobj_dict}{gs_dict} >> >>",
            page.width_pt, page.height_pt
        )
        .into_bytes();
        page_ids.push(page_obj_id);
    }

    let kids: Vec<String> = page_ids.iter().map(|id| format!("{id} 0 R")).collect();
    objects[pages_id - 1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        page_ids.len()
    )
    .into_bytes();
    objects[catalog_id - 1] = format!("<< /Type /Catalog /Pages {pages_id} 0 R >>").into_bytes();

    let info_id = if strip_metadata {
        None
    } else {
        let id = reserve(&mut objects);
        let title_str = title.map(pdf_escape).unwrap_or_default();
        objects[id - 1] =
            format!("<< /Title ({title_str}) /Creator (ArchaDev) /Producer (ArchaDev) >>")
                .into_bytes();
        Some(id)
    };

    // Binary header comment recommends 4 high-bit bytes so tools treat the PDF as binary.
    let mut out = Vec::with_capacity(64 * 1024);
    out.extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        let _ = writeln!(out, "{} 0 obj", i + 1);
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }

    let xref_offset = out.len();
    let _ = writeln!(out, "xref");
    let _ = writeln!(out, "0 {}", objects.len() + 1);
    let _ = writeln!(out, "0000000000 65535 f ");
    for off in offsets {
        let _ = writeln!(out, "{off:010} 00000 n ");
    }

    let info_entry = info_id
        .map(|id| format!(" /Info {id} 0 R"))
        .unwrap_or_default();
    let _ = writeln!(out, "trailer");
    let _ = writeln!(
        out,
        "<< /Size {} /Root {catalog_id} 0 R{info_entry} >>",
        objects.len() + 1
    );
    let _ = writeln!(out, "startxref");
    let _ = writeln!(out, "{xref_offset}");
    out.extend_from_slice(b"%%EOF\n");
    out
}

pub fn deflate_level9(bytes: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    let _ = enc.write_all(bytes);
    enc.finish().unwrap_or_else(|_| bytes.to_vec())
}

/// Escapes a string for PDF literal string syntax `(...)` (WinAnsi/ASCII subset).
pub fn pdf_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\r' | '\n' => out.push(' '),
            c if c.is_ascii() => out.push(c),
            // Map common typographic characters to WinAnsi octal escapes (ASCII-safe in PDF strings).
            '\u{2013}' => out.push_str("\\226"),
            '\u{2014}' => out.push_str("\\227"),
            '\u{2018}' => out.push_str("\\221"),
            '\u{2019}' => out.push_str("\\222"),
            '\u{201C}' => out.push_str("\\223"),
            '\u{201D}' => out.push_str("\\224"),
            '\u{2022}' => out.push_str("\\225"),
            '\u{2026}' => out.push_str("\\205"),
            '\u{00D7}' => out.push_str("\\327"),
            _ => out.push('?'),
        }
    }
    out
}
