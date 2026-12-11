#![windows_subsystem = "windows"]

mod direction;
mod markdown;
mod password_note;
mod private_note;
mod store;
mod structured;
mod ui;

fn main() {
    ui::run();
}
