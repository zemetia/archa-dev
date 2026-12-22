use archa_imaging::{
    ChromaKey, CropRect, EncodeFormat, ImageFilters, ImagingError, KeyOptions, Rgb, RgbaImage,
    apply_filters, apply_mask, choose_format, chroma_key, compress_to_fit, crop, decode,
    decode_data_url, detect_key, encode_data_url, encode_jpeg, encode_png, fit_within, flip,
    parse_key_color, resize, sniff_mime,
};

fn solid_rgba(w: u32, h: u32, px: [u8; 4]) -> RgbaImage {
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        pixels.extend_from_slice(&px);
    }
    RgbaImage::new(w, h, pixels).unwrap()
}

fn green_with_red_box(w: u32, h: u32) -> RgbaImage {
    let mut img = solid_rgba(w, h, [0, 255, 0, 255]);
    let x0 = w / 3;
    let x1 = (w * 2) / 3;
    let y0 = h / 3;
    let y1 = (h * 2) / 3;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            img.pixels_mut()[i..i + 4].copy_from_slice(&[220, 30, 30, 255]);
        }
    }
    img
}

#[test]
fn chroma_key_clears_key_colour_and_keeps_others() {
    let mut img = RgbaImage::new(2, 1, vec![0, 255, 0, 255, 200, 20, 20, 255]).unwrap();
    ChromaKey::green().apply(&mut img);
    assert_eq!(img.pixels()[3], 0);
    assert_eq!(img.pixels()[7], 255);
}

#[test]
fn bad_buffer_is_rejected() {
    assert!(matches!(
        RgbaImage::new(2, 2, vec![0; 4]),
        Err(ImagingError::BadBuffer { .. })
    ));
}

#[test]
fn fit_within_keeps_ratio_and_never_upscales() {
    assert_eq!(fit_within(4000, 2000, 1000, 1000), (1000, 500));
    assert_eq!(fit_within(100, 50, 1000, 1000), (100, 50));
}

#[test]
fn transparency_forces_png() {
    let opaque = RgbaImage::new(1, 1, vec![1, 2, 3, 255]).unwrap();
    let clear = RgbaImage::new(1, 1, vec![1, 2, 3, 0]).unwrap();
    assert_eq!(choose_format(&opaque), EncodeFormat::Jpeg);
    assert_eq!(choose_format(&clear), EncodeFormat::Png);
}

#[test]
fn encode_decode_png_jpeg_and_data_url_roundtrip() {
    let img = solid_rgba(8, 6, [120, 80, 200, 255]);
    let png = encode_png(&img).unwrap();
    assert_eq!(sniff_mime(&png), Some("image/png"));
    let (decoded_png, mime) = decode(&png).unwrap();
    assert_eq!(mime, "image/png");
    assert_eq!(decoded_png, img);

    let jpg = encode_jpeg(&img, 92).unwrap();
    assert_eq!(sniff_mime(&jpg), Some("image/jpeg"));
    let (decoded_jpg, mime) = decode(&jpg).unwrap();
    assert_eq!(mime, "image/jpeg");
    assert_eq!((decoded_jpg.width(), decoded_jpg.height()), (8, 6));

    let data_url = encode_data_url(&img, EncodeFormat::Png, 90).unwrap();
    assert!(data_url.starts_with("data:image/png;base64,"));
    let (from_url, _) = decode_data_url(&data_url).unwrap();
    assert_eq!(from_url, img);
}

#[test]
fn sniff_mime_detects_svg_and_webp() {
    assert_eq!(
        sniff_mime(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
        Some("image/svg+xml")
    );
    assert_eq!(sniff_mime(b"RIFF\x00\x00\x00\x00WEBP"), Some("image/webp"));
    assert_eq!(sniff_mime(b"not an image"), None);
}

#[test]
fn crop_and_flip_preserve_expected_pixels() {
    let mut img = RgbaImage::new(
        2,
        2,
        vec![
            10, 0, 0, 255, 20, 0, 0, 255, // top row
            30, 0, 0, 255, 40, 0, 0, 255, // bottom row
        ],
    )
    .unwrap();
    let cropped = crop(
        &img,
        CropRect {
            x: 0.5,
            y: 0.5,
            width: 0.5,
            height: 0.5,
        },
    )
    .unwrap();
    assert_eq!((cropped.width(), cropped.height()), (1, 1));
    assert_eq!(cropped.pixels(), &[40, 0, 0, 255]);

    flip(&mut img, true, false);
    assert_eq!(&img.pixels()[0..4], &[20, 0, 0, 255]);
    assert_eq!(&img.pixels()[4..8], &[10, 0, 0, 255]);

    flip(&mut img, false, true);
    assert_eq!(&img.pixels()[0..4], &[40, 0, 0, 255]);
    assert_eq!(&img.pixels()[4..8], &[30, 0, 0, 255]);
}

#[test]
fn invalid_crop_returns_error() {
    let img = solid_rgba(4, 4, [255, 0, 0, 255]);
    assert!(matches!(
        crop(
            &img,
            CropRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 1.0
            }
        ),
        Err(ImagingError::InvalidCrop(_))
    ));
}

