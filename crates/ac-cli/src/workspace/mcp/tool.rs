use super::stand_in;
use serde_json::{Map, Value, json};

pub(super) struct Tool {
    pub(super) name: &'static str,
    pub(super) description: &'static str,
    pub(super) fields: &'static [&'static str],
}

impl Tool {
    pub(super) fn reads(&self) -> bool {
        self.fields.is_empty()
    }
    pub(super) fn schema(&self, board: bool) -> Value {
        let board = if board && self.name == "status" {
            " `board` is an open goal summary with wip, open_goals and recent_proposals alongside. Set board to full for the detailed first screen instead."
        } else {
            ""
        };
        let mut properties: Map<_, _> = self
            .fields
            .iter()
            .map(|s| (s.to_string(), json!({"type":"string","minLength":1})))
            .collect();
        if !board.is_empty() {
            properties.insert("board".into(), json!({"type":"string","const":"full"}));
        }
        stand_in::schema(self.name, &mut properties);
        if self.fields.contains(&"role") {
            properties.insert("role".into(), json!({"type":"string","const":"user"}));
            properties.insert(
                "previous_revision".into(),
                json!({"type":"string","minLength":1}),
            );
        }
        json!({"name":self.name,"description":format!("{}{board}", self.description),
            "inputSchema":{"type":"object","properties":properties,"required":self.fields,"additionalProperties":false},
            "annotations":{"readOnlyHint":self.reads()}})
    }
}
