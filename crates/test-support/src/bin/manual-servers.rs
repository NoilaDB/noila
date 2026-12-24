//! `pnpm manual:servers`: starts the test servers of the manual test script (`docs/manual-tests/`,
//! ADR-0027), prints how to connect to them, and keeps them until `quit` or Ctrl+C, which removes them. Commands in
//! between help with the script's steps: `password`, `people`, `change`, `clients`, `kill`, `aborted`, `hostkey`,
//! `pause` and `resume`.
//!
//! The containers are labeled `noila-test`; if this program is killed before it removes them, remove them with the
//! command in the script.
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line tool for the maintainer: its output is what it is for"
)]

use std::io::Write as _;
use std::process::{Command, ExitCode, Stdio};

use noila_test_support::{HarnessError, ManualServers, manual_dir};

/// The row of `noila_manual.people` that `change` changes.
const CHANGED_PERSON: u32 = 3;

const HELP: &str = "Commands:
  password  put the root password of MySQL 8.4 on the clipboard (Windows only)
  people    the rows of noila_manual.people on MySQL 8.4, as another connection sees them
  change    add 1 to the balance of person 3 there, as another user would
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

/// Puts `text` on the clipboard with Windows' own `clip`, which reads it from standard input, so that it is in no
/// command line.
fn copy(text: &str) -> Result<(), HarnessError> {
    if !cfg!(windows) {
        return Err(HarnessError::InvalidArgument(
            "only on Windows; copy it from the list above".to_owned(),
        ));
    }
    let mut clip = Command::new("clip.exe").stdin(Stdio::piped()).spawn()?;
    if let Some(mut input) = clip.stdin.take() {
        input.write_all(text.as_bytes())?;
    }
    let status = clip.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(HarnessError::InvalidArgument(format!(
            "clip.exe ended with {status}"
        )))
    }
}

async fn run(servers: &ManualServers, command: &str) -> Result<(), HarnessError> {
    match command {
        "password" => {
            copy(servers.main_password()?.expose())?;
            println!("  The root password of MySQL 8.4 is on the clipboard.");
        }
        "people" => {
            for line in servers.people().await?.lines() {
                println!("  {line}");
            }
        }
        "change" => {
            servers.change_person(CHANGED_PERSON).await?;
            println!("  Added 1 to the balance of person {CHANGED_PERSON}.");
        }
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
