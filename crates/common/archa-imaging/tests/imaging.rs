use archa_imaging::{ChromaKey, EncodeFormat, ImagingError, RgbaImage, choose_format, fit_within};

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
