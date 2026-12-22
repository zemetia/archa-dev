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

#[test]
fn slide_deck_with_text_image_frame_and_embed_round_trips_losslessly() {
    let mut doc = Document::new("Slides Deck");
    let root = doc.pages[0].root_id.clone();

    let s1 = Id::new();
    let s2 = Id::new();
    let text_id = Id::new();
    let img_id = Id::new();
    let embed_id = Id::new();

    let mut slide1 = Node::frame(
        s1.clone(),
        "Slide 1",
        root.clone(),
        0.0,
        0.0,
        1920.0,
        1080.0,
    );
    if let Node::Frame(ref mut f) = slide1 {
        f.children = vec![text_id.clone(), img_id.clone(), embed_id.clone()];
    }
    let slide2 = Node::frame(
        s2.clone(),
        "Slide 2",
        root.clone(),
        2000.0,
        0.0,
        1920.0,
        1080.0,
    );

    let text_node: Node = serde_json::from_value(json!({
        "id": text_id,
        "type": "text",
        "name": "Heading",
        "parentId": s1,
        "x": 100,
        "y": 100,
        "width": 900,
        "height": 140,
        "text": "Editable title",
        "fontSize": 72,
        "fontWeight": 700
    }))
    .unwrap();
    let img_node: Node = serde_json::from_value(json!({
        "id": img_id,
        "type": "image",
        "name": "Hero",
        "parentId": s1,
        "x": 100,
        "y": 300,
        "width": 640,
        "height": 480,
        "src": "asset:images/hero.png",
        "fit": "crop"
    }))
    .unwrap();
    let embed_node: Node = serde_json::from_value(json!({
        "id": embed_id,
        "type": "embed",
        "name": "Website",
        "parentId": s1,
        "x": 800,
        "y": 300,
        "width": 960,
        "height": 540,
        "url": "https://example.com",
        "cornerRadius": 12
    }))
    .unwrap();

    doc.nodes.insert(s1.clone(), slide1);
    doc.nodes.insert(s2.clone(), slide2);
    doc.nodes.insert(text_id, text_node);
    doc.nodes.insert(img_id, img_node);
    doc.nodes.insert(embed_id, embed_node);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children = vec![s1.clone(), s2.clone()];
    }

    assert!(doc.validate().is_ok());
    assert_eq!(doc.frames().len(), 2);

    // Reorder Slide 2 before Slide 1 using standard `move` op.
    let move_op: archa_models::Op = serde_json::from_value(json!({
        "op": "move",
        "id": s2,
        "parentId": root,
        "index": 0
    }))
    .unwrap();
    archa_models::apply_ops(&mut doc, &[move_op]).unwrap();

    // Serialize and deserialize back; verify zero data loss and preserved slide order.
    let serialized = serde_json::to_string(&doc).unwrap();
    let restored: Document = serde_json::from_str(&serialized).unwrap();
    assert_eq!(restored, doc);
    if let Some(Node::Page(p)) = restored.nodes.get(&root) {
        assert_eq!(p.children, vec![s2, s1]);
    } else {
        panic!("expected page root");
    }
}
