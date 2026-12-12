//! Discover local Claude Code and Codex transcripts for a project without importing them.
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Session {
    pub path: PathBuf,
    pub label: String,
    modified: std::time::SystemTime,
}

pub fn discover(directory: &str) -> Vec<Session> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    let Some(home) = home.map(PathBuf::from) else { return Vec::new() };
    let claude = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| home.join(".claude"));
    let codex = std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".codex"));
    let mut result = Vec::new();
    let project_key: String = directory.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    walk(&claude.join("projects").join(project_key), 0, "Claude", directory, &mut result);
    walk(&codex.join("sessions"), 3, "Codex", directory, &mut result);
    result.sort_by(|a, b| b.modified.cmp(&a.modified));
    result.truncate(30);
    result
}

fn walk(root: &Path, depth: usize, source: &str, directory: &str, result: &mut Vec<Session>) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() && depth > 0 { walk(&path, depth - 1, source, directory, result); continue; }
        if !kind.is_file() || path.extension().and_then(|s| s.to_str()) != Some("jsonl") { continue; }
        let Ok(file) = std::fs::File::open(&path) else { continue };
        let mut lines = BufReader::new(file).lines();
        let Some(Ok(first)) = lines.next() else { continue };
        let Ok(first) = serde_json::from_str::<Value>(&first) else { continue };
        let cwd = first.get("cwd").or_else(|| first.pointer("/payload/cwd")).and_then(Value::as_str);
        if cwd.is_some_and(|cwd| !same_directory(cwd, directory)) || (source == "Codex" && cwd.is_none()) { continue; }
        let label = std::iter::once(first).chain(lines.take(32).filter_map(Result::ok).filter_map(|line| serde_json::from_str(&line).ok()))
            .find_map(|v| {
                let msg = v.get("message").or_else(|| v.get("payload")).unwrap_or(&v);
                if msg.get("role").and_then(Value::as_str) != Some("user") { return None; }
                let content = msg.get("content")?;
                content.as_str().or_else(|| content.as_array()?.iter().find_map(|p| p.get("text")?.as_str())).map(str::to_owned)
            }).unwrap_or_else(|| path.file_stem().and_then(|s| s.to_str()).unwrap_or("Session").to_owned());
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(72).collect::<String>();
        let modified = entry.metadata().and_then(|m| m.modified()).unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        result.push(Session { path, label: format!("{source} · {label}"), modified });
    }
}

fn same_directory(a: &str, b: &str) -> bool {
    a.trim_end_matches(['/', '\\']).replace('\\', "/") == b.trim_end_matches(['/', '\\']).replace('\\', "/")
}
