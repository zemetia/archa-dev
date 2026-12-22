//! Spec-compliant PDF 1.5 writer with FlateDecode compression, Base-14 & subsetted Type0 fonts,
//! vector shadings (linear/radial gradients), transparency groups, content-stream compaction,
//! Object Streams (`/ObjStm`), and compressed Cross-Reference Streams (`/XRef`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;

use flate2::{Compression, write::ZlibEncoder};

use crate::pdf::fonts::{EmbeddedPdfFont, build_tounicode_cmap};
use crate::pdf::text::PdfFont;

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
    /// Optional explicit `(width, height)` for the SMask when it differs from the base image (e.g. 1x1 soft shadows).
    pub smask_dims: Option<(u32, u32)>,
}

/// One gradient color stop in PDF device color space (RGB or Gray).
#[derive(Clone, Debug)]
pub struct PdfShadeStop {
    pub position: f64,
    pub color: Vec<f64>,
}

/// Vector PDF shading (`/ShadingType 2` axial or `/ShadingType 3` radial).
#[derive(Clone, Debug)]
pub enum PdfShading {
    Axial {
        name: String,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        grayscale: bool,
        stops: Vec<PdfShadeStop>,
    },
    Radial {
        name: String,
        x0: f64,
        y0: f64,
        r0: f64,
        x1: f64,
        y1: f64,
        r1: f64,
        grayscale: bool,
        stops: Vec<PdfShadeStop>,
    },
}

impl PdfShading {
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Axial { name, .. } | Self::Radial { name, .. } => name,
        }
    }
}

/// Transparency Form XObject (`/Subtype /Form /Group << /S /Transparency /I true /K false >>`).
pub struct PdfFormGroup {
    pub name: String,
    pub bbox: [f64; 4],
    pub content: Vec<u8>,
    pub images: Vec<String>,
    pub opacities: Vec<u8>,
    pub shadings: Vec<String>,
    pub forms: Vec<String>,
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
    /// Names of vector Shading resources referenced by this page (`Sh0`, `Sh1`, ...).
    pub shadings: Vec<String>,
    /// Names of Form XObjects (transparency groups) referenced by this page (`Fm0`, ...).
    pub forms: Vec<String>,
}