#[test]
fn filters_apply_grayscale_and_brightness_and_blur() {
    let mut img = solid_rgba(4, 4, [200, 100, 50, 255]);
    apply_filters(
        &mut img,
        ImageFilters {
            grayscale: 1.0,
            ..ImageFilters::default()
        },
    );
    assert_eq!(img.pixels()[0], img.pixels()[1]);
    assert_eq!(img.pixels()[1], img.pixels()[2]);

    let mut dark = solid_rgba(2, 2, [100, 100, 100, 255]);
    apply_filters(
        &mut dark,
        ImageFilters {
            brightness: 2.0,
            ..ImageFilters::default()
        },
    );
    assert!(dark.pixels()[0] >= 195);

    let mut sharp = solid_rgba(5, 5, [0, 0, 0, 255]);
    sharp.pixels_mut()[(2 * 5 + 2) * 4] = 255;
    apply_filters(
        &mut sharp,
        ImageFilters {
            blur: 1.0,
            ..ImageFilters::default()
        },
    );
    assert!(sharp.pixels()[(2 * 5 + 2) * 4] < 255);
    assert!(sharp.pixels()[(2 * 5 + 1) * 4] > 0);
}

#[test]
fn resize_and_compress_to_fit_downscale_cleanly() {
    let img = solid_rgba(400, 200, [30, 120, 200, 255]);
    let resized = resize(&img, 100, 50).unwrap();
    assert_eq!((resized.width(), resized.height()), (100, 50));

    let (bytes, mime) = compress_to_fit(&img, 100, true, 85).unwrap();
    assert_eq!(mime, "image/jpeg");
    let (decoded, _) = decode(&bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (100, 50));

    let alpha_img = solid_rgba(400, 200, [30, 120, 200, 128]);
    let (_bytes, mime) = compress_to_fit(&alpha_img, 100, true, 85).unwrap();
    assert_eq!(mime, "image/png");
}

#[test]
fn cbcr_chroma_key_removes_flat_greenscreen_and_detects_uneven_border() {
    let mut img = green_with_red_box(24, 24);
    let (detected, match_ratio) = detect_key(&img);
    assert!(match_ratio > 0.99);
    assert!(detected.g > 200.0);

    let res = chroma_key(
        &mut img,
        &KeyOptions {
            color: Some("green".to_owned()),
            tolerance: Some(40.0),
            feather: Some(1.0),
            despill: Some(true),
        },
    );
    assert!(res.ok, "expected clean key, got issues: {:?}", res.issues);
    assert_eq!(img.pixels()[3], 0, "corner pixel should be transparent");
    let center = ((12 * 24 + 12) * 4) as usize;
    assert_eq!(
        img.pixels()[center + 3],
        255,
        "red subject center should stay opaque"
    );

    // Uneven border (3 equally mixed colours: 33% each) must fail border_match < 0.5 and leave pixels untouched.
    let mut uneven = solid_rgba(12, 12, [0, 255, 0, 255]);
    for y in 0..12 {
        for x in 0..12 {
            let i = (y * 12 + x) * 4;
            match (x + y) % 3 {
                0 => uneven.pixels_mut()[i..i + 4].copy_from_slice(&[255, 0, 0, 255]),
                1 => uneven.pixels_mut()[i..i + 4].copy_from_slice(&[0, 255, 0, 255]),
                _ => uneven.pixels_mut()[i..i + 4].copy_from_slice(&[0, 0, 255, 255]),
            }
        }
    }
    let bad = chroma_key(&mut uneven, &KeyOptions::default());
    assert!(!bad.ok);
    assert!(bad.stats.border_match < 0.5);
    assert_ne!(bad.issues, Vec::<String>::new());
    assert_eq!(uneven.pixels()[3], 255);
}

#[test]
fn parse_key_color_handles_named_and_hex() {
    assert_eq!(parse_key_color(Some("green")), Some(Rgb::GREEN));
    assert_eq!(parse_key_color(Some("MAGENTA")), Some(Rgb::MAGENTA));
    assert_eq!(parse_key_color(Some("blue")), Some(Rgb::BLUE));
    assert_eq!(
        parse_key_color(Some("#f0a")),
        Some(Rgb {
            r: 255.0,
            g: 0.0,
            b: 170.0
        })
    );
    assert_eq!(parse_key_color(Some("auto")), None);
}

#[test]
fn apply_mask_multiplies_and_upscales_alpha() {
    let mut img = solid_rgba(4, 4, [255, 255, 255, 255]);
    let mask = [0u8, 255, 0, 255]; // 2x2: left clear, right opaque
    apply_mask(&mut img, &mask, 2, 2).unwrap();
    assert_eq!(img.pixels()[3], 0);
    assert_eq!(img.pixels()[3 * 4 + 3], 255);
}

