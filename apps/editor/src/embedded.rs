//! Main-thread bridge for qcode Desktop. The host owns NSApplication and its run loop.
use super::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::OnceCell,
    ffi::{CStr, c_char, c_void},
};

thread_local! {
    static SWITCH: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((1.0, 0.0)) };
    static APP: OnceCell<gpui::ApplicationHandle> = const { OnceCell::new() };
}
static EMBEDDED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

unsafe extern "C" {
    fn qcode_mount(view: *mut c_void, reduced: bool) -> bool;
    fn qcode_hide();
}

pub fn switch_metrics() -> (f32, f32) {
    SWITCH.get()
}

pub fn active() -> bool {
    EMBEDDED.get().is_some()
}

pub fn hide() {
    // SAFETY: Workbench actions run on the main thread.
    unsafe { qcode_hide() };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn qcode_editor_show(request: *const c_char) -> i32 {
    match std::panic::catch_unwind(|| {
        // SAFETY: Desktop supplies a live, NUL-terminated JSON string for this call.
        let bytes = unsafe { CStr::from_ptr(request) }.to_bytes();
        show(serde_json::from_slice(bytes)?)
    }) {
        Ok(Ok(())) => 0,
        Ok(Err(err)) => {
            eprintln!("qcode Editor: {err:#}");
            1
        }
        Err(_) => 2,
    }
}

fn show(request: serde_json::Value) -> anyhow::Result<()> {
    let resources = PathBuf::from(
        request["resources"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("Missing resources"))?,
    );
    let folder = request["folder"].as_str().map(PathBuf::from);
    let home = home_dir().ok_or_else(|| anyhow::anyhow!("Missing home directory"))?;
    let data = home.join("Library/Application Support/qcode-editor");
    desktop_profile::desktop(&data, &request["palette"])?;
    SWITCH.set((
        request["zoom"].as_f64().unwrap_or(1.0) as f32,
        request["caption"].as_f64().unwrap_or(0.0) as f32,
    ));
    let view = APP.with(|cell| -> anyhow::Result<_> {
        if cell.get().is_none() {
            let _ = EMBEDDED.set(());
            let _ = cell.set(start(&resources, &data, &home)?);
        }
        cell.get().unwrap().update(|cx| -> anyhow::Result<_> {
            let existing = match &folder {
                Some(path) => workbench::host::window_on(path, None, cx),
                None => cx
                    .windows()
                    .into_iter()
                    .find_map(|w| w.downcast::<Workbench>()),
            };
            let handle = match existing {
                Some(handle) => handle,
                None => open_window(
                    WindowRequest {
                        workspace: folder.map(Workspace::folder),
                        ..Default::default()
                    },
                    cx,
                )?,
            };
            handle.update(cx, |_, window, _| {
                window.refresh();
                let RawWindowHandle::AppKit(handle) = window
                    .window_handle()
                    .map_err(|_| anyhow::anyhow!("Missing native view"))?
                    .as_raw()
                else {
                    anyhow::bail!("Missing AppKit view");
                };
                Ok(handle.ns_view.as_ptr())
            })?
        })
    })?;
    // SAFETY: GPUI retains the view until AppKit takes ownership. Mount outside
    // the app update because resizing the view can immediately reenter GPUI.
    anyhow::ensure!(
        unsafe { qcode_mount(view, request["reduced"] == true) },
        "No active Desktop window"
    );
    Ok(())
}

fn start(resources: &Path, data: &Path, home: &Path) -> anyhow::Result<gpui::ApplicationHandle> {
    let app_root = resources.join("app");
    product::load(&app_root, true);
    if product::is_stable() {
        config::registry::use_stable_quality();
    }
    encoding_guess::set_app_root(&app_root);
    languages::set_app_root(&app_root);
    let _ = exthost::EMBEDDED_BUN.set(resources.join("bun"));
    let user_data = data.join("user-data");
    let _ = workbench::command_line::USER_DATA.set(user_data.clone());
    zed_extensions::set_cache_directory(user_data.join("CachedData/zed-extensions"));
    treesitter::set_module_cache_directory(user_data.join("CachedData/tree-sitter"));
    let locale = nls::user_locale(None, &output::log_levels::argv_file(home));
    let resolved = exthost::language_packs::resolve_nls(&user_data, &locale);
    nls::init(&resolved);
    exthost::language_packs::set_nls(&user_data, resolved);
    let builtins = scan_system_extensions(&app_root)?;
    let user_extensions_folder = data.join("extensions");
    std::fs::create_dir_all(&user_extensions_folder)?;
    let shared_storage = Arc::new(Mutex::new(open_shared_storage(Some(
        data.join("shared-data"),
    ))?));
    let app = AppState {
        args: vec!["qcode-editor".into()],
        runtime: Runtime::Bun,
        user_data,
        app_root,
        builtins,
        user_extensions_folder,
        shared_storage,
    };
    Ok(application().run_embedded(move |cx| {
        let _ = cx.text_system().add_fonts(vec![std::borrow::Cow::Borrowed(
            include_bytes!("InterVariable.ttf").as_slice(),
        )]);
        cx.set_global(user_data_profile::UserDataProfilesService::load(
            &app.user_data,
            &app.user_extensions_folder,
        ));
        cx.set_global(app);
    }))
}

// Flush pending text backups if Desktop quits during the editor's debounce interval.
#[unsafe(no_mangle)]
pub extern "C" fn qcode_backup() {
    let _ = std::panic::catch_unwind(|| {
        let _ = APP.try_with(|cell| {
            if let Some(app) = cell.get() {
                app.update(|cx| {
                    for handle in cx
                        .windows()
                        .into_iter()
                        .filter_map(|w| w.downcast::<Workbench>())
                    {
                        let _ = handle.update(cx, |wb, _, _| wb.backup_before_shutdown());
                    }
                });
            }
        });
    });
}
