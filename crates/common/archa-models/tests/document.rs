use archa_core::Id;
use archa_models::{Document, ModelError, Node, dropped_paths};
use serde_json::json;

#[test]
fn empty_document_is_valid_with_one_page() {
    let doc = Document::new("Deck");
    assert_eq!(doc.name(), "Deck");
    assert_eq!(doc.pages.len(), 1);
    assert_eq!(doc.frames().len(), 0);
    assert!(doc.validate().is_ok());
}

#[test]
fn blank_name_is_rejected() {
    let doc = Document::new("   ");
    assert_eq!(doc.validate(), Err(ModelError::EmptyName));
}

#[test]
fn frames_and_subtree_size_track_page_hierarchy() {
    let mut doc = Document::new("Deck");
    let root = doc.pages[0].root_id.clone();
    let frame_id = Id::new();
    let mut frame = Node::frame(
        frame_id.clone(),
        "Hero",
        root.clone(),
        10.0,
        20.0,
        800.0,
        600.0,
    );
    let child_id = Id::new();
    let child = Node::page(child_id.clone(), "Bad");
    if let Node::Frame(ref mut f) = frame {
        f.children.push(child_id.clone());
    }
    doc.nodes.insert(frame_id.clone(), frame);
    doc.nodes.insert(child_id.clone(), child);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(frame_id.clone());
    }

    assert_eq!(doc.frames().len(), 1);
    assert_eq!(doc.subtree_size(&frame_id), 2);
    // `child` has parent_id = None, so problems() reports ParentMismatch.
    assert!(matches!(
        doc.problems().as_slice(),
        [ModelError::ParentMismatch { .. }]
    ));
}

#[test]
fn dropped_paths_reports_unknown_keys() {
    let raw = json!({ "id": "a", "futureProp": 1, "nested": { "ok": true, "extra": "x" } });
    let kept = json!({ "id": "a", "nested": { "ok": true } });
    let dropped = dropped_paths(&raw, &kept);
    assert_eq!(dropped, vec!["futureProp", "nested.extra"]);
}
