//! Imaging API methods and MCP tools hosted in `archa-api` (matching Electron 1.20.0 tool names).
//! Implements `place_image` (with URL/file/data-URL loading, resize/compress, chroma-key greenscreen,
//! and automatic fallback to the installed `background-remover` plugin when a backdrop isn't flat).

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use archa_core::Id;
use archa_imaging::{
    CropRect, DEFAULT_JPEG_QUALITY, EMBED_SIDE, EncodeFormat, ImageFilters, KeyOptions,
    apply_filters, chroma_key, compress_to_fit, crop, decode, decode_data_url, encode_data_url,
    flip, parse_data_url, resize, sniff_mime,
};
use archa_models::{ImageFit, ImageNode, Node, NodeBase, Op, Paint, PaintFit, Sizing, Visual};
use archa_tools::{ToolError, ToolInfo, ToolScope, doc_property};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Api, ApiError, Result};

const PLACE_IMAGE: &str = "place_image";
const MAX_DOWNLOAD_BYTES: u64 = 25 * 1024 * 1024;
const DOWNLOAD_TIMEOUT_SECS: u64 = 30;

/// Request to key out a flat backdrop colour (greenscreen / magenta / blue / auto) from an image.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ChromaKeyRequest {
    /// Base64 data URL (e.g. `data:image/png;base64,...`) or raw base64 bytes.
    pub src: String,
    /// `#rrggbb`, `green` | `magenta` | `blue` | `auto` (default: auto-sample border).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub color: Option<String>,
    /// 1–100: how far from the key colour counts as background (default: 40).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub tolerance: Option<f32>,
    /// 0–8 px: edge softening / fringe removal (default: 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub feather: Option<f32>,
    /// Remove key colour spill from subject edges (default: true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub despill: Option<bool>,
}

/// Response from [`Api::chroma_key_image`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ChromaKeyResponse {
    pub ok: bool,
    pub png: String,
    pub hex: String,
    pub transparent_ratio: f32,
    pub border_opaque_ratio: f32,
    pub border_match_ratio: f32,
    pub issues: Vec<String>,
}

/// Request to decode, crop, flip, adjust, resize, and re-encode an image in Rust.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ProcessImageRequest {
    /// Base64 data URL or raw base64 image.
    pub src: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub crop_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub crop_y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub crop_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub crop_height: Option<f64>,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub brightness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub contrast: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub saturation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub grayscale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub blur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub max_side: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub target_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub target_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub jpeg_quality: Option<u8>,
}

/// Response from [`Api::process_image`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ProcessImageResponse {
    pub data_url: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
}

pub(crate) fn is_imaging_tool(name: &str) -> bool {
    name == PLACE_IMAGE
}

pub(crate) fn list() -> Vec<ToolInfo> {
    vec![ToolInfo {
        name: PLACE_IMAGE,
        description: "Put a real picture (photo, logo, screenshot) on the canvas as an image layer: from an http(s) URL, a data: URL, or a local file path. Pass fillOf: <frame> to place it as a frame background fill. A picture on a flat green/magenta/blue backdrop can be cut out with transparent: true (uses Cb/Cr chroma key, falling back to the installed background-remover plugin when the backdrop is uneven).",
        input_schema: json!({
            "type": "object",
            "properties": {
                "url": { "type": "string", "description": "http(s) image URL, data: URL, or absolute file path" },
                "fillOf": { "type": "string", "description": "Frame/shape id or unique name to put the picture into as an image fill" },
                "parent": { "type": "string", "description": "Frame/page id or unique name to place it in (default: active page root)" },
                "x": { "type": "number" },
                "y": { "type": "number" },
                "width": { "type": "number", "exclusiveMinimum": 0, "maximum": 20000 },
                "height": { "type": "number", "exclusiveMinimum": 0, "maximum": 20000 },
                "fit": { "type": "string", "enum": ["crop", "fit", "fill"] },
                "cornerRadius": { "type": "number", "minimum": 0, "maximum": 10000 },
                "name": { "type": "string", "maxLength": 200 },
                "transparent": { "type": "boolean", "description": "Key out a flat backdrop colour (greenscreen) for a transparent PNG" },
                "keyColor": { "type": "string", "description": "green | magenta | blue | #rrggbb | auto" },
                "keyTolerance": { "type": "number", "minimum": 1, "maximum": 100 },
                "keyFeather": { "type": "number", "minimum": 0, "maximum": 8 },
                "keyDespill": { "type": "boolean" },
                "doc": doc_property()
            },
            "required": ["url"]
        }),
        scope: ToolScope::Document,
    }]
}

