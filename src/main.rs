#![cfg_attr(all(windows, not(feature = "driver")), windows_subsystem = "windows")]

mod ui;
fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--session-hook") {
        use grove::sessions::Tool;
        let tool = match args.next().as_deref() {
            Some("claude") => Tool::Claude,
            Some("gemini") => Tool::Gemini,
            _ => return,
        };
        // Never block a client from starting a session when its local Grove cache is unavailable.
        let _ = grove::hooks::record(&grove::config::data_dir(), tool, std::io::stdin().lock());
        println!("{{}}");
        return;
    }
    ui::run()
}
