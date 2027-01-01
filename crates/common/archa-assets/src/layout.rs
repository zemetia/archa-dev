//! Fixed folder layout of the asset library and the extension to kind mapping.

use crate::model::AssetKind;

/// Top-level folders, created on open. Users can add sub-folders anywhere below them.
pub const TOP_FOLDERS: &[&str] = &[
    "images",
    "svg",
    "video",
    "audio",
    "models3d",
    "textures",
    "fonts",
    "scenes",
    "downloads",
    "generated/video",
    "generated/images",
    "generated/models3d",
    "misc",
];

/// Folder new files of a kind go to when the caller names none.
pub fn default_folder(kind: AssetKind, generated: bool) -> &'static str {
    match (kind, generated) {
        (AssetKind::Video, true) => "generated/video",
        (AssetKind::Image | AssetKind::Svg, true) => "generated/images",
        (AssetKind::Model3d, true) => "generated/models3d",
        (AssetKind::Image, false) => "images",
        (AssetKind::Svg, false) => "svg",
        (AssetKind::Video, false) => "video",
        (AssetKind::Audio, _) => "audio",
        (AssetKind::Model3d, false) => "models3d",
        (AssetKind::Texture, _) => "textures",
        (AssetKind::Font, _) => "fonts",
        (AssetKind::Scene, _) => "scenes",
        (AssetKind::Other, _) => "misc",
    }
}

/// Kind from a file extension (case-insensitive, without the dot).
pub fn kind_of(extension: &str) -> AssetKind {
    match extension.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "bmp" => AssetKind::Image,
        "svg" => AssetKind::Svg,
        "mp4" | "webm" | "mov" | "mkv" => AssetKind::Video,
        "mp3" | "wav" | "ogg" | "m4a" | "flac" | "aac" => AssetKind::Audio,
        "glb" | "gltf" | "obj" | "fbx" | "stl" => AssetKind::Model3d,
        "hdr" | "exr" | "ktx2" | "dds" => AssetKind::Texture,
        "ttf" | "otf" | "woff" | "woff2" => AssetKind::Font,
        "js" | "json" => AssetKind::Scene,
        _ => AssetKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_map_to_kinds_case_insensitively() {
        assert_eq!(kind_of("PNG"), AssetKind::Image);
        assert_eq!(kind_of("glb"), AssetKind::Model3d);
        assert_eq!(kind_of("woff2"), AssetKind::Font);
        assert_eq!(kind_of("xyz"), AssetKind::Other);
    }

    #[test]
    fn generated_files_go_under_generated() {
        assert_eq!(default_folder(AssetKind::Video, true), "generated/video");
        assert_eq!(default_folder(AssetKind::Image, false), "images");
        assert!(TOP_FOLDERS.contains(&default_folder(AssetKind::Audio, false)));
    }
}
