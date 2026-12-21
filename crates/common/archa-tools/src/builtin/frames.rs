use serde_json::{Value, json};

use crate::{Result, Tool, ToolContext};

/// Lists top-level frames: the cheapest way for an agent to learn what a document contains.
pub struct ListFrames;

impl Tool for ListFrames {
    fn name(&self) -> &'static str {
        "list_frames"
    }

    fn description(&self) -> &'static str {
        "List the top-level frames of the open document (id, name, size)."
    }

    fn input_schema(&self) -> Value {
        json!({ "type": "object", "properties": {}, "additionalProperties": false })
    }

    fn call(&self, ctx: &mut ToolContext, _input: Value) -> Result<Value> {
        let doc = ctx.document()?;
        let frames: Vec<Value> = doc
            .frames()
            .into_iter()
            .map(|f| {
                let b = f.base();
                json!({ "id": b.id, "name": b.name, "x": b.x, "y": b.y, "width": b.width, "height": b.height })
            })
            .collect();
        Ok(json!({ "frames": frames }))
    }
}
