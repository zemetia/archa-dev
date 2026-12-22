use std::path::PathBuf;

use archa_bg_remove::{
    BgError, BgRemoveOptions, DEFAULT_MODEL_ID, ExecutionProvider, MODEL_REGISTRY, ModelPrecision,
    PostprocessParams, find_model, is_model_present,
    postprocess::{
        apply_mask_refined, apply_threshold_and_feather, check_subject_present,
        decontaminate_edges, encode_mask_png, encode_rgba_png, guided_filter, raw_output_to_mask,
        upscale_mask,
    },
    preprocess::{decode_image_bytes, preprocess_rgba},
    remove_background_image, resolve_model_variant, sha256_file,
};
use image::RgbaImage;

#[test]
fn registry_has_default_and_permissive_licenses() {
    let default = find_model(DEFAULT_MODEL_ID).expect("default model must exist");
    assert_eq!(default.id, "birefnet-lite");
    assert_eq!(default.input_size, 1024);
    assert!(default.output_is_logits);

    for spec in MODEL_REGISTRY {
        assert!(matches!(spec.license, "MIT" | "Apache-2.0"));
        assert_ne!(spec.variants, []);
        for v in spec.variants {
            assert!(v.bytes > 1_000_000);
            assert_eq!(v.sha256.len(), 64);
        }
    }
}

#[test]
fn resolve_model_rejects_unknown_and_missing_precision() {
    assert!(matches!(
        resolve_model_variant(Some("unknown"), None),
        Err(BgError::UnknownModel(_))
    ));
    assert!(matches!(
        resolve_model_variant(Some("birefnet-lite"), Some(ModelPrecision::Uint8)),
        Err(BgError::UnsupportedPrecision { .. })
    ));
}

#[test]
fn preprocess_normalizes_imagenet_and_resizes_nchw() {
    let mut px = Vec::with_capacity(8 * 4 * 4);
    for _ in 0..(8 * 4) {
        px.extend_from_slice(&[255, 128, 0, 255]);
    }
    let img = RgbaImage::from_raw(8, 4, px).unwrap();
    let mean = [0.485, 0.456, 0.406];
    let std = [0.229, 0.224, 0.225];
    let t = preprocess_rgba(&img, 2, mean, std).unwrap();
    assert_eq!(t.data.len(), 12);
    let exp_r = (1.0 - mean[0]) / std[0];
    let exp_g = (128.0 / 255.0 - mean[1]) / std[1];
    let exp_b = (0.0 - mean[2]) / std[2];
    for i in 0..4 {
        assert!((t.data[i] - exp_r).abs() < 1e-3);
        assert!((t.data[4 + i] - exp_g).abs() < 1e-3);
        assert!((t.data[8 + i] - exp_b).abs() < 1e-3);
    }
}

#[test]
fn raw_output_to_mask_handles_logits_and_probs() {
    let m_logits = raw_output_to_mask(&[-10.0, 0.0, 10.0], true);
    assert_eq!(m_logits[0], 0);
    assert!((i32::from(m_logits[1]) - 128).abs() <= 1);
    assert_eq!(m_logits[2], 255);

    let m_probs = raw_output_to_mask(&[-0.5, 0.5, 1.5], false);
    assert_eq!(m_probs[0], 0);
    assert!((i32::from(m_probs[1]) - 128).abs() <= 1);
    assert_eq!(m_probs[2], 255);
}

#[test]
fn check_subject_present_matches_electron() {
    assert!(matches!(
        check_subject_present(&[]),
        Err(BgError::NoSubject)
    ));
    assert!(matches!(
        check_subject_present(&[1; 100]),
        Err(BgError::NoSubject)
    ));
    assert!(check_subject_present(&[2; 100]).is_ok());
}

