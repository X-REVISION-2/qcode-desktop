use serde::Deserialize;
use serde_json::{Value, json};

use super::{Server, WireError, encode_component};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Session,
    Memory,
    Instructions,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Session => "Session",
            Self::Memory => "Memory",
            Self::Instructions => "Instructions",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub project: String,
    pub external: bool,
    pub session_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Edge {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Document {
    pub node: Node,
    pub markdown: String,
    pub revision: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Snapshot {
    pub name: String,
    pub uri: String,
}

fn route(endpoint: &str, directory: &str) -> String {
    format!(
        "/api/knowledge{endpoint}?location%5Bdirectory%5D={}",
        encode_component(directory)
    )
}

fn decode<T: serde::de::DeserializeOwned>(response: Result<Value, WireError>) -> Result<T, String> {
    serde_json::from_value(response.map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())
}

impl Server {
    pub fn knowledge_graph(&self, directory: &str) -> Result<Graph, String> {
        let response = self.get(&route("", directory));
        if response
            .as_ref()
            .is_err_and(|error| matches!(error.status(), Some(404 | 405)))
        {
            return Err("This server does not support project knowledge. Update the qcode server and try again.".into());
        }
        decode(response)
    }

    pub fn knowledge_document(&self, directory: &str, id: &str) -> Result<Document, String> {
        decode(self.get(&route(
            &format!("/document/{}", encode_component(id)),
            directory,
        )))
    }

    pub fn knowledge_snapshot(&self, directory: &str, id: &str) -> Result<Snapshot, String> {
        decode(self.get(&route(
            &format!("/attachment/{}", encode_component(id)),
            directory,
        )))
    }

    pub fn save_knowledge(
        &self,
        directory: &str,
        document: Value,
        instructions: bool,
    ) -> Result<Document, String> {
        let endpoint = if instructions {
            "/instructions"
        } else {
            "/memory"
        };
        decode(self.write("POST", &route(endpoint, directory), Some(document)))
    }

    pub fn remove_knowledge(&self, directory: &str, id: &str) -> Result<(), String> {
        self.write(
            "DELETE",
            &route(&format!("/memory/{}", encode_component(id)), directory),
            None,
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    }
}

pub fn memory_payload(
    id: Option<&str>,
    revision: Option<&str>,
    title: &str,
    markdown: &str,
    session: Option<&str>,
) -> Value {
    let mut body = json!({ "title": title, "markdown": markdown });
    if let Some(id) = id {
        body["id"] = id.into();
    }
    if let Some(revision) = revision {
        body["revision"] = revision.into();
    }
    if let Some(session) = session {
        body["sessionID"] = session.into();
    }
    body
}
