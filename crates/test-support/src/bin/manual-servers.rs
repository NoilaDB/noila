//! `pnpm manual:servers`: starts the test servers of the manual test script (`docs/manual-tests/v0.2.md`,
//! ADR-0027), prints how to connect to them, and keeps them until `quit` or Ctrl+C, which removes them. Commands in
//! between help with the script's steps: `clients`, `kill`, `aborted`, `hostkey`, `pause` and `resume`.
//!
//! The containers are labeled `noila-test`; if this program is killed before it removes them, remove them with the
//! command in the script.
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line tool for the maintainer: its output is what it is for"
)]

use std::io::Write as _;
use std::process::ExitCode;

use noila_test_support::{HarnessError, ManualServers, manual_dir};

const HELP: &str = "Commands:
  clients   Noila's connections on each server
  kill      end every connection on every server, as a server restart would
  aborted   each server's count of connections that were dropped without closing
  hostkey   give the SSH server new host keys
  pause     freeze the SSH server, so its tunnels stop answering without closing
  resume    let the SSH server run again
  quit      remove the servers and the files (Ctrl+C does the same)";

#[tokio::main]
async fn main() -> ExitCode {
    println!(
        "Starting MySQL 8.0, MySQL 8.4, MariaDB 10.11, MariaDB 11.8 and an SSH server in Docker."
    );
    println!("The first run downloads the images, which takes a few minutes.");
    let servers = match ManualServers::start(manual_dir()).await {
        Ok(servers) => servers,
        Err(error) => {
            eprintln!("The servers did not start: {error}");
            return ExitCode::FAILURE;
        }
    };
    match servers.report().await {
        Ok(report) => println!("\n{report}\n\n{HELP}\n"),
        Err(error) => eprintln!("The connection details could not be read: {error}"),
    }

    // A thread of its own reads the commands: a read of standard input cannot be cancelled, and tokio's would keep
    // the program from ending after Ctrl+C until Enter is pressed. The thread ends with the program.
    let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            let Ok(line) = line else { break };
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    loop {
        print!("> ");
        // The prompt is only a convenience; a failed flush leaves the commands working.
        let _ = std::io::stdout().flush();
        let line = tokio::select! {
            line = commands.recv() => line,
            _ = tokio::signal::ctrl_c() => None,
        };
        let Some(line) = line else { break };
        // A pipe from PowerShell starts with a byte order mark.
        let command = line.trim().trim_start_matches('\u{feff}').to_lowercase();
        match command.as_str() {
            "" => {}
            "quit" | "exit" => break,
            other => {
                if let Err(error) = run(&servers, other).await {
                    eprintln!("{other} failed: {error}");
                }
            }
        }
    }

    println!("\nRemoving the servers and the files.");
    match servers.stop().await {
        Ok(()) => {
            println!("Removed.");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Not everything was removed: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(servers: &ManualServers, command: &str) -> Result<(), HarnessError> {
    match command {
        "clients" => {
            for (image, ids) in servers.clients().await? {
                println!("  {:<16} {} connection(s)", image.to_string(), ids.len());
            }
        }
        "kill" => {
            for (image, count) in servers.kill_clients().await? {
                println!("  {:<16} ended {count} connection(s)", image.to_string());
            }
        }
        "aborted" => {
            for (image, count) in servers.aborted_clients().await? {
                println!("  {:<16} Aborted_clients = {count}", image.to_string());
            }
        }
        "hostkey" => {
            println!("  The SSH server has new host keys:");
            for (key_type, fingerprint) in servers.replace_host_keys().await? {
                println!("    {key_type:<8} {fingerprint}");
            }
        }
        "pause" => {
            servers.pause_ssh().await?;
            println!("  The SSH server is frozen. Type resume to let it run again.");
        }
        "resume" => {
            servers.resume_ssh().await?;
            println!("  The SSH server runs again.");
        }
        _ => println!("{HELP}"),
    }
    Ok(())
}