fn decode_src(src: &str) -> Result<(archa_imaging::RgbaImage, &'static str)> {
    let trimmed = src.trim();
    if trimmed.starts_with("data:") {
        return Ok(decode_data_url(trimmed)?);
    }
    let bytes = STANDARD
        .decode(trimmed.as_bytes())
        .map_err(|e| ApiError::Unsupported(format!("invalid base64 image: {e}")))?;
    Ok(decode(&bytes)?)
}

fn load_source_bytes(url: &str) -> Result<(Vec<u8>, &'static str)> {
    let trimmed = url.trim();
    if trimmed.starts_with("data:") {
        let (bytes, declared) = parse_data_url(trimmed)?;
        let mime = sniff_mime(&bytes).unwrap_or_else(|| {
            if declared.as_deref().is_some_and(|m| m.contains("png")) {
                "image/png"
            } else if declared.as_deref().is_some_and(|m| m.contains("webp")) {
                "image/webp"
            } else if declared.as_deref().is_some_and(|m| m.contains("svg")) {
                "image/svg+xml"
            } else {
                "image/jpeg"
            }
        });
        return Ok((bytes, mime));
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(DOWNLOAD_TIMEOUT_SECS)))
            .build()
            .new_agent();
        let mut response = agent
            .get(trimmed)
            .call()
            .map_err(|e| ApiError::Unsupported(format!("failed to download image: {e}")))?;
        let mut buf = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(MAX_DOWNLOAD_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| ApiError::Unsupported(format!("failed to read image body: {e}")))?;
        if buf.len() as u64 > MAX_DOWNLOAD_BYTES {
            return Err(ApiError::Unsupported(format!(
                "image exceeds {} MB limit",
                MAX_DOWNLOAD_BYTES / (1024 * 1024)
            )));
        }
        let mime = sniff_mime(&buf).ok_or_else(|| {
            ApiError::Unsupported(format!(
                "{trimmed} did not return a recognized image format"
            ))
        })?;
        return Ok((buf, mime));
    }

    let path = Path::new(trimmed);
    if !path.is_file() {
        return Err(ApiError::NotFound(format!(
            "image file not found: {trimmed}"
        )));
    }
    let meta = std::fs::metadata(path)
        .map_err(|e| ApiError::Unsupported(format!("cannot stat image file: {e}")))?;
    if meta.len() > MAX_DOWNLOAD_BYTES {
        return Err(ApiError::Unsupported(format!(
            "image exceeds {} MB limit",
            MAX_DOWNLOAD_BYTES / (1024 * 1024)
        )));
    }
    let buf = std::fs::read(path)
        .map_err(|e| ApiError::Unsupported(format!("cannot read image file: {e}")))?;
    let mime = sniff_mime(&buf).ok_or_else(|| {
        ApiError::Unsupported(format!("{trimmed} is not a recognized image format"))
    })?;
    Ok((buf, mime))
}

fn str_arg<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn f64_arg(input: &Value, key: &str) -> Option<f64> {
    input.get(key).and_then(Value::as_f64)
}

#[allow(clippy::cast_possible_truncation)]
fn f32_arg(input: &Value, key: &str) -> Option<f32> {
    f64_arg(input, key).map(|v| v as f32)
}

fn resolve_node_id(doc: &archa_models::Document, reference: &str) -> Result<Id> {
    if let Ok(id) = Id::parse(reference)
        && doc.node(&id).is_some()
    {
        return Ok(id);
    }
    let matches = doc.find_by_name(reference);
    match matches.as_slice() {
        [one] => Ok(one.id().clone()),
        [] => Err(ToolError::BadInput {
            tool: PLACE_IMAGE,
            reason: format!("no node with id or name \"{reference}\""),
        }
        .into()),
        many => Err(ToolError::BadInput {
            tool: PLACE_IMAGE,
            reason: format!(
                "name \"{reference}\" matches {} nodes — pass an id",
                many.len()
            ),
        }
        .into()),
    }
}

