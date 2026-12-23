//! The playground's HTTP call: one POST with a JSON body, and a display copy of the reply.

use std::time::Duration;

use base64::Engine;
use rune::time::Instant;
use serde_json::Value;

#[cfg(target_arch = "wasm32")]
extern crate ureq_web as ureq;

use crate::Kind;

const TIMEOUT: Duration = Duration::from_secs(120);
const MAX_BYTES: u64 = 64 << 20;

/// One request the host runs off the UI thread.
#[derive(Clone, Debug)]
pub struct Request {
    pub kind: Kind,
    pub url: String,
    pub api_key: String,
    pub body: String,
}

/// What came back, ready to draw.
#[derive(Clone, Debug)]
pub struct Reply {
    pub status: u16,
    pub duration_ms: u64,
    pub content_type: String,
    pub body: String,
    pub image: Option<Vec<u8>>,
    pub error: Option<String>,
}

impl Reply {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn summary(&self) -> String {
        let status = if self.status == 0 {
            "No response".to_owned()
        } else {
            format!("HTTP {}", self.status)
        };
        format!("{status} \u{00b7} {} ms", self.duration_ms)
    }
}

/// Posts the request and reads the reply.
pub fn execute(request: Request) -> Reply {
    let started = Instant::now();
    let config = net_trust::agent_config_for(&request.url)
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(5)
        .build();
    let agent = net_trust::build_agent(config);
    let mut call = agent
        .post(&request.url)
        .header("content-type", "application/json")
        .header("accept", "application/json");
    if !request.api_key.trim().is_empty() {
        call = call.header(
            "authorization",
            format!("Bearer {}", request.api_key.trim()),
        );
    }
    let mut response = match call.send(request.body.as_bytes()) {
        Ok(response) => response,
        Err(error) => {
            return Reply {
                status: 0,
                duration_ms: elapsed(started),
                content_type: String::new(),
                body: String::new(),
                image: None,
                error: Some(error.to_string()),
            };
        }
    };
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let bytes = match response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
    {
        Ok(bytes) => bytes,
        Err(error) => {
            return Reply {
                status,
                duration_ms: elapsed(started),
                content_type,
                body: String::new(),
                image: None,
                error: Some(error.to_string()),
            };
        }
    };
    let duration_ms = elapsed(started);
    let (body, image) = if request.kind == Kind::Image && content_type.starts_with("image/") {
        (
            format!("Binary image ({content_type}, {} bytes)", bytes.len()),
            Some(bytes),
        )
    } else {
        let mut body = String::from_utf8_lossy(&bytes).into_owned();
        let mut image = None;
        if let Ok(mut value) = serde_json::from_str::<Value>(&body) {
            if request.kind == Kind::Image {
                image = extract_image(&agent, &value);
                scrub_images(&mut value);
            }
            body = serde_json::to_string_pretty(&value).unwrap_or(body);
        }
        (body, image)
    };
    Reply {
        status,
        duration_ms,
        content_type,
        body,
        image,
        error: None,
    }
}

/// Reads the qcode generation envelope (packages/schema/src/generate.ts).
pub fn configured_reply(kind: Kind, mut value: Value, duration_ms: u64) -> Reply {
    let image = if kind == Kind::Image {
        let images = value["data"]["images"].as_array_mut();
        let mut preview = None;
        for item in images.into_iter().flatten() {
            if let Some(data) = item["data"].as_str() {
                if preview.is_none() {
                    preview = decode_base64(data);
                }
                item["data"] = Value::String(format!("<{} base64 characters>", data.len()));
            }
        }
        preview
    } else {
        None
    };
    Reply {
        status: 200,
        duration_ms,
        content_type: "application/json".into(),
        body: serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string()),
        image,
        error: None,
    }
}

fn elapsed(started: Instant) -> u64 {
    started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
}

fn extract_image(agent: &ureq::Agent, value: &Value) -> Option<Vec<u8>> {
    match image_reference(value)? {
        ImageRef::Base64(text) => decode_base64(&text),
        ImageRef::Url(url) => fetch_image(agent, &url),
    }
}

enum ImageRef {
    Base64(String),
    Url(String),
}

fn image_reference(value: &Value) -> Option<ImageRef> {
    for container in ["data", "images", "output", "artifacts", "result"] {
        let Some(items) = value.get(container).and_then(Value::as_array) else {
            continue;
        };
        for item in items {
            if let Some(reference) = item_reference(item) {
                return Some(reference);
            }
        }
    }
    item_reference(value)
}

fn item_reference(item: &Value) -> Option<ImageRef> {
    let text = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
    if let Some(b64) = text("b64_json")
        .or_else(|| text("b64"))
        .or_else(|| text("base64"))
        .filter(|s| !s.is_empty())
    {
        return Some(ImageRef::Base64(b64));
    }
    let http = |url: &str| url.starts_with("http://") || url.starts_with("https://");
    let reference = |url: String| {
        if url.starts_with("data:image") {
            ImageRef::Base64(url)
        } else {
            ImageRef::Url(url)
        }
    };
    if let Some(url) = text("url").filter(|url| http(url) || url.starts_with("data:image")) {
        return Some(reference(url));
    }
    if let Some(image_url) = item.get("image_url") {
        if let Some(url) = image_url
            .as_str()
            .map(str::to_owned)
            .filter(|url| http(url) || url.starts_with("data:image"))
        {
            return Some(reference(url));
        }
        if let Some(url) = image_url
            .get("url")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .filter(|url| http(url) || url.starts_with("data:image"))
        {
            return Some(reference(url));
        }
    }
    None
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let raw = text.split_once(',').map_or(text, |(_, body)| body);
    let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD
        .decode(compact)
        .ok()
        .filter(|bytes| !bytes.is_empty())
}

fn fetch_image(agent: &ureq::Agent, url: &str) -> Option<Vec<u8>> {
    let mut response = agent.get(url).call().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    if !content_type.is_empty()
        && !content_type.starts_with("image/")
        && !content_type.starts_with("application/octet-stream")
    {
        return None;
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

/// Keeps the raw JSON readable: an image's bytes are already shown in the preview.
fn scrub_images(value: &mut Value) {
    match value {
        Value::Object(object) => {
            for (key, item) in object.iter_mut() {
                if matches!(key.as_str(), "b64_json" | "b64" | "base64") {
                    if let Some(text) = item.as_str()
                        && text.len() > 64
                    {
                        *item = Value::String(format!("<{} bytes>", text.len()));
                    }
                } else {
                    scrub_images(item);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(scrub_images),
        _ => {}
    }
}
