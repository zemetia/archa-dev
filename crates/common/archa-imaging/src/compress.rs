use crate::RgbaImage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeFormat {
    Png,
    Jpeg,
}

/// PNG when transparency must survive, JPEG for opaque photos.
#[must_use]
pub fn choose_format(image: &RgbaImage) -> EncodeFormat {
    if image.has_alpha() {
        EncodeFormat::Png
    } else {
        EncodeFormat::Jpeg
    }
}
