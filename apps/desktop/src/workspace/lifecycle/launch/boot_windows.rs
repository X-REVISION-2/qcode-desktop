/// `opencode-desktop --warm-gpu`: what the setup runs once after an install, in a process nobody
/// waits for (`apps/installer` `first_start`). It makes the GPU device and Rune's pipelines
/// with no window (`rune::warm_gpu_cache`) and exits. Direct3D keeps what that leaves (its
/// shader-cache databases, made with 184 flushed commits inside `D3D12CreateDevice`, and the
/// driver's compiled pipelines) per user and per exe path, so the person's first launch takes its
/// window over to the GPU about 0.1 s after its first frame, as a later launch does, not after
/// 1 to 2.5 s with three or four threads busy beside their first keys. An update at the same path
/// keeps the cache. Nothing else of the app starts: no storage, no instance claim, no server.
#[cfg(windows)]
pub fn warm_gpu_if_asked() {
    if std::env::args().nth(1).as_deref() != Some("--warm-gpu") {
        return;
    }
    let code = match rune::warm_gpu_cache() {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("opencode-rune: the GPU's cache was not made: {why}");
            1
        }
    };
    std::process::exit(code);
}
/// Windows: the app does not keep its own install folder as its working folder.
///
/// A process holds its working folder open, and so does every child that inherits it (the
/// server, the browser engine, a shell). Started with the install folder as the working folder
/// (a double-click on the exe of an unpacked build; a script), the app and the children that
/// outlive it kept that folder from being renamed, which is how an update swaps it: the update's
/// helper was refused (`ERROR_SHARING_VIOLATION`) for as long as one of them lived, 0.30, 0.55
/// and 4.55 s from the old app's exit to the swap for holds of 0.12, 0.3 and 4.3 s, and never
/// when the child stayed (the update then fails after its last try). The Start menu shortcut
/// starts the app in the home folder; here any start from inside the install folder goes there.
#[cfg(windows)]
pub fn leave_install_folder() {
    let (Ok(cwd), Ok(exe)) = (std::env::current_dir(), std::env::current_exe()) else { return };
    let Some(root) = exe.parent() else { return };
    let inside = |path: &std::path::Path| path.to_string_lossy().to_lowercase().starts_with(&root.to_string_lossy().to_lowercase());
    if !inside(&cwd) {
        return;
    }
    if let Some(home) = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).filter(|home| home.is_dir() && !inside(home)) {
        std::env::set_current_dir(home).ok();
    }
}