#[test]
fn corrupt_and_truncated_images_fail_cleanly() {
    assert!(decode(b"").is_err());
    assert!(decode(b"not an image at all").is_err());
    let valid_png = encode_png(&solid_rgba(4, 4, [10, 20, 30, 255])).unwrap();
    let truncated = &valid_png[..valid_png.len() / 2];
    assert!(decode(truncated).is_err());
}

#[test]
fn one_by_one_image_handles_codec_crop_flip_blur_and_key() {
    let mut img = solid_rgba(1, 1, [0, 255, 0, 255]);
    let png = encode_png(&img).unwrap();
    let (decoded, mime) = decode(&png).unwrap();
    assert_eq!(mime, "image/png");
    assert_eq!((decoded.width(), decoded.height()), (1, 1));

    let cropped = crop(&img, CropRect::default()).unwrap();
    assert_eq!((cropped.width(), cropped.height()), (1, 1));
    flip(&mut img, true, true);
    apply_filters(
        &mut img,
        ImageFilters {
            blur: 3.0,
            ..ImageFilters::default()
        },
    );
    let res = chroma_key(&mut img, &KeyOptions::default());
    assert!(res.stats.border_match > 0.9);
}

#[test]
fn nan_and_infinite_crop_values_are_rejected() {
    let img = solid_rgba(4, 4, [255, 0, 0, 255]);
    assert!(matches!(
        crop(
            &img,
            CropRect {
                x: f64::NAN,
                y: 0.0,
                width: 0.5,
                height: 0.5
            }
        ),
        Err(ImagingError::InvalidCrop(_))
    ));
    assert!(matches!(
        crop(
            &img,
            CropRect {
                x: 0.0,
                y: 0.0,
                width: f64::INFINITY,
                height: 0.5
            }
        ),
        Err(ImagingError::InvalidCrop(_))
    ));
}

#[test]
fn oversized_png_dimensions_are_rejected_by_decode() {
    // Minimal PNG header claiming 20000x20000 (> 16384 limit / 64 MP).
    let mut fake = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // signature
        0x00, 0x00, 0x00, 0x0D, // IHDR length
        b'I', b'H', b'D', b'R',
    ];
    fake.extend_from_slice(&20_000u32.to_be_bytes());
    fake.extend_from_slice(&20_000u32.to_be_bytes());
    fake.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    assert!(decode(&fake).is_err());
}

#[test]
fn detect_key_tie_break_is_deterministic() {
    // 2x1 border: one pure red pixel, one pure blue pixel (exact 1-to-1 tie).
    let img = RgbaImage::new(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
    let first = detect_key(&img).0;
    for _ in 0..10 {
        assert_eq!(detect_key(&img).0, first);
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn naive_box_blur_rgba(image: &mut RgbaImage, radius: usize) {
    let w = image.width() as usize;
    let h = image.height() as usize;
    let d = (2 * radius + 1) as f32;
    let mut tmp = vec![0u8; w * h * 4];
    let pixels = image.pixels_mut();
    for _pass in 0..2 {
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0f32; 4];
                for k in 0..=(2 * radius) {
                    let sx = (x + k).saturating_sub(radius).min(w - 1);
                    let idx = (y * w + sx) * 4;
                    for c in 0..4 {
                        acc[c] += f32::from(pixels[idx + c]);
                    }
                }
                let out_idx = (y * w + x) * 4;
                for c in 0..4 {
                    tmp[out_idx + c] = (acc[c] / d).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        for x in 0..w {
            for y in 0..h {
                let mut acc = [0.0f32; 4];
                for k in 0..=(2 * radius) {
                    let sy = (y + k).saturating_sub(radius).min(h - 1);
                    let idx = (sy * w + x) * 4;
                    for c in 0..4 {
                        acc[c] += f32::from(tmp[idx + c]);
                    }
                }
                let out_idx = (y * w + x) * 4;
                for c in 0..4 {
                    pixels[out_idx + c] = (acc[c] / d).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

#[test]
fn sliding_window_blur_matches_naive_box_blur() {
    let w = 9u32;
    let h = 7u32;
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            pixels.extend_from_slice(&[
                u8::try_from((x * 29 + y * 13) % 256).unwrap(),
                u8::try_from((x * 11 + y * 37) % 256).unwrap(),
                u8::try_from((x * 43 + y * 7) % 256).unwrap(),
                u8::try_from((x * 17 + y * 23) % 256).unwrap(),
            ]);
        }
    }
    let base = RgbaImage::new(w, h, pixels).unwrap();
    for radius in [1u32, 2, 3, 5] {
        let mut fast = base.clone();
        let mut naive = base.clone();
        apply_filters(
            &mut fast,
            ImageFilters {
                blur: f64::from(radius),
                ..ImageFilters::default()
            },
        );
        naive_box_blur_rgba(&mut naive, radius as usize);
        assert_eq!(
            fast.pixels(),
            naive.pixels(),
            "sliding-window blur mismatch at radius={radius}"
        );
    }
}
