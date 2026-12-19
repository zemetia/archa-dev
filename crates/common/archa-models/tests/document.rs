use archa_core::Id;
use archa_models::{Document, ModelError, Node, Rect, Slide};

fn frame() -> Node {
    Node::frame(
        "Cover",
        Rect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        },
    )
}

#[test]
fn new_document_is_valid() {
    Document::new("Deck").validate().unwrap();
}

#[test]
fn empty_title_is_rejected() {
    assert_eq!(Document::new("  ").validate(), Err(ModelError::EmptyTitle));
}

#[test]
fn duplicate_ids_are_rejected() {
    let mut doc = Document::new("Deck");
    let f = frame();
    doc.frames = vec![f.clone(), f];
    assert!(matches!(doc.validate(), Err(ModelError::DuplicateId(_))));
}

#[test]
fn dangling_slide_is_rejected() {
    let mut doc = Document::new("Deck");
    doc.slides.push(Slide {
        id: Id::new(),
        name: "1".into(),
        frame_id: Id::new(),
    });
    assert!(matches!(
        doc.validate(),
        Err(ModelError::DanglingSlide { .. })
    ));
}

#[test]
fn json_round_trip() {
    let mut doc = Document::new("Deck");
    doc.frames.push(frame());
    let json = serde_json::to_string(&doc).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&json).unwrap(), doc);
}
