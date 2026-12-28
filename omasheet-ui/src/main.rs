// Copyright (c) 2026 Stephen Roe

//! Omasheet: the `omasheet` command, and the interactive grid for `.omx`
//! files that it opens when it is given no command.
//!
//! The windows are Qt Quick (`qml/Main.qml`, opened by `qml/App.qml`);
//! everything they show and every edit goes through the one `File` object
//! in `file.rs`, which wraps the engine's editable
//! [`Document`](omasheet_engine::Document).

// A Qt invokable takes its arguments one by one, and the paste of a reference
// takes eight; the bridge's own code will not take an attribute for it.
#![allow(clippy::too_many_arguments)]
// The linker's own notes (a duplicate rpath, a large unwind table) come from
// Qt and the build setup, and there is nothing in this crate to fix.
#![allow(linker_messages)]
// A GUI program on Windows, which starts no console window; `winconsole` joins
// the terminal it was run from, for the command.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod clip;
mod file;
mod icon;
mod json;
mod pdf;
mod theme;
mod winconsole;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};
use std::process::ExitCode;

fn main() -> ExitCode {
    winconsole::attach();
    // The app reads the file to open from the command line itself.
    omasheet_cli::main(|_file| app())
}

/// Open the app. Qt is not started for anything else.
fn app() -> ExitCode {
    // Same look as the other Omarchy apps, unless the user chose a style.
    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none() {
        // SAFETY: nothing else is running yet.
        unsafe { std::env::set_var("QT_QUICK_CONTROLS_STYLE", "Material") };
    }

    // Before the app is made: Qt registers with the desktop portal under
    // this name as it starts, and the portal takes only the first name.
    QGuiApplication::set_desktop_file_name(&QString::from("omasheet"));

    let mut app = QGuiApplication::new();
    if let Some(mut app) = app.as_mut() {
        app.as_mut()
            .set_application_name(&QString::from("omasheet"));
        icon::set();
        app.as_mut().set_organization_name(&QString::from("Omacom"));
        app.as_mut()
            .set_organization_domain(&QString::from("omacom.io"));
    }

    // One app to a user: a launch while it runs gives it the file and ends.
    if icon::hand_over(&std::env::args().nth(1).unwrap_or_default()) {
        return ExitCode::SUCCESS;
    }

    // An install that wrote its own launcher entry, as OmaStore does, has
    // not told the desktop that .omx files open here: do it now.
    omasheet_cli::filetypes::ensure();

    let mut engine = QQmlApplicationEngine::new();
    if let Some(mut engine) = engine.as_mut() {
        engine
            .as_mut()
            .load(&QUrl::from("qrc:/qt/qml/io/omacom/omasheet/qml/App.qml"));
        icon::forward_open(engine.as_mut());
        icon::listen_for_launches(engine);
    }
    match app.as_mut() {
        Some(app) => {
            let code = app.exec();
            file::remove_pages();
            std::process::exit(code)
        }
        None => ExitCode::FAILURE,
    }
}
