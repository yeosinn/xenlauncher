#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Some(code) = xen_launcher_lib::handle_elevated_cli() {
        std::process::exit(code);
    }
    xen_launcher_lib::run()
}
