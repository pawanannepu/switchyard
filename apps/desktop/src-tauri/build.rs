//! Tauri build script: generates the app context and the command ACL.

#[allow(
    clippy::disallowed_macros,
    reason = "a build script talks to cargo through `cargo:` lines on stdout"
)]
fn main() {
    // Declaring the app's commands turns on ACL checks for them, so the webview
    // can call only what capabilities/default.json grants: the three relay
    // commands, UI logging, the diagnostics bundle (spec 0005), and the small
    // things only the host can do (pick a folder, the menu bar, updates).
    let manifest = tauri_build::AppManifest::new().commands(&[
        "engine_subscribe",
        "engine_send",
        "engine_restart",
        "log_ui",
        "log_set_detailed",
        "diagnostics_take_request",
        "diagnostics_prepare",
        "diagnostics_read",
        "diagnostics_save",
        "diagnostics_reveal",
        "diagnostics_discard",
        "pick_folder",
        "focus_workspace",
        "menu_state",
        "open_external",
        "update_check",
        "update_install",
        "update_restart",
    ]);
    if let Err(err) = tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
    {
        println!("cargo:warning=tauri build script failed: {err:#}");
        std::process::exit(1);
    }
}