struct PreparedImage {
    embed_url: String,
    nat_w: u32,
    nat_h: u32,
    notes: Vec<String>,
}

impl Api {
    /// Applies full Cb/Cr chroma keying (with feather & despill) to a base64 or data URL image.
    #[allow(clippy::unused_self)] // keeps consistent `Api` method surface for commands/tests
    pub fn chroma_key_image(&self, req: &ChromaKeyRequest) -> Result<ChromaKeyResponse> {
        let (mut img, _mime) = decode_src(&req.src)?;
        let res = chroma_key(
            &mut img,
            &KeyOptions {
                color: req.color.clone(),
                tolerance: req.tolerance,
                feather: req.feather,
                despill: req.despill,
            },
        );
        let png = encode_data_url(&img, EncodeFormat::Png, DEFAULT_JPEG_QUALITY)?;
        Ok(ChromaKeyResponse {
            ok: res.ok,
            png,
            hex: res.hex,
            transparent_ratio: res.stats.transparent,
            border_opaque_ratio: res.stats.border_opaque,
            border_match_ratio: res.stats.border_match,
            issues: res.issues,
        })
    }

    /// Decodes an image in Rust and applies optional crop, flip, filter adjustments, resize, and compression.
    #[allow(clippy::unused_self)] // keeps consistent `Api` method surface for commands/tests
    pub fn process_image(&self, req: &ProcessImageRequest) -> Result<ProcessImageResponse> {
        let (mut img, _mime) = decode_src(&req.src)?;

        if req.crop_x.is_some()
            || req.crop_y.is_some()
            || req.crop_width.is_some()
            || req.crop_height.is_some()
        {
            let rect = CropRect {
                x: req.crop_x.unwrap_or(0.0),
                y: req.crop_y.unwrap_or(0.0),
                width: req.crop_width.unwrap_or(1.0),
                height: req.crop_height.unwrap_or(1.0),
            };
            img = crop(&img, rect)?;
        }

        if req.flip_x || req.flip_y {
            flip(&mut img, req.flip_x, req.flip_y);
        }

        let filters = ImageFilters {
            brightness: req.brightness.unwrap_or(1.0),
            contrast: req.contrast.unwrap_or(1.0),
            saturation: req.saturation.unwrap_or(1.0),
            grayscale: req.grayscale.unwrap_or(0.0),
            blur: req.blur.unwrap_or(0.0),
        };
        apply_filters(&mut img, filters);

        if let (Some(tw), Some(th)) = (req.target_width, req.target_height) {
            img = resize(&img, tw, th)?;
        }

        let max_side = req.max_side.unwrap_or(EMBED_SIDE).max(1);
        let quality = req.jpeg_quality.unwrap_or(DEFAULT_JPEG_QUALITY);
        let (final_w, final_h) =
            archa_imaging::fit_within(img.width(), img.height(), max_side, max_side);
        let (bytes, mime) = compress_to_fit(&img, max_side, true, quality)?;
        let data_url = format!("data:{mime};base64,{}", STANDARD.encode(&bytes));

        Ok(ProcessImageResponse {
            data_url,
            mime: mime.to_owned(),
            width: final_w,
            height: final_h,
            bytes: bytes.len(),
        })
    }

    pub(crate) fn call_imaging_tool(
        &self,
        name: &str,
        input: &Value,
        doc_ref: Option<&str>,
    ) -> Result<Value> {
        match name {
            PLACE_IMAGE => self.tool_place_image(input, doc_ref),
            other => Err(ToolError::Unknown(other.to_owned()).into()),
        }
    }

