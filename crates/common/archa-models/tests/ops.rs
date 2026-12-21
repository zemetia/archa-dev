use archa_core::Id;
use archa_models::{Document, Op, apply_ops};
use serde_json::{Map, json};

fn seed_canvas(doc: &mut Document, root: &Id) -> (Id, Id, Id, Vec<Op>) {
    let frame_id = Id::new();
    let rect_id = Id::new();
    let child_frame_id = Id::new();
    let res = apply_ops(
        doc,
        &[
            Op::Insert {
                node: json!({
                    "id": frame_id,
                    "type": "frame",
                    "name": "Hero",
                    "x": 10,
                    "y": 20,
                    "width": 800,
                    "height": 600,
                    "layout": "column",
                    "gap": 12
                }),
                parent_id: root.clone(),
                index: None,
            },
            Op::Insert {
                node: json!({
                    "id": rect_id,
                    "type": "rect",
                    "name": "Button",
                    "x": 0,
                    "y": 0,
                    "width": 120,
                    "height": 40,
                    "cornerRadius": 8
                }),
                parent_id: frame_id.clone(),
                index: None,
            },
            Op::Insert {
                node: json!({
                    "id": child_frame_id,
                    "type": "frame",
                    "name": "Sidebar",
                    "x": 900,
                    "y": 20,
                    "width": 300,
                    "height": 600
                }),
                parent_id: root.clone(),
                index: None,
            },
        ],
    )
    .unwrap();
    (frame_id, rect_id, child_frame_id, res.inverse)
}

#[test]
fn insert_update_move_delete_and_undo_round_trip() {
    let mut doc = Document::new("Canvas Test");
    let root = doc.pages[0].root_id.clone();
    let (frame_id, rect_id, child_frame_id, insert_inv) = seed_canvas(&mut doc, &root);
    assert_eq!(doc.validate(), Ok(()));
    assert_eq!(doc.node(&root).unwrap().children().len(), 2);
    assert_eq!(
        doc.node(&frame_id).unwrap().children(),
        std::slice::from_ref(&rect_id)
    );

    let mut patch = Map::new();
    patch.insert("name".into(), json!("Primary Button"));
    patch.insert("width".into(), json!(180));
    patch.insert("visible".into(), json!(false));
    patch.insert("opacity".into(), json!(0.5));
    let upd_res = apply_ops(
        &mut doc,
        &[Op::Update {
            id: rect_id.clone(),
            patch,
        }],
    )
    .unwrap();
    assert_eq!(doc.node(&rect_id).unwrap().base().name, "Primary Button");
    assert_eq!(doc.node(&rect_id).unwrap().base().width, 180.0);
    assert!(!doc.node(&rect_id).unwrap().base().visible);

    let mov_res = apply_ops(
        &mut doc,
        &[Op::Move {
            id: rect_id.clone(),
            parent_id: child_frame_id.clone(),
            index: Some(0),
        }],
    )
    .unwrap();
    assert_eq!(
        doc.node(&child_frame_id).unwrap().children(),
        std::slice::from_ref(&rect_id)
    );
    assert_eq!(doc.node(&frame_id).unwrap().children(), []);

    let del_res = apply_ops(
        &mut doc,
        &[Op::Delete {
            id: child_frame_id.clone(),
        }],
    )
    .unwrap();
    assert!(doc.node(&child_frame_id).is_none());
    assert!(doc.node(&rect_id).is_none());
    assert_eq!(doc.validate(), Ok(()));

    apply_ops(&mut doc, &del_res.inverse).unwrap();
    assert_eq!(
        doc.node(&child_frame_id).unwrap().children(),
        std::slice::from_ref(&rect_id)
    );
    apply_ops(&mut doc, &mov_res.inverse).unwrap();
    assert_eq!(
        doc.node(&frame_id).unwrap().children(),
        std::slice::from_ref(&rect_id)
    );
    apply_ops(&mut doc, &upd_res.inverse).unwrap();
    assert_eq!(doc.node(&rect_id).unwrap().base().name, "Button");
    assert_eq!(doc.node(&rect_id).unwrap().base().width, 120.0);
    assert!(doc.node(&rect_id).unwrap().base().visible);
    apply_ops(&mut doc, &insert_inv).unwrap();
    assert_eq!(doc.node(&root).unwrap().children(), []);
    assert_eq!(doc.nodes.len(), 1);
    assert_eq!(doc.validate(), Ok(()));
}

#[test]
fn atomic_rollback_and_invariants() {
    let mut doc = Document::new("Rollback");
    let root = doc.pages[0].root_id.clone();
    let frame_id = Id::new();
    apply_ops(
        &mut doc,
        &[Op::Insert {
            node: json!({
                "id": frame_id,
                "type": "frame",
                "name": "Box",
                "width": 100,
                "height": 100
            }),
            parent_id: root.clone(),
            index: None,
        }],
    )
    .unwrap();
    let snapshot = doc.clone();

    // Second op tries to mutate immutable `id` -> entire batch rolls back.
    let mut bad_patch = Map::new();
    bad_patch.insert("id".into(), json!("hacked"));
    let err = apply_ops(
        &mut doc,
        &[
            Op::Insert {
                node: json!({
                    "id": Id::new(),
                    "type": "rect",
                    "name": "Temp"
                }),
                parent_id: frame_id.clone(),
                index: None,
            },
            Op::Update {
                id: frame_id.clone(),
                patch: bad_patch,
            },
        ],
    )
    .unwrap_err();
    assert!(err.to_string().contains("cannot be changed"));
    assert_eq!(doc, snapshot);

    // Cannot move a frame into itself.
    assert!(
        apply_ops(
            &mut doc,
            &[Op::Move {
                id: frame_id.clone(),
                parent_id: frame_id,
                index: None,
            }]
        )
        .is_err()
    );
    assert_eq!(doc, snapshot);
}
