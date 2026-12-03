#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    databuntu_lib::apply_gpu_workarounds();
    databuntu_lib::run();
}
