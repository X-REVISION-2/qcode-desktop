//! Convert external text conversations to the server's session-import format.
use std::path::Path;
use opencode_kit::client::{message_id, session_id};
use serde_json::{Map, Value, json};

pub fn parse(text: &str, path: &Path, directory: &str, now: u64) -> Result<Map<String, Value>, String> {
    let text = text.trim();
    if text.is_empty() { return Err("The selected file is empty".into()); }
    let markdown = path.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("md") || s.eq_ignore_ascii_case("markdown"));
    let value = match serde_json::from_str::<Value>(text) {
        Ok(value) => Some(value),
        Err(_) if markdown => None,
        Err(_) => Some(Value::Array(text.lines().filter(|line| !line.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>().map_err(|_| "Invalid JSON or JSONL transcript")?)),
    };
    if let Some(Value::Object(map)) = &value {
        if map.get("info").is_some() && map.get("messages").is_some_and(Value::is_array) { return Ok(map.clone()); }
    }
    let mut turns = Vec::new();
    if let Some(value) = &value { collect(value, &mut turns); } else { parse_markdown(text, &mut turns); }
    if turns.is_empty() && markdown { turns.push(("user", text.to_owned())); }
    if turns.is_empty() { return Err("No conversation messages found in this file".into()); }
    let title = value.as_ref().and_then(|v| v.get("name")).and_then(Value::as_str).filter(|s| !s.is_empty()).or_else(|| path.file_stem().and_then(|s| s.to_str())).unwrap_or("Imported session");
    let messages: Vec<Value> = turns.into_iter().enumerate().map(|(index, (role, text))| {
        let time = now + index as u64;
        if role == "user" { json!({"id": message_id(), "type":"user", "text":text, "time":{"created":time}}) }
        else { json!({"id":message_id(), "type":"assistant", "agent":"build", "model":{"providerID":"imported", "id":"imported"}, "content":[{"type":"text", "text":text}], "time":{"created":time, "completed":time}}) }
    }).collect();
    let data = json!({"info":{"id":session_id(), "projectID":"global", "title":title, "location":{"directory":directory}, "cost":0, "tokens":{"input":0,"output":0,"reasoning":0,"cache":{"read":0,"write":0}}, "time":{"created":now,"updated":now}}, "messages":messages});
    data.as_object().cloned().ok_or_else(|| "Could not prepare import".into())
}

fn collect(value: &Value, out: &mut Vec<(&'static str, String)>) {
    if let Some(items) = value.as_array() { for item in items { collect(item, out); } return; }
    if let Some(items) = value.get("chat_messages").or_else(|| value.get("messages")).and_then(Value::as_array) {
        for item in items { collect(item, out); } return;
    }
    let entry = value.get("payload").or_else(|| value.get("message")).unwrap_or(value);
    let role = match entry.get("role").or_else(|| entry.get("sender")).and_then(Value::as_str) {
        Some("human" | "user") => "user", Some("assistant") => "assistant", _ => return,
    };
    let text = extract(entry.get("content").unwrap_or(&Value::Null));
    let text = if text.is_empty() { extract(entry.get("text").unwrap_or(&Value::Null)) } else { text };
    if !text.trim().is_empty() { out.push((role, text)); }
}

fn extract(value: &Value) -> String {
    if let Some(text) = value.as_str() { return text.to_owned(); }
    value.as_array().map(|parts| parts.iter().filter_map(|part| {
        match part.get("type").and_then(Value::as_str) {
            Some("text" | "input_text" | "output_text") => part.get("text").and_then(Value::as_str), _ => None,
        }
    }).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

fn parse_markdown(text: &str, out: &mut Vec<(&'static str, String)>) {
    let mut fence = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let marker = trimmed.chars().next();
            if fence.is_none() { fence = marker; } else if fence == marker { fence = None; }
        } else if fence.is_none() {
            let heading = trimmed.trim_start_matches('#').trim().trim_start_matches("**").trim_end_matches(':').trim_end_matches("**").trim_end_matches(':').trim();
            if trimmed.starts_with('#') || trimmed.starts_with("**") {
                let role = match heading.to_ascii_lowercase().as_str() { "user" | "human" => Some("user"), "assistant" | "claude" | "codex" => Some("assistant"), _ => None };
                if let Some(role) = role { out.push((role, String::new())); continue; }
            }
        }
        if let Some((_, body)) = out.last_mut() { if !body.is_empty() { body.push('\n'); } body.push_str(line); }
    }
    for (_, body) in out.iter_mut() { *body = body.trim().to_owned(); }
    out.retain(|(_, body)| !body.is_empty());
}