/// Serializes pages, fonts (Base-14 + subsetted embedded Type0), deduplicated images, shadings,
/// and transparency groups into a PDF byte vector.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn write_pdf(
    pages: &[PdfPage],
    embedded_fonts: &[EmbeddedPdfFont],
    used_base14: &BTreeSet<String>,
    images: &[PdfImage],
    shadings: &[PdfShading],
    forms: &[PdfFormGroup],
    title: Option<&str>,
    strip_metadata: bool,
) -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    let reserve = |objs: &mut Vec<Vec<u8>>| -> usize {
        objs.push(Vec::new());
        objs.len() // 1-based PDF object number
    };

    // 1: Catalog, 2: Pages
    let catalog_id = reserve(&mut objects);
    let pages_id = reserve(&mut objects);

    // Emit only referenced Base-14 fonts plus every subsetted embedded Type0 font.
    let mut font_entries = Vec::new();
    for font in PdfFont::ALL {
        let res_name = font.resource_name();
        if !used_base14.contains(res_name) {
            continue;
        }
        let id = reserve(&mut objects);
        objects[id - 1] = format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /{} /Encoding /WinAnsiEncoding >>",
            font.base_font_name()
        )
        .into_bytes();
        font_entries.push(format!("/{res_name} {id} 0 R"));
    }

    for ef in embedded_fonts {
        let type0_id = emit_embedded_font(&mut objects, ef);
        font_entries.push(format!("/{} {type0_id} 0 R", ef.resource_name));
    }

    let font_dict = format!("/Font << {} >>", font_entries.join(" "));

    // Embed each unique image ONCE across the entire document.
    let mut img_obj_ids = BTreeMap::<String, usize>::new();
    for img in images {
        let smask_id = img.smask.as_ref().map(|smask| {
            let (sw, sh) = img.smask_dims.unwrap_or((img.width, img.height));
            let id = reserve(&mut objects);
            let mut body = format!(
                "<< /Type /XObject /Subtype /Image /Width {sw} /Height {sh} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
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

    // Shared ExtGState opacity objects (deduplicated across pages and forms).
    let mut gs_obj_ids = BTreeMap::<u8, usize>::new();
    for page in pages {
        for &alpha_pct in &page.opacities {
            ensure_gs(&mut objects, &mut gs_obj_ids, alpha_pct);
        }
    }
    for form in forms {
        for &alpha_pct in &form.opacities {
            ensure_gs(&mut objects, &mut gs_obj_ids, alpha_pct);
        }
    }

    // Vector Shading objects.
    let mut shade_obj_ids = BTreeMap::<String, usize>::new();
    for sh in shadings {
        let id = emit_shading(&mut objects, sh);
        shade_obj_ids.insert(sh.name().to_owned(), id);
    }

    // Reserve Form XObject IDs first so nested forms can reference each other.
    let mut form_obj_ids = BTreeMap::<String, usize>::new();
    for form in forms {
        let id = reserve(&mut objects);
        form_obj_ids.insert(form.name.clone(), id);
    }
    for form in forms {
        let id = form_obj_ids[&form.name];
        let compacted = compact_content_stream(&form.content);
        let compressed = deflate_level9(&compacted);
        let (stream_data, filter_entry) = if compressed.len() < compacted.len() {
            (compressed, " /Filter /FlateDecode")
        } else {
            (compacted, "")
        };
        let resources = build_resources_dict(
            &font_dict,
            &form.images,
            &form.forms,
            &form.opacities,
            &form.shadings,
            &img_obj_ids,
            &form_obj_ids,
            &gs_obj_ids,
            &shade_obj_ids,
        );
        let mut body = format!(
            "<< /Type /XObject /Subtype /Form /BBox [{:.2} {:.2} {:.2} {:.2}] /Group << /S /Transparency /I true /K false >> /Resources << {resources} >> /Length {}{} >>\nstream\n",
            form.bbox[0],
            form.bbox[1],
            form.bbox[2],
            form.bbox[3],
            stream_data.len(),
            filter_entry
        )
        .into_bytes();
        body.extend_from_slice(&stream_data);
        body.extend_from_slice(b"\nendstream");
        objects[id - 1] = body;
    }

    let mut page_ids = Vec::with_capacity(pages.len());
    for page in pages {
        let compacted = compact_content_stream(&page.content);
        let compressed = deflate_level9(&compacted);
        let (stream_data, filter_entry) = if compressed.len() < compacted.len() {
            (compressed, " /Filter /FlateDecode")
        } else {
            (compacted, "")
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

        let resources = build_resources_dict(
            &font_dict,
            &page.images,
            &page.forms,
            &page.opacities,
            &page.shadings,
            &img_obj_ids,
            &form_obj_ids,
            &gs_obj_ids,
            &shade_obj_ids,
        );

        let page_obj_id = reserve(&mut objects);
        objects[page_obj_id - 1] = format!(
            "<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {:.2} {:.2}] /Contents {content_id} 0 R /Group << /S /Transparency /CS /DeviceRGB >> /Resources << {resources} >> >>",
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

    // Pack all non-stream dictionaries into one PDF 1.5 compressed Object Stream (/ObjStm).
    let mut objstm_entries: Vec<(usize, &[u8])> = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        if !contains_stream(body) {
            objstm_entries.push((i + 1, body));
        }
    }

    let objstm_id = if objstm_entries.is_empty() {
        None
    } else {
        Some(objects.len() + 1)
    };
    let xref_id = objects.len() + 1 + usize::from(objstm_id.is_some());
    let total_size = xref_id + 1;

    let mut out = Vec::with_capacity(32 * 1024);
    out.extend_from_slice(b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n");

    // Track xref entries: (type, field1, field2) for objects 0..total_size.
    // Type 0: free, Type 1: uncompressed offset, Type 2: compressed in ObjStm.
    let mut xref_entries: Vec<(u8, u32, u16)> = vec![(0, 0, 0); total_size];
    xref_entries[0] = (0, 0, u16::MAX);

    // Emit top-level stream objects directly.
    for (i, body) in objects.iter().enumerate() {
        if contains_stream(body) {
            let off = u32::try_from(out.len()).unwrap_or(u32::MAX);
            xref_entries[i + 1] = (1, off, 0);
            let _ = writeln!(out, "{} 0 obj", i + 1);
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
    }

    // Emit the single compressed /ObjStm containing all non-stream dictionary objects.
    if let Some(os_id) = objstm_id {
        let mut header = String::new();
        let mut payload = Vec::new();
        let os_num = u32::try_from(os_id).unwrap_or(u32::MAX);
        for (idx_in_stm, &(obj_num, body)) in objstm_entries.iter().enumerate() {
            let _ = write!(header, "{obj_num} {} ", payload.len());
            payload.extend_from_slice(body);
            payload.push(b'\n');
            xref_entries[obj_num] = (2, os_num, u16::try_from(idx_in_stm).unwrap_or(u16::MAX));
        }
        let first_offset = header.len();
        let mut raw_stm = header.into_bytes();
        raw_stm.extend_from_slice(&payload);
        let compressed = deflate_level9(&raw_stm);
        let (stm_data, filter_entry) = if compressed.len() < raw_stm.len() {
            (compressed, " /Filter /FlateDecode")
        } else {
            (raw_stm, "")
        };
        let off = u32::try_from(out.len()).unwrap_or(u32::MAX);
        xref_entries[os_id] = (1, off, 0);
        let _ = writeln!(out, "{os_id} 0 obj");
        let _ = writeln!(
            out,
            "<< /Type /ObjStm /N {} /First {first_offset}{filter_entry} /Length {} >>\nstream",
            objstm_entries.len(),
            stm_data.len()
        );
        out.extend_from_slice(&stm_data);
        out.extend_from_slice(b"\nendstream\nendobj\n");
    }

    // Emit compressed Cross-Reference Stream (/Type /XRef) with /W [1 4 2].
    let xref_offset = out.len();
    xref_entries[xref_id] = (1, u32::try_from(xref_offset).unwrap_or(u32::MAX), 0);
    let mut xref_raw = Vec::with_capacity(total_size * 7);
    for (kind, f1, f2) in &xref_entries {
        xref_raw.push(*kind);
        xref_raw.extend_from_slice(&f1.to_be_bytes());
        xref_raw.extend_from_slice(&f2.to_be_bytes());
    }
    let xref_comp = deflate_level9(&xref_raw);
    let (xref_data, xref_filter) = if xref_comp.len() < xref_raw.len() {
        (xref_comp, " /Filter /FlateDecode")
    } else {
        (xref_raw, "")
    };
    let info_entry = info_id
        .map(|id| format!(" /Info {id} 0 R"))
        .unwrap_or_default();
    let _ = writeln!(out, "{xref_id} 0 obj");
    let _ = writeln!(
        out,
        "<< /Type /XRef /Size {total_size} /W [1 4 2] /Root {catalog_id} 0 R{info_entry}{xref_filter} /Length {} >>\nstream",
        xref_data.len()
    );
    out.extend_from_slice(&xref_data);
    out.extend_from_slice(b"\nendstream\nendobj\n");
    let _ = writeln!(out, "startxref");
    let _ = writeln!(out, "{xref_offset}");
    out.extend_from_slice(b"%%EOF\n");
    out
}

fn contains_stream(body: &[u8]) -> bool {
    body.windows(8).any(|w| w == b"\nstream\n")
}

/// Compacts PDF content stream operators:
///  - rounds coordinates/dimensions to 2 decimals (0.01 pt) and strips trailing zeros
///  - rounds color values (`rg`/`RG`/`g`/`G`) to 3 decimals and strips trailing zeros
///  - leaves text operator lines (`BT `, `<`, `(`) untouched
///  - drops empty `q\nQ` pairs.
fn compact_content_stream(raw: &[u8]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(raw) else {
        return raw.to_vec();
    };
    let mut lines: Vec<String> = Vec::with_capacity(text.lines().count());
    for line in text.lines() {
        let st = line.trim();
        if st.is_empty() {
            continue;
        }
        let compact = if st.starts_with("BT ") || st.contains('<') || st.contains('(') {
            st.to_owned()
        } else {
            let is_color = st.ends_with(" rg")
                || st.ends_with(" RG")
                || st.ends_with(" g")
                || st.ends_with(" G");
            let max_dec = if is_color { 3 } else { 2 };
            compact_numbers_in_line(st, max_dec)
        };
        if compact == "Q" && lines.last().is_some_and(|prev| prev == "q") {
            lines.pop();
        } else {
            lines.push(compact);
        }
    }
    let mut out = lines.join("\n").into_bytes();
    out.push(b'\n');
    out
}

fn compact_numbers_in_line(line: &str, max_dec: usize) -> String {
    let mut out = String::with_capacity(line.len());
    let mut first = true;
    for tok in line.split_whitespace() {
        if !first {
            out.push(' ');
        }
        first = false;
        if tok.contains('.')
            && let Ok(val) = tok.parse::<f64>()
            && val.is_finite()
        {
            let formatted = format!("{val:.max_dec$}");
            let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
            if trimmed.is_empty() || trimmed == "-0" {
                out.push('0');
            } else {
                out.push_str(trimmed);
            }
        } else {
            out.push_str(tok);
        }
    }
    out
}

fn ensure_gs(objects: &mut Vec<Vec<u8>>, gs_obj_ids: &mut BTreeMap<u8, usize>, alpha_pct: u8) {
    if let std::collections::btree_map::Entry::Vacant(e) = gs_obj_ids.entry(alpha_pct) {
        objects.push(Vec::new());
        let id = objects.len();
        let a = f64::from(alpha_pct) / 100.0;
        objects[id - 1] = format!("<< /Type /ExtGState /ca {a:.3} /CA {a:.3} >>").into_bytes();
        e.insert(id);
    }
}

fn emit_embedded_font(objects: &mut Vec<Vec<u8>>, ef: &EmbeddedPdfFont) -> usize {
    let push_obj = |objs: &mut Vec<Vec<u8>>, body: Vec<u8>| -> usize {
        objs.push(body);
        objs.len()
    };

    // 1. Subset font stream (/FontFile2 for TrueType, /FontFile3 for OpenType CFF)
    let font_file_entry = if ef.is_cff {
        let mut body = format!(
            "<< /Subtype /CIDFontType0C /Filter /FlateDecode /Length {} >>\nstream\n",
            ef.subset_data.len()
        )
        .into_bytes();
        body.extend_from_slice(&ef.subset_data);
        body.extend_from_slice(b"\nendstream");
        let id = push_obj(objects, body);
        format!("/FontFile3 {id} 0 R")
    } else {
        let mut body = format!(
            "<< /Filter /FlateDecode /Length {} >>\nstream\n",
            ef.subset_data.len()
        )
        .into_bytes();
        body.extend_from_slice(&ef.subset_data);
        body.extend_from_slice(b"\nendstream");
        let id = push_obj(objects, body);
        format!("/FontFile2 {id} 0 R")
    };

    // 2. FontDescriptor
    let desc_id = push_obj(
        objects,
        format!(
            "<< /Type /FontDescriptor /FontName /{} /Flags {} /FontBBox [{} {} {} {}] /ItalicAngle {:.1} /Ascent {} /Descent {} /CapHeight {} /StemV {} {font_file_entry} >>",
            ef.base_font_name,
            ef.flags,
            ef.bbox[0],
            ef.bbox[1],
            ef.bbox[2],
            ef.bbox[3],
            ef.italic_angle,
            ef.ascent,
            ef.descent,
            ef.cap_height,
            ef.stem_v
        )
        .into_bytes(),
    );

    // 3. CIDFont widths array /W [ gid [w] ... ]
    let w_entries: Vec<String> = ef
        .widths
        .iter()
        .map(|(gid, w)| format!("{gid} [{w:.1}]"))
        .collect();
    let cid_subtype = if ef.is_cff {
        "/CIDFontType0"
    } else {
        "/CIDFontType2"
    };
    let cid_to_gid = if ef.is_cff {
        ""
    } else {
        " /CIDToGIDMap /Identity"
    };
    let cid_id = push_obj(
        objects,
        format!(
            "<< /Type /Font /Subtype {cid_subtype} /BaseFont /{} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {desc_id} 0 R /DW 1000 /W [{}]{cid_to_gid} >>",
            ef.base_font_name,
            w_entries.join(" ")
        )
        .into_bytes(),
    );

    // 4. ToUnicode CMap stream
    let cmap_raw = build_tounicode_cmap(&ef.to_unicode);
    let cmap_compressed = deflate_level9(&cmap_raw);
    let mut cmap_body = format!(
        "<< /Filter /FlateDecode /Length {} >>\nstream\n",
        cmap_compressed.len()
    )
    .into_bytes();
    cmap_body.extend_from_slice(&cmap_compressed);
    cmap_body.extend_from_slice(b"\nendstream");
    let tounicode_id = push_obj(objects, cmap_body);

    // 5. Type0 composite font
    push_obj(
        objects,
        format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H /DescendantFonts [{cid_id} 0 R] /ToUnicode {tounicode_id} 0 R >>",
            ef.base_font_name
        )
        .into_bytes(),
    )
}

#[allow(clippy::too_many_arguments)]
fn build_resources_dict(
    font_dict: &str,
    images: &[String],
    forms: &[String],
    opacities: &[u8],
    shadings: &[String],
    img_obj_ids: &BTreeMap<String, usize>,
    form_obj_ids: &BTreeMap<String, usize>,
    gs_obj_ids: &BTreeMap<u8, usize>,
    shade_obj_ids: &BTreeMap<String, usize>,
) -> String {
    let mut parts = vec![font_dict.to_owned()];

    let mut xobj_entries = Vec::new();
    for name in images {
        if let Some(id) = img_obj_ids.get(name) {
            xobj_entries.push(format!("/{name} {id} 0 R"));
        }
    }
    for name in forms {
        if let Some(id) = form_obj_ids.get(name) {
            xobj_entries.push(format!("/{name} {id} 0 R"));
        }
    }
    if !xobj_entries.is_empty() {
        parts.push(format!("/XObject << {} >>", xobj_entries.join(" ")));
    }

    if !opacities.is_empty() {
        let entries: Vec<String> = opacities
            .iter()
            .filter_map(|pct| gs_obj_ids.get(pct).map(|id| format!("/GS{pct} {id} 0 R")))
            .collect();
        if !entries.is_empty() {
            parts.push(format!("/ExtGState << {} >>", entries.join(" ")));
        }
    }

    if !shadings.is_empty() {
        let entries: Vec<String> = shadings
            .iter()
            .filter_map(|name| {
                shade_obj_ids
                    .get(name)
                    .map(|id| format!("/{name} {id} 0 R"))
            })
            .collect();
        if !entries.is_empty() {
            parts.push(format!("/Shading << {} >>", entries.join(" ")));
        }
    }

    parts.join(" ")
}

fn format_color(c: &[f64]) -> String {
    c.iter()
        .map(|v| format!("{:.4}", v.clamp(0.0, 1.0)))
        .collect::<Vec<_>>()
        .join(" ")
}

#[allow(clippy::too_many_lines)]
fn emit_shading(objects: &mut Vec<Vec<u8>>, sh: &PdfShading) -> usize {
    let (stops, grayscale) = match sh {
        PdfShading::Axial {
            stops, grayscale, ..
        }
        | PdfShading::Radial {
            stops, grayscale, ..
        } => (stops, *grayscale),
    };
    let mut sorted = stops.clone();
    sorted.sort_by(|a, b| a.position.total_cmp(&b.position));
    if sorted.is_empty() {
        let fallback = if grayscale {
            vec![0.0]
        } else {
            vec![0.0, 0.0, 0.0]
        };
        sorted.push(PdfShadeStop {
            position: 0.0,
            color: fallback.clone(),
        });
        sorted.push(PdfShadeStop {
            position: 1.0,
            color: fallback,
        });
    } else if sorted.len() == 1 {
        let only = sorted[0].clone();
        sorted[0].position = 0.0;
        sorted.push(PdfShadeStop {
            position: 1.0,
            color: only.color,
        });
    }

    // Clamp first/last to 0.0 / 1.0 for valid PDF Type 3 Stitching Function.
    if sorted[0].position > 0.0 {
        let first = sorted[0].color.clone();
        sorted.insert(
            0,
            PdfShadeStop {
                position: 0.0,
                color: first,
            },
        );
    }
    if sorted[sorted.len() - 1].position < 1.0 {
        let last = sorted[sorted.len() - 1].color.clone();
        sorted.push(PdfShadeStop {
            position: 1.0,
            color: last,
        });
    }

    let fn_id = if sorted.len() == 2 {
        objects.push(Vec::new());
        let id = objects.len();
        let c0 = format_color(&sorted[0].color);
        let c1 = format_color(&sorted[1].color);
        objects[id - 1] =
            format!("<< /FunctionType 2 /Domain [0 1] /C0 [{c0}] /C1 [{c1}] /N 1 >>").into_bytes();
        id
    } else {
        let mut sub_ids = Vec::with_capacity(sorted.len() - 1);
        for pair in sorted.windows(2) {
            objects.push(Vec::new());
            let id = objects.len();
            let c0 = format_color(&pair[0].color);
            let c1 = format_color(&pair[1].color);
            objects[id - 1] =
                format!("<< /FunctionType 2 /Domain [0 1] /C0 [{c0}] /C1 [{c1}] /N 1 >>")
                    .into_bytes();
            sub_ids.push(format!("{id} 0 R"));
        }
        let bounds: Vec<String> = sorted[1..sorted.len() - 1]
            .iter()
            .map(|s| format!("{:.4}", s.position.clamp(0.0, 1.0)))
            .collect();
        let encode: Vec<&str> = (0..sub_ids.len()).map(|_| "0 1").collect();
        objects.push(Vec::new());
        let stitch_id = objects.len();
        objects[stitch_id - 1] = format!(
            "<< /FunctionType 3 /Domain [0 1] /Functions [{}] /Bounds [{}] /Encode [{}] >>",
            sub_ids.join(" "),
            bounds.join(" "),
            encode.join(" ")
        )
        .into_bytes();
        stitch_id
    };

    let cs = if grayscale {
        "/DeviceGray"
    } else {
        "/DeviceRGB"
    };
    objects.push(Vec::new());
    let id = objects.len();
    objects[id - 1] = match sh {
        PdfShading::Axial {
            x0, y0, x1, y1, ..
        } => format!(
            "<< /ShadingType 2 /ColorSpace {cs} /Coords [{x0:.3} {y0:.3} {x1:.3} {y1:.3}] /Function {fn_id} 0 R /Extend [true true] >>"
        )
        .into_bytes(),
        PdfShading::Radial {
            x0,
            y0,
            r0,
            x1,
            y1,
            r1,
            ..
        } => format!(
            "<< /ShadingType 3 /ColorSpace {cs} /Coords [{x0:.3} {y0:.3} {r0:.3} {x1:.3} {y1:.3} {r1:.3}] /Function {fn_id} 0 R /Extend [true true] >>"
        )
        .into_bytes(),
    };
    id
}

pub fn deflate_level9(bytes: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    let _ = enc.write_all(bytes);
    enc.finish().unwrap_or_else(|_| bytes.to_vec())
}

/// Escapes a string for PDF literal string syntax `(...)` (WinAnsi/Latin-1 subset).
pub fn pdf_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\r' | '\n' => out.push(' '),
            c if c.is_ascii() => out.push(c),
            // Common Windows-1252 / WinAnsi punctuation & symbols (octal escapes stay pure ASCII).
            '\u{20AC}' => out.push_str("\\200"), // €
            '\u{2026}' => out.push_str("\\205"), // …
            '\u{2018}' => out.push_str("\\221"), // ‘
            '\u{2019}' => out.push_str("\\222"), // ’
            '\u{201C}' => out.push_str("\\223"), // “
            '\u{201D}' => out.push_str("\\224"), // ”
            '\u{2022}' => out.push_str("\\225"), // •
            '\u{2013}' => out.push_str("\\226"), // –
            '\u{2014}' => out.push_str("\\227"), // —
            '\u{2122}' => out.push_str("\\231"), // ™
            '\u{00A0}'..='\u{00FF}' => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\{:03o}", ch as u32);
            }
            _ => out.push('?'),
        }
    }
    out
}