    fn prepare_placed_image(
        &self,
        raw_bytes: &[u8],
        mime: &'static str,
        input: &Value,
    ) -> Result<PreparedImage> {
        let transparent = input
            .get("transparent")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut notes = Vec::new();
        if mime == "image/svg+xml" && !transparent {
            return Ok(PreparedImage {
                embed_url: format!("data:image/svg+xml;base64,{}", STANDARD.encode(raw_bytes)),
                nat_w: 300,
                nat_h: 300,
                notes,
            });
        }

        let (mut img, _decoded_mime) = decode(raw_bytes)?;
        if transparent {
            let opts = KeyOptions {
                color: str_arg(input, "keyColor").map(str::to_owned),
                tolerance: f32_arg(input, "keyTolerance"),
                feather: f32_arg(input, "keyFeather"),
                despill: input.get("keyDespill").and_then(Value::as_bool),
            };
            let original = img.clone();
            let key_res = chroma_key(&mut img, &opts);
            if key_res.ok {
                notes.push(format!(
                    "Transparent background: keyed {} ({}% cleared).",
                    key_res.hex,
                    (key_res.stats.transparent * 100.0).round()
                ));
            } else {
                // `chroma_key` mutates in place for issues raised after border_match >= 0.5 (e.g. >97% cleared,
                // <2% matched, or >5% opaque border); restore the untouched original before fallback/note.
                img = original;
                if self.is_plugin_installed(crate::PLUGIN_ID_BG_REMOVE) {
                    let b64 = format!("data:{mime};base64,{}", STANDARD.encode(raw_bytes));
                    match self.remove_background(&crate::RemoveBackgroundRequest {
                        image_base64: Some(b64),
                        ..crate::RemoveBackgroundRequest::default()
                    }) {
                        Ok(bg_res) => {
                            if let Some(rgba_b64) = bg_res.rgba_base64 {
                                // `plugins/background-remover` returns raw base64-encoded PNG bytes (no data: prefix).
                                let data_url = if rgba_b64.starts_with("data:") {
                                    rgba_b64
                                } else {
                                    format!("data:image/png;base64,{rgba_b64}")
                                };
                                let (cut, _) = decode_data_url(&data_url)?;
                                img = cut;
                                notes.push(
                                    "Transparent background: chroma key failed → removed with background-remover plugin."
                                        .to_owned(),
                                );
                            } else {
                                notes.push(format!(
                                    "Transparent background: chroma key failed ({}) and background-remover plugin returned no rgbaBase64 image; placed original image.",
                                    key_res.issues.join("; ")
                                ));
                            }
                        }
                        Err(err) => {
                            notes.push(format!(
                                "Transparent background: chroma key failed ({}) and background-remover plugin failed ({err}); placed original image.",
                                key_res.issues.join("; ")
                            ));
                        }
                    }
                } else {
                    notes.push(format!(
                        "Transparent background: chroma key failed ({}). Install the background-remover plugin from Settings → Plugin for on-device model fallback; placed original image.",
                        key_res.issues.join("; ")
                    ));
                }
            }
        }
        let (nat_w, nat_h) =
            archa_imaging::fit_within(img.width(), img.height(), EMBED_SIDE, EMBED_SIDE);
        let (compressed, out_mime) =
            compress_to_fit(&img, EMBED_SIDE, !transparent, DEFAULT_JPEG_QUALITY)?;
        Ok(PreparedImage {
            embed_url: format!("data:{out_mime};base64,{}", STANDARD.encode(&compressed)),
            nat_w,
            nat_h,
            notes,
        })
    }

    fn place_as_fill(
        &self,
        doc_id: &Id,
        doc: &archa_models::Document,
        fill_ref: &str,
        fit_str: &str,
        prepared: PreparedImage,
    ) -> Result<Value> {
        let target_id = resolve_node_id(doc, fill_ref)?;
        let mut fills = match doc.node(&target_id) {
            Some(Node::Frame(f)) => f.visual.fills.clone(),
            Some(Node::Rect(r)) => r.visual.fills.clone(),
            Some(Node::Ellipse(e)) => e.visual.fills.clone(),
            Some(Node::Polygon(p)) => p.visual.fills.clone(),
            Some(other) => {
                return Err(ToolError::BadInput {
                    tool: PLACE_IMAGE,
                    reason: format!(
                        "node \"{fill_ref}\" ({}) cannot hold image fills",
                        other.type_name()
                    ),
                }
                .into());
            }
            None => return Err(ApiError::NotFound(fill_ref.to_owned())),
        };
        let paint_fit = match fit_str {
            "fit" => PaintFit::Fit,
            "fill" => PaintFit::Fill,
            _ => PaintFit::Crop,
        };
        fills.insert(
            0,
            Paint::Image {
                src: prepared.embed_url,
                fit: paint_fit,
                scale: 1.0,
                opacity: 1.0,
                visible: true,
            },
        );
        let patch =
            serde_json::Map::from_iter([("fills".to_owned(), serde_json::to_value(fills)?)]);
        self.apply_ops(
            doc_id,
            &[Op::Update {
                id: target_id.clone(),
                patch,
            }],
        )?;
        Ok(json!({
            "id": target_id,
            "mode": "fill",
            "width": prepared.nat_w,
            "height": prepared.nat_h,
            "notes": prepared.notes,
        }))
    }