#[test]
fn upscale_threshold_feather_guided_and_decontaminate() {
    let dst = upscale_mask(&[0, 255, 0, 255], 2, 6, 4).unwrap();
    assert_eq!(dst.len(), 24);
    assert_eq!(dst[0], 0);
    assert_eq!(dst[5], 255);

    let mut mask = vec![0.0_f32; 16 * 16];
    for y in 4..12 {
        for x in 4..12 {
            mask[y * 16 + x] = 1.0;
        }
    }
    let feathered = apply_threshold_and_feather(&mask, 16, 16, 0.5, 2.0);
    assert!(feathered[4 * 16 + 3] > 0.0);

    let refined = guided_filter(&mask, &mask, 16, 16, 2, 1e-3);
    assert!(refined.iter().all(|&v| (0.0..=1.0).contains(&v)));

    let mut rgba = vec![0_u8; 12 * 4];
    let mut alpha = vec![0.0_f32; 12];
    for x in 0..6 {
        rgba[x * 4] = 240;
        rgba[x * 4 + 1] = 20;
        rgba[x * 4 + 2] = 20;
        rgba[x * 4 + 3] = 255;
        alpha[x] = 1.0;
    }
    rgba[6 * 4] = 20;
    rgba[6 * 4 + 1] = 220;
    rgba[6 * 4 + 2] = 20;
    rgba[6 * 4 + 3] = 255;
    alpha[6] = 0.35;
    decontaminate_edges(&mut rgba, &alpha, 12, 1);
    assert!(rgba[6 * 4] > 100);
    assert!(rgba[6 * 4 + 1] < 160);
}

#[test]
fn apply_mask_refined_and_png_encoding() {
    let img = RgbaImage::from_raw(
        4,
        4,
        (0..16)
            .flat_map(|i| [200, 100, 50, if i == 0 { 0 } else { 255 }])
            .collect(),
    )
    .unwrap();
    let (out, mask) = apply_mask_refined(&img, &[255; 4], 2, PostprocessParams::default()).unwrap();
    assert_eq!(out.as_raw()[3], 0);
    assert_eq!(out.as_raw()[7], 255);
    let rgba_png = encode_rgba_png(&out).unwrap();
    let mask_png = encode_mask_png(4, 4, &mask).unwrap();
    assert!(rgba_png.starts_with(b"\x89PNG"));
    assert!(mask_png.starts_with(b"\x89PNG"));
    let decoded = decode_image_bytes(&rgba_png).unwrap();
    assert_eq!(decoded.as_raw()[3], 0);
}

#[test]
fn sha256_file_matches_known_digest() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("x.bin");
    std::fs::write(&p, b"hello").unwrap();
    assert_eq!(
        sha256_file(&p).unwrap(),
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
    );
}

#[test]
fn integration_birefnet_lite_when_runtime_and_model_present() {
    let models_dir =
        std::env::var("ARCHA_MODELS_DIR").map_or_else(|_| PathBuf::from("models"), PathBuf::from);
    let runtime_lib = std::env::var("ORT_DYLIB_PATH")
        .map_or_else(|_| PathBuf::from("runtime/onnxruntime.dll"), PathBuf::from);
    let (_spec, variant) = resolve_model_variant(Some("birefnet-lite"), None).unwrap();
    if !is_model_present(&models_dir, variant) || !runtime_lib.is_file() {
        eprintln!(
            "skipping integration test: need {} and {}",
            variant.filename,
            runtime_lib.display()
        );
        return;
    }

    let img = RgbaImage::from_fn(256, 256, |x, y| {
        let dx = x.cast_signed() - 128;
        let dy = y.cast_signed() - 128;
        if dx * dx + dy * dy < 60 * 60 {
            image::Rgba([220, 40, 40, 255])
        } else {
            image::Rgba([240, 240, 240, 255])
        }
    });
    let out = remove_background_image(
        &models_dir,
        &runtime_lib,
        &img,
        &BgRemoveOptions {
            provider: ExecutionProvider::Cpu,
            ..BgRemoveOptions::default()
        },
    )
    .unwrap();
    assert!(out.rgba_png.starts_with(b"\x89PNG"));
    assert!(out.mask_png.starts_with(b"\x89PNG"));
}
