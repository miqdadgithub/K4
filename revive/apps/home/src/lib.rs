//! The Revive home shell: the five home tabs and the screen/refresh plumbing, shared by
//! the `home` binary and the host-only `revive-preview` tool.
pub mod agenda;
pub mod blueprint;
pub mod books;
pub mod calendar;
pub mod covers;
pub mod editor;
pub mod event_choices;
pub mod event_editor;
pub mod menu;
pub mod settings_app;
pub mod sheet;
mod settings_rows;
pub mod shell;
pub mod sleep;
pub mod tasks;
pub mod today;
pub mod weather_task;
pub mod wifi_page;
