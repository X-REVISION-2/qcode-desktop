//! Pre-admission credential review for a user draft, using the Qcode server's bounded scanner.
use crate::{App, Source, attachments, send::SubmitMode};
use opencode_kernel::{KernelBuilder, Slot};
use rune::Tx;
use serde_json::{Value, json};
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{Receiver, TryRecvError};

static GUARD: Slot<State> = Slot::new();

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking {
        key: u64,
        mode: SubmitMode,
        reply: Receiver<Result<Vec<String>, String>>,
    },
    Warned {
        key: u64,
        until: i64,
    },
    Approved {
        key: u64,
    },
}

pub(crate) fn payload(s: &App) -> Value {
    let wire = s.mention_wire();
    let directory = s.composer_directory();
    let quotes = s.kernel.slots.get(&crate::quote::QUOTE).quotes();
    let text = opencode_kit::quote::model_text(&wire.text, &quotes);
    let commented = quotes.iter().filter_map(|quote| quote.file()).map(|file| {
        let (a, b) = file.lines.unwrap_or((0, 0));
        crate::mentions::context_input(&directory, &file.path, a, b)
    });
    let files = wire
        .files
        .into_iter()
        .chain(commented)
        .chain(crate::add_selection::inputs(s, &directory))
        .chain(attachments::inputs(&s.composer_ext.attach.files))
        .filter_map(|file| {
            if let Some(inline) = file.inline {
                if inline.bytes.len() > 2_000_000 || std::str::from_utf8(&inline.bytes).is_err() {
                    return None;
                }
                use base64::Engine;
                return Some(format!(
                    "data:{};base64,{}",
                    inline.mime,
                    base64::engine::general_purpose::STANDARD.encode(&inline.bytes)
                ));
            }
            (!file.uri.is_empty()).then_some(file.uri)
        })
        .chain(
            s.composer_ext
                .attach
                .paths
                .iter()
                .map(|file| file.path.clone()),
        )
        .collect::<Vec<_>>();
    json!({ "text": text, "files": files, "skills": wire.skills.iter().map(|skill| &skill.id).collect::<Vec<_>>() })
}

fn key(s: &App, payload: &Value) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    crate::plugin_host::services::composer_state::current_route_key(s).hash(&mut hash);
    crate::servers::runtime::active(s).as_str().hash(&mut hash);
    payload.to_string().hash(&mut hash);
    hash.finish()
}

pub(crate) fn allow(s: &mut App, mode: SubmitMode) -> bool {
    if !s.live() {
        return true;
    }
    let Source::Live { server, .. } = &*s.source else {
        return true;
    };
    let mut draft = payload(s);
    let fingerprint = key(s, &draft);
    let state = s.kernel.slots.get(&GUARD);
    match state {
        State::Approved { key } if *key == fingerprint => {
            s.kernel.slots.insert(&GUARD, State::Idle);
            return true;
        }
        State::Warned { key, until } if *key == fingerprint && *until > *s.now_ms => {
            s.kernel.slots.insert(&GUARD, State::Idle);
            return true;
        }
        State::Checking { key, .. } if *key == fingerprint => return false,
        _ => {}
    }
    let server = server.clone();
    let directory = s.composer_directory();
    let waker = (*s.waker).clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    draft["action"] = json!("draft-check");
    let spawned = rune::task::spawn("qcode-draft-check", move || {
        let result = server
            .plugin_request(
                "POST",
                "/api/experimental/qcode/workspace",
                Some(draft),
                Some(&directory),
                &[],
                Some(std::time::Duration::from_secs(10)),
            )
            .and_then(|(status, body, _)| {
                if status == 404 {
                    return Ok(Vec::new());
                }
                if !(200..300).contains(&status) {
                    return Err("Draft scanner unavailable".into());
                }
                let body = body.ok_or_else(|| "Draft scanner returned no result".to_owned())?;
                let data = body.get("data").unwrap_or(&body);
                Ok(data["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|item| item["title"].as_str().map(str::to_owned))
                    .collect())
            });
        let _ = sender.send(result);
        if let Some(wake) = waker {
            wake();
        }
    });
    if spawned.is_err() {
        crate::status_toast::say(
            s,
            "Draft scan unavailable",
            "Press Send again to continue with this draft.",
        );
        s.kernel.slots.insert(
            &GUARD,
            State::Warned {
                key: fingerprint,
                until: *s.now_ms + 30_000,
            },
        );
        return false;
    }
    s.kernel.slots.insert(
        &GUARD,
        State::Checking {
            key: fingerprint,
            mode,
            reply: receiver,
        },
    );
    false
}

fn poll(s: &mut App, _now: f64, tx: &mut Tx) -> bool {
    let State::Checking {
        key: fingerprint,
        mode,
        reply,
    } = s.kernel.slots.get(&GUARD)
    else {
        return false;
    };
    let (fingerprint, mode) = (*fingerprint, *mode);
    let result = match reply.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => return false,
        Err(TryRecvError::Disconnected) => Err("Draft scanner unavailable".into()),
    };
    if key(s, &payload(s)) != fingerprint {
        s.kernel.slots.insert(&GUARD, State::Idle);
        return false;
    }
    match result {
        Ok(findings) if findings.is_empty() => {
            s.kernel
                .slots
                .insert(&GUARD, State::Approved { key: fingerprint });
            s.submit_mode(mode, tx);
        }
        result => {
            let title = if result.is_ok() {
                "Potential credentials detected"
            } else {
                "Draft scan unavailable"
            };
            let details = match result {
                Ok(findings) => format!(
                    "{}. Values hidden. Edit the draft or press Send again within 30 seconds to confirm.",
                    findings.join(" · ")
                ),
                Err(_) => {
                    "Press Send again within 30 seconds to continue with this draft.".to_owned()
                }
            };
            crate::status_toast::say(s, title, &details);
            s.kernel.slots.insert(
                &GUARD,
                State::Warned {
                    key: fingerprint,
                    until: *s.now_ms + 30_000,
                },
            );
        }
    }
    true
}

pub(crate) fn register(builder: &mut KernelBuilder<App>) {
    builder.register_slot(&GUARD);
    builder.schedule(
        crate::tick::stage::INGEST_HYDRATE,
        "qcode-draft-check",
        poll,
    );
}
