//! Resolve the local service registration shared with QCode CLI.

use super::{cli, current, managed, server_flags, server_from_http, service, shell_env};
use opencode_kit::{client::Server, servers::HttpBase};
use std::{collections::BTreeMap, path::PathBuf};

/// Whether qcode's normal local registration still names the service this window uses.
pub(crate) fn qcode_resume_available(server: &Server) -> bool {
    let (reuse, isolated) = server_flags();
    if !managed() || reuse || isolated {
        return false;
    }
    let env = shell_env::cached_service_env(false);
    if cli::qcode_command(&env, false).is_none() {
        return false;
    }
    let Some(state) = service::state_dir_with(|key| lookup_env(Some(&env), key)) else { return false };
    let file = state.join("opencode").join("service-local.json");
    let Some(registration) = opencode_kit::local_service::read_local_service_from(&[file]) else { return false };
    let registered = server_from_http(&HttpBase { url: registration.base, username: None, password: registration.password });
    current().is_some_and(|current| {
        current.base == server.base && current.auth_header() == server.auth_header()
            && registered.base == server.base && registered.auth_header() == server.auth_header()
    })
}

pub(super) fn lookup_env(env: Option<&BTreeMap<String, String>>, key: &str) -> Option<std::ffi::OsString> {
    let Some(map) = env else { return std::env::var_os(key); };
    map.get(key)
        .or_else(|| {
            if cfg!(windows) {
                map.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
            } else {
                None
            }
        })
        .map(std::ffi::OsString::from)
}

pub(super) fn registration_file(reuse: bool, isolated: bool, env: Option<&BTreeMap<String, String>>) -> Option<PathBuf> {
    let var = |k: &str| lookup_env(env, k);
    if reuse {
        if let Some(custom) = var("OPENCODE_DESKTOP_REUSE_SERVICE_FILE").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(custom));
        }
        return service::state_dir_with(var).map(|d| d.join("opencode").join("service.json"));
    }
    let state = if isolated { crate::dirs::data()? } else { service::state_dir_with(var)? };
    let local = env.is_some_and(|e| cli::qcode_command(e, isolated).is_some()) || cli::packaged() || var("OPENCODE_DESKTOP_SERVER_CHANNEL").is_some_and(|v| v == "local");
    let name = if local { "service-local.json" } else { "service.json" };
    Some(state.join("opencode").join(name))
}

fn registration() -> Option<opencode_kit::local_service::LocalService> {
    let (reuse, isolated) = server_flags();
    let env = shell_env::cached_service_env(isolated);
    let path = registration_file(reuse, isolated, Some(&env))?;
    opencode_kit::local_service::read_local_service_from(&[path])
}

pub(crate) fn registered_server() -> Option<Server> {
    let registration = registration()?;
    Some(server_from_http(&HttpBase { url: registration.base, username: None, password: registration.password }))
}

pub(crate) fn discover(default: &Server, registered_up: Option<bool>) -> (Server, Option<bool>) {
    opencode_kit::local_service::discover_local_reach_from(default, registration(), registered_up)
}

