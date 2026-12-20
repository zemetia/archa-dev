use archa_export::{
    ExportError, ExportFormat, ExportPhase, ExportProgress, ExportQuality, QualityPreset, export,
    export_with_progress,
};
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

#[test]
fn progress_starts_with_load_even_when_the_renderer_is_a_stub() {
    let mut doc = Document::new("d");
    doc.frames.push(Node::frame("f", Rect::default()));
    let mut seen = Vec::new();
    let result = export_with_progress(&doc, ExportFormat::Pdf, QualityPreset::Draft, &mut |p| {
        seen.push(p);
    });
    assert_eq!(result, Err(ExportError::NotImplemented("pdf")));
    assert_eq!(seen, vec![ExportProgress::new(ExportPhase::Load, 0, 1)]);
}
