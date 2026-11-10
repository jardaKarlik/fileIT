// src-tauri/src/main.rs
//
// FileIT desktop application entry point.
// The #![windows_subsystem = "windows"] attribute prevents a console window
// from appearing on Windows when the app is launched.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|a| a == "--pdf-ocr-helper") {
        fileit_lib::run_pdf_ocr_helper();
    }
    fileit_lib::run();
}
