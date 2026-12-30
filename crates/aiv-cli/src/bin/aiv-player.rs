#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
fn main() {
    if let Err(e) = aiv_cli::play(std::env::args_os().nth(1).map(Into::into), false) {
        eprintln!("{e:#}");
        let _ = sdl2::messagebox::show_simple_message_box(
            sdl2::messagebox::MessageBoxFlag::ERROR,
            "Omega AIV",
            &format!("{e:#}"),
            None,
        );
        std::process::exit(1);
    }
}
