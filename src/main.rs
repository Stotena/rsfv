#![cfg_attr(windows, windows_subsystem = "windows")]

mod ui;

fn main() {
    let initial = std::env::args()
        .skip(1)
        .find(|argument| !argument.starts_with("--"))
        .map(std::path::PathBuf::from);

    ui::run(initial);
}
