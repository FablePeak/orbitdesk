//! The `orbitdesk` program; everything is in the library (`lib.rs`).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> anyhow::Result<()> {
    orbitdesk_desktop::run()
}
