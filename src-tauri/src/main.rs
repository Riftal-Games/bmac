// Stops an extra console window opening on Windows release builds; harmless on macOS.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    bmac_app_lib::run()
}
