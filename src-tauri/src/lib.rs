pub mod accessories;
mod align;
mod change;
mod choose;
pub mod commands;
pub mod copying;
pub mod cutout;
pub mod display;
pub mod enlarger;
pub mod find;
pub mod items;
pub mod library;
pub mod lids;
mod loading;
pub mod mask;
pub mod models;
pub mod motion;
pub mod photos;
mod portable;
#[cfg(windows)]
mod portable_update;
pub mod problem;
pub mod project;
mod removed;
mod rename;
pub mod sizes;
pub mod templates;
mod update;

use tauri::utils::config::AppDirectoriesOverride;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    portable_update::clean_up();

    let mut context = tauri::generate_context!();
    // Moves everything below `app.path().app_*_dir()` and the webview's data (localStorage)
    if let Some(dir) = portable::data_dir() {
        context.config_mut().app.app_directories_override = Some(AppDirectoriesOverride::Root(dir));
    }

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());

    // In-app updates; phones get theirs from the app store
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    builder
        .manage(commands::Session::default())
        .register_asynchronous_uri_scheme_protocol("pictures", commands::pictures)
        .invoke_handler(tauri::generate_handler![
            update::update_info,
            #[cfg(windows)]
            portable_update::portable_update_problem,
            #[cfg(windows)]
            portable_update::download_portable_update,
            #[cfg(windows)]
            portable_update::install_portable_update,
            commands::enlarger_info,
            commands::install_enlarger,
            commands::finder_info,
            commands::install_finder,
            commands::open_library,
            commands::wallpapers,
            commands::create_wallpaper,
            commands::copy_wallpaper,
            commands::change_wallpaper_size,
            commands::link_wallpaper,
            commands::open_wallpaper,
            commands::close_wallpaper,
            commands::overview,
            commands::import_picture,
            commands::open_picture,
            commands::set_transparent,
            commands::cut,
            commands::suggest_place,
            commands::add_version,
            commands::version_details,
            commands::change_version,
            commands::make_default,
            commands::edit_version,
            commands::recut,
            commands::save_edit,
            commands::save_items,
            commands::compare_pictures,
            commands::try_accessory,
            commands::add_accessory,
            commands::reopen_accessory,
            commands::save_accessories,
            commands::close_comparison,
            commands::save_display,
            commands::photos,
            commands::photo,
            commands::save_photo,
            commands::motion,
            commands::closed_eyes,
            commands::pose_motion,
            commands::find_motion,
            commands::find_all_motion,
            commands::save_motion,
            commands::copy_to_versions,
            commands::take_back_copy,
            commands::remove_version,
            commands::removed,
            commands::restore,
            commands::show_folder,
        ])
        .run(context)
        .expect("error while running tauri application");
}
