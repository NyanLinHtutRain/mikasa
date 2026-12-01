fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "list_actions",
        "run_action",
        "clean_clipboard",
        "paste_support",
        "preview_clean",
        "inspect_files",
        "list_operations",
        "list_families",
        "take_startup_files",
        "float_preview",
        "start_job",
        "cancel_job",
        "list_jobs",
        "answer_password",
        "continue_job",
        "preview_image",
        "pdf_page_count",
        "pdf_thumbnail",
        "preview_media",
        "media_waveform",
        "get_settings",
        "set_settings",
        "about_info",
        "engine_availability",
        "list_fonts",
        "open_path",
        "reveal_path",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to run the Tauri build script");
}
