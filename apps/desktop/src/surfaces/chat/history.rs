//! Local records are independent of the window, the model request and agent session storage.
//! One row per conversation. Keep device preferences and server routing outside the record so
//! future opt-in sync can exchange individual revisions without exporting the desktop profile.
use opencode_kit::{client::message_id, model::ModelRef};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::storage;

const GLOBAL: &str = "opencode.global.dat";
const MODE: &str = "qcode.mode";

pub(super) fn last_mode() -> super::Mode {
    if storage::json(GLOBAL, MODE) == Some(json!("chat")) {
        super::Mode::Chat
    } else {
        super::Mode::Agents
    }
}

pub(super) fn remember(mode: super::Mode) {
    storage::set_json(
        GLOBAL,
        MODE,
        &json!(match mode {
            super::Mode::Chat => "chat",
            super::Mode::Agents => "agents",
        }),
    );
}

#[derive(Serialize, Deserialize)]
pub(super) struct Turn {
    pub id: String,
    pub at: i64,
    pub model: Option<ModelRef>,
    pub user: String,
    pub assistant: String,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Conversation {
    pub id: String,
    pub updated_at: i64,
    pub turns: Vec<Turn>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum Record<T = Conversation> {
    Saved(T),
    Deleted { id: String, updated_at: i64 },
}

impl Conversation {
    pub fn new() -> Self {
        Self {
            id: format!("chat_{}", message_id()),
            updated_at: 0,
            turns: vec![],
        }
    }

    pub fn title(&self) -> String {
        self.turns
            .first()
            .map(|t| {
                t.user
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(90)
                    .collect()
            })
            .unwrap_or_else(|| "New chat".into())
    }

    // Generate.text accepts a single prompt. Pass only the completed turns from this chat,
    // quoting every line so embedded newlines cannot start another transcript entry.
    pub fn request(&self, input: &str, model: Option<&ModelRef>) -> Value {
        let mut prompt = String::new();
        if !self.turns.is_empty() {
            prompt.push_str("Previous conversation, quoted for context:\n");
            for turn in &self.turns {
                for (role, message) in [("User", &turn.user), ("Assistant", &turn.assistant)] {
                    prompt.push_str(role);
                    prompt.push_str(" wrote\n");
                    for line in message.lines() {
                        prompt.push_str("> ");
                        prompt.push_str(line);
                        prompt.push('\n');
                    }
                }
            }
            prompt.push_str("\nReply directly to the new user message below. Output only your answer, without a speaker label.\n\n");
        }
        prompt.push_str(input);
        let mut body = json!({ "prompt": prompt });
        if let Some(model) = model {
            body["model"] = json!({"providerID": model.provider, "id": model.id});
        }
        body
    }
}

pub(super) fn load(namespace: &str) -> Vec<Conversation> {
    let mut chats: Vec<_> = storage::items(namespace)
        .unwrap_or_default()
        .into_iter()
        .filter_map(
            |(key, value)| match serde_json::from_str::<Record>(&value).ok()? {
                Record::Saved(chat) if chat.id == key && !chat.turns.is_empty() => Some(chat),
                _ => None,
            },
        )
        .collect();
    chats.sort_by_key(|chat| std::cmp::Reverse(chat.updated_at));
    chats
}

// The final turn ID identifies the revision. If another window advanced this chat, save
// the divergent reply as a separate branch. A deleted chat must never be resurrected.
pub(super) fn append(namespace: &str, chat: &mut Conversation, turn: Turn) -> bool {
    if let Some(data) = storage::text(namespace, &chat.id) {
        match serde_json::from_str::<Record>(&data) {
            Ok(Record::Deleted { .. }) => return false,
            Ok(Record::Saved(latest))
                if latest.turns.last().map(|t| &t.id) == chat.turns.last().map(|t| &t.id) => {}
            _ => chat.id = Conversation::new().id,
        }
    }
    chat.updated_at = turn.at;
    chat.turns.push(turn);
    let value = serde_json::to_string(&Record::Saved(&*chat))
        .expect("chat records contain only JSON values");
    storage::set(namespace, &chat.id, value);
    true
}

pub(super) fn delete(namespace: &str, id: &str, updated_at: i64) {
    // Retain only the deletion marker, never the deleted text or model.
    let deleted: Record = Record::Deleted {
        id: id.into(),
        updated_at,
    };
    storage::set(namespace, id, serde_json::to_string(&deleted).unwrap());
}
