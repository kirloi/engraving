//! Engraving: one window, and the fonts of this computer behind it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod drop;
mod making;
mod state;
mod updates;
mod watch;

use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

fn main() {
    // Opened by itself as an administrator, for fonts installed for everyone. No window.
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|a| a == "--fonts") {
        let done = args.get(2).is_some_and(|file| engraving_kit::take::work(file.as_ref()).is_ok());
        std::process::exit(if done { 0 } else { 1 });
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("font", |context, request, responder| {
            let app = context.app_handle().clone();
            let path = request.uri().path().to_string();
            tauri::async_runtime::spawn_blocking(move || responder.respond(commands::serve(&app, &path)));
        })
        .setup(|app| {
            let app = app.handle();
            app.manage(state::Shared::open(app)?);
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Engraving")
                .inner_size(1280.0, 820.0)
                .min_inner_size(860.0, 560.0)
                .build()?;
            watch::start(app);
            updates::watch(app);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(event) = event {
                drop::happened(window.app_handle(), event);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::everything,
            commands::status,
            commands::add_folder,
            commands::add_files,
            drop::dropped_fonts,
            drop::dropped_icons,
            drop::try_drop,
            making::google_list,
            making::google_get,
            making::icons_choose,
            making::icons_rename,
            making::icons_weights,
            making::icon_rename,
            making::icon_remove,
            making::icons_forget,
            making::icons_make,
            making::icons_reveal,
            commands::forget_folder,
            commands::set_auto,
            commands::read_again,
            commands::turn,
            commands::star,
            commands::new_collection,
            commands::rename_collection,
            commands::forget_collection,
            commands::put_in,
            commands::set_kinds,
            commands::facts,
            commands::reveal,
            commands::open_copies,
            commands::open_link,
            commands::installed,
            commands::take,
            commands::put_back,
            commands::set,
            commands::check_updates,
            commands::update_now,
        ])
        .build(tauri::generate_context!())
        .expect("Engraving couldn't start")
        .run(|app, event| {
            if matches!(event, RunEvent::Exit) {
                updates::finish(app);
            }
        });
}
