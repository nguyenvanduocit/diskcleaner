//! Drive the running app: `GUI_DEVTOOLS=1` on the app, then `cargo run --example ctl -- 'click Projects' hangs`.
//! `help` lists the commands. No mouse, no screen-recording permission.

fn main() {
    let lines: Vec<String> = std::env::args().skip(1).collect();
    let Some(socket) = gui::devtools::listening().into_iter().next() else {
        eprintln!("no app is listening; start it with GUI_DEVTOOLS=1");
        std::process::exit(2);
    };
    match gui::devtools::request(&socket, &lines) {
        Ok(answer) => print!("{answer}"),
        Err(e) => {
            eprintln!("{}: {e}", socket.display());
            std::process::exit(1);
        }
    }
}