    fn tool_place_image(&self, input: &Value, doc_ref: Option<&str>) -> Result<Value> {
        let url = str_arg(input, "url").ok_or_else(|| ToolError::BadInput {
            tool: PLACE_IMAGE,
            reason: "missing `url` (http(s) URL, data: URL, or local file path)".to_owned(),
        })?;
        let (raw_bytes, mime) = load_source_bytes(url)?;
        let prepared = self.prepare_placed_image(&raw_bytes, mime, input)?;

        let doc_id = self.resolve_document(doc_ref)?;
        let doc = self.get_document(&doc_id)?;
        let fit_str = str_arg(input, "fit").unwrap_or("crop");
        if let Some(fill_ref) = str_arg(input, "fillOf") {
            return self.place_as_fill(&doc_id, &doc, fill_ref, fit_str, prepared);
        }

        let PreparedImage {
            embed_url,
            nat_w,
            nat_h,
            notes,
        } = prepared;
        let layer_name = str_arg(input, "name").unwrap_or("Image").to_owned();
        let parent_id = if let Some(p_ref) = str_arg(input, "parent") {
            resolve_node_id(&doc, p_ref)?
        } else {
            doc.pages
                .first()
                .map(|p| p.root_id.clone())
                .ok_or_else(|| ApiError::NotFound("document has no pages".to_owned()))?
        };

        let aspect = if nat_h > 0 {
            f64::from(nat_w) / f64::from(nat_h)
        } else {
            1.0
        };
        let validate_dim = |key: &str| -> Result<Option<f64>> {
            let Some(val) = input.get(key) else {
                return Ok(None);
            };
            let n = val.as_f64().ok_or_else(|| ToolError::BadInput {
                tool: PLACE_IMAGE,
                reason: format!("`{key}` must be a finite positive number <= 20000"),
            })?;
            if !n.is_finite() || n <= 0.0 || n > 20_000.0 {
                return Err(ToolError::BadInput {
                    tool: PLACE_IMAGE,
                    reason: format!("`{key}` must be a finite number in (0, 20000], got {n}"),
                }
                .into());
            }
            Ok(Some(n))
        };
        let (width, height) = match (validate_dim("width")?, validate_dim("height")?) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, (w / aspect).max(1.0)),
            (None, Some(h)) => ((h * aspect).max(1.0), h),
            (None, None) => (f64::from(nat_w.min(600)), f64::from(nat_h.min(600))),
        };
        let node_id = Id::new();
        let node = Node::Image(ImageNode {
            base: NodeBase {
                id: node_id.clone(),
                name: layer_name.clone(),
                parent_id: Some(parent_id.clone()),
                x: f64_arg(input, "x").unwrap_or(0.0),
                y: f64_arg(input, "y").unwrap_or(0.0),
                width,
                height,
                visible: true,
                locked: false,
                opacity: 1.0,
                rotation: 0.0,
                sizing: Sizing::default(),
                absolute: false,
                meta: std::collections::BTreeMap::new(),
                bindings: None,
            },
            visual: Visual::default(),
            src: embed_url,
            fit: match fit_str {
                "fit" => ImageFit::Fit,
                "fill" => ImageFit::Fill,
                _ => ImageFit::Crop,
            },
            corner_radius: f64_arg(input, "cornerRadius").unwrap_or(0.0),
        });
        self.apply_ops(
            &doc_id,
            &[Op::Insert {
                parent_id,
                index: None,
                node: serde_json::to_value(node)?,
            }],
        )?;

        Ok(json!({
            "id": node_id,
            "name": layer_name,
            "width": width,
            "height": height,
            "naturalWidth": nat_w,
            "naturalHeight": nat_h,
            "notes": notes,
        }))
    }
}
