use std::time::Duration;

use opencode_kit::client::Server;
use opencode_kit::servers::ServerKey;
use rune::Tx;
use serde_json::Value;

use super::{Kind, ModelPlaygroundHost, state, state_mut};
use opencode_feature_model_playground::configured::{Catalog, Model};

use crate::{App, Source};

#[derive(PartialEq, Eq)]
pub(super) struct Owner {
    key: ServerKey,
    base: String,
}

pub(super) fn owner(s: &App) -> Option<Owner> {
    let Source::Live { server, .. } = &*s.source else {
        return None;
    };
    Some(Owner {
        key: crate::servers::runtime::active(s).clone(),
        base: server.base.clone(),
    })
}

pub(super) fn refresh(s: &mut App, tx: &mut Tx) {
    tx.instant();
    let from = owner(s);
    let Source::Live { server, .. } = &*s.source else {
        s.playground_mut().configured.catalog =
            Catalog::Failed("Connect to a qcode server to see its configured models.".to_owned());
        return;
    };
    let server = server.clone();
    if state(s).catalog_owner != from {
        s.playground_mut().clear_configured_selection();
    }
    let state = state_mut(s);
    state.catalog_owner = from;
    state.next_catalog += 1;
    let id = state.next_catalog;
    s.playground_mut().configured.catalog = Catalog::Loading(id);
    let deliver = s.deliverer();
    let started = rune::task::spawn("model-playground-catalog", move || {
        let result = read(&server);
        deliver(Box::new(move |s: &mut App, tx: &mut Tx| {
            apply(s, id, result, tx)
        }));
    });
    if let Err(error) = started {
        apply(s, id, Err(error.to_string()), tx);
    }
}

fn apply(s: &mut App, id: u64, result: Result<Vec<Model>, String>, tx: &mut Tx) {
    if !matches!(s.playground().configured.catalog, Catalog::Loading(current) if current == id) {
        return;
    }
    let result = if state(s).catalog_owner == owner(s) {
        result
    } else {
        Err("The qcode server changed. Refresh the model list.".into())
    };
    s.playground_mut().set_catalog(result);
    tx.instant();
}

pub(in crate::surfaces) fn read(server: &Server) -> Result<Vec<Model>, String> {
    let timeout = Duration::from_secs(15);
    // packages/protocol/src/groups/model.ts defaults to chat unless the model types are explicit.
    let models = server
        .get_within("/api/model?types=chat&types=image&types=decision", timeout)
        .map_err(|error| error.to_string())?;
    let models =
        list(&models).ok_or_else(|| "The qcode server did not return a model list.".to_owned())?;
    let providers = server.get_within("/api/provider", timeout).ok();
    let names = providers.as_ref().and_then(list);
    let models = models
        .iter()
        .filter_map(|entry| {
            if entry["enabled"].as_bool() == Some(false)
                || entry["status"].as_str() == Some("deprecated")
            {
                return None;
            }
            let kind = match entry["type"].as_str().unwrap_or("chat") {
                "chat" => Kind::Chat,
                "image" => Kind::Image,
                "decision" => Kind::Decision,
                _ => return None,
            };
            let id = entry["id"].as_str()?;
            let provider = entry["providerID"].as_str()?;
            let provider_name = names
                .and_then(|entries| entries.iter().find(|p| p["id"].as_str() == Some(provider)))
                .and_then(|p| p["name"].as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(provider);
            let name = entry["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(id);
            Some(Model {
                kind,
                provider: provider.to_owned(),
                provider_name: provider_name.to_owned(),
                id: id.to_owned(),
                name: name.to_owned(),
            })
        })
        .collect();
    Ok(models)
}

fn list(value: &Value) -> Option<&[Value]> {
    value["data"]
        .as_array()
        .or_else(|| value.as_array())
        .map(Vec::as_slice)
}
