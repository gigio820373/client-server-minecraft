//! Stand-in for a Minecraft server: line-based console, `stop` command.
//!
//! `--ignore-stop` simulates a hung server; `--child` also starts a long-lived
//! subprocess, as some launch scripts do.

use std::io::{BufRead, Write};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|a| a == name);

    if flag("--sleep") {
        std::thread::sleep(std::time::Duration::from_secs(120));
        return;
    }
    let out = std::io::stdout();
    let say = |line: String| {
        let mut out = out.lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    };
    if flag("--child") {
        // Never waited on by design: the supervisor must clean it up.
        #[allow(clippy::zombie_processes)]
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--sleep")
            .spawn()
            .expect("spawning the grandchild");
        say(format!("child {}", child.id()));
    }
    say("Done (fake server)".into());
    for line in std::io::stdin().lock().lines() {
        match line.as_deref() {
            Ok("stop") if !flag("--ignore-stop") => {
                say("Saving the world".into());
                return;
            }
            Ok("crash") => std::process::exit(3),
            Ok("save-all flush") => say("[10:00:00] [Server thread/INFO]: Saved the game".into()),
            // What the game answers; "hard" is taken as a server that does nothing.
            Ok("difficulty normal") => {
                say("[10:00:00] [Server thread/INFO]: The difficulty has been set to Normal".into());
            }
            Ok("whitelist on") => {
                say("[10:00:00] [Server thread/INFO]: <Eve> Whitelist is now turned off".into());
                say("[10:00:00] [Server thread/INFO]: Whitelist is now turned on".into());
            }
            Ok(text) => say(format!("echo: {text}")),
            Err(_) => break,
        }
    }
    // Like a real server, a closed console does not stop the game loop.
    std::thread::sleep(std::time::Duration::from_secs(120));
}
