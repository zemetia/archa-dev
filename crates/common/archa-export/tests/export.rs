use archa_core::{CancelToken, JobId};
use archa_export::{
    ExportError, ExportFormat, ExportJob, ExportPhase, ExportProgress, ExportQuality,
    QualityPreset, export, export_to_file,
};
use archa_models::{Document, Node, Rect};

fn doc_with_a_frame() -> Document {
    let mut doc = Document::new("d");
    doc.frames.push(Node::frame("f", Rect::default()));
    doc
}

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
    assert_eq!(
        export(&doc_with_a_frame(), ExportFormat::Pdf, QualityPreset::Print),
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
fn progress_carries_the_job_id_and_starts_with_load() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.pdf");
    let job = ExportJob::new(JobId::parse("job-1").unwrap(), CancelToken::new());
    let mut seen = Vec::new();
    let result = export_to_file(
        &doc_with_a_frame(),
        ExportFormat::Pdf,
        QualityPreset::Draft,
        &out,
        &job,
        &mut |p| seen.push(p),
    );
    assert_eq!(result, Err(ExportError::NotImplemented("pdf")));
    assert_eq!(
        seen,
        vec![ExportProgress::new(&job.id, ExportPhase::Load, 0, 1)]
    );
    assert!(!out.exists(), "a failed export must not leave a file");
}

#[test]
fn a_cancelled_job_stops_before_rendering() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.png");
    let job = ExportJob::detached();
    job.cancel.cancel();
    let result = export_to_file(
        &doc_with_a_frame(),
        ExportFormat::Png,
        QualityPreset::Draft,
        &out,
        &job,
        &mut |_| {},
    );
    assert_eq!(result, Err(ExportError::Cancelled));
    assert!(!out.exists());
}
