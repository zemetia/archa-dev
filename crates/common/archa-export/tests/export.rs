use archa_export::{ExportError, ExportFormat, ExportQuality, QualityPreset, export};
use archa_models::{Document, Node, Rect};

#[test]
fn empty_document_is_rejected_for_every_format() {
    for f in [ExportFormat::Pdf, ExportFormat::Svg, ExportFormat::Png] {
        assert_eq!(
            export(&Document::new("d"), f, QualityPreset::Draft),
            Err(ExportError::EmptyDocument)
        );
    }
}

#[test]
fn stubs_say_so() {
    let mut doc = Document::new("d");
    doc.frames.push(Node::frame("f", Rect::default()));
    assert_eq!(
        export(&doc, ExportFormat::Pdf, QualityPreset::Print),
        Err(ExportError::NotImplemented("pdf"))
    );
}

#[test]
fn presets_are_ordered() {
    let d = ExportQuality::from_preset(QualityPreset::Draft);
    let p = ExportQuality::from_preset(QualityPreset::Print);
    assert!(d.dpi < p.dpi && d.jpeg_quality < p.jpeg_quality);
}
