//! The log file (MASTER.md §7.10, ADR-0012).
//!
//! Rust code logs with the `tracing` macros. No `tracing` subscriber is installed, so tracing's `log` feature
//! hands each event to the `log` crate. Its global logger comes from `tauri-plugin-log`: [`format_line`]
//! formats each line and removes secrets with [`redact`], and the plugin writes the line to a size-rotated
//! file in the OS log folder.

#[cfg(any(windows, test))]
use std::ffi::OsString;
use std::fmt;
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::process::Command;

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_log::fern::FormatCallback;
use tauri_plugin_log::log::{LevelFilter, Record};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};
use time::OffsetDateTime;
use time::macros::format_description;

use crate::error::CommandError;
use crate::redact::redact;

/// The active log file is `noila.log`; rotated files are `noila_<UTC date and time>.log`.
pub const LOG_FILE_NAME: &str = "noila";

/// The log file is rotated before a line would make it larger than this: 5 MB.
pub const MAX_FILE_SIZE: u128 = 5 * 1024 * 1024;

/// Rotated files kept next to the active one, so that at most five log files exist. Older ones are deleted.
pub const ROTATED_FILES_KEPT: usize = 4;

/// Debug builds also write debug events, release builds info and above. SQL text is logged only at debug
/// level (MASTER.md §7.10).
const LEVEL: LevelFilter = if cfg!(debug_assertions) {
    LevelFilter::Debug
} else {
    LevelFilter::Info
};

/// The log plugin configured for Noila, writing to `targets`.
pub fn builder(targets: impl IntoIterator<Item = TargetKind>) -> tauri_plugin_log::Builder {
    tauri_plugin_log::Builder::new()
        .targets(targets.into_iter().map(Target::new))
        .max_file_size(MAX_FILE_SIZE)
        .rotation_strategy(RotationStrategy::KeepSome(ROTATED_FILES_KEPT))
        .level(LEVEL)
        // Keep this last: the plugin's `timezone_strategy` and `with_colors` replace the formatter.
        .format(format_line)
}

/// Formats one line, `<UTC time> <level> <target>: <message>`, and removes the secrets in it.
pub fn format_line(out: FormatCallback, message: &fmt::Arguments, record: &Record) {
    let time = OffsetDateTime::now_utc()
        .format(format_description!(
            "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z"
        ))
        .unwrap_or_else(|_| String::from("(unknown time)"));
    let line = format!(
        "{time} {:<5} {}: {message}",
        record.level(),
        record.target()
    );
    out.finish(format_args!("{}", redact(&line)));
}

/// Installs the logger: the log file in the OS log folder, and standard output in debug builds. The app can
/// run without a log file, so a failure is reported on standard error and start-up continues.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    let mut targets = vec![TargetKind::LogDir {
        file_name: Some(LOG_FILE_NAME.to_owned()),
    }];
    if cfg!(debug_assertions) {
        targets.push(TargetKind::Stdout);
    }
    // `split` returns the plugin's `log` command for the webview too. It is not registered: the UI does not
    // log yet, so the webview gets no logging command (ADR-0012).
    let result = builder(targets)
        .split(app)
        .map_err(|error| error.to_string())
        .and_then(|(_plugin, max_level, logger)| {
            tauri_plugin_log::attach_logger(max_level, logger).map_err(|error| error.to_string())
        });
    if let Err(error) = result {
        report_without_log(&format!("Noila could not set up its log file: {error}"));
    }
}

#[expect(
    clippy::print_stderr,
    reason = "the log file could not be set up, so standard error is the only place left for the message"
)]
fn report_without_log(message: &str) {
    eprintln!("{}", redact(message));
}

/// Opens the log folder in the file manager, creating it first if needed. Called from the help menu in the
/// status bar. Synchronous, so it runs on the main thread; it only starts a process, which is quick.
#[tauri::command]
#[cfg_attr(feature = "ipc-specta", specta::specta)]
pub fn open_log_folder(app: AppHandle) -> Result<(), CommandError> {
    open_folder(&app).map_err(|error| {
        tracing::error!("could not open the log folder: {error}");
        CommandError::new(
            "LOG_FOLDER_OPEN_FAILED",
            "The log folder could not be opened.",
        )
        .with_detail(redact(&error.to_string()))
    })
}

fn open_folder(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let dir = app.path().app_log_dir()?;
    std::fs::create_dir_all(&dir)?;
    tracing::info!("opening the log folder {}", dir.display());
    show_in_file_manager(&dir)?;
    Ok(())
}

/// Opens `dir` in File Explorer by starting `explorer.exe` with the folder (ADR-0012). The `open` crate's
/// Windows Shell call reported success without opening a window on the maintainer's machine (KI-11).
#[cfg(windows)]
fn show_in_file_manager(dir: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;

    // The full path, so that no other `explorer.exe` on the search path is started.
    let explorer = std::env::var_os("SystemRoot").map_or_else(
        || PathBuf::from("explorer.exe"),
        |root| PathBuf::from(root).join("explorer.exe"),
    );
    let mut child = Command::new(explorer)
        .raw_arg(explorer_argument(dir))
        .spawn()?;
    // explorer.exe hands the folder to the running File Explorer and exits. Its exit code is not meaningful
    // (it is 1 on success), so it is only collected, on another thread.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Opens `dir` with the desktop's launcher: `xdg-open` and similar on Linux, `/usr/bin/open` on macOS.
#[cfg(not(windows))]
fn show_in_file_manager(dir: &Path) -> std::io::Result<()> {
    open::that_detached(dir)
}

/// The folder as one argument for `explorer.exe`: in double quotes, so that spaces and commas in the path are
/// not read as separators, and without a trailing separator, which would escape the closing quote. Windows
/// paths cannot contain `"`.
#[cfg(any(windows, test))]
fn explorer_argument(dir: &Path) -> OsString {
    let mut argument = OsString::from("\"");
    argument.push(dir.components().as_path().as_os_str());
    argument.push("\"");
    argument
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use tauri_plugin_log::TargetKind;
    use tauri_plugin_log::log::{Level, Log, Record};

    use super::{LOG_FILE_NAME, ROTATED_FILES_KEPT, builder, explorer_argument};

    /// Builds Noila's logger, writing to a log file in `dir`, with the mock runtime.
    fn file_logger(
        dir: &Path,
        max_file_size: Option<u128>,
    ) -> (tauri_plugin_log::log::LevelFilter, Box<dyn Log>) {
        let app = tauri::test::mock_app();
        let mut builder = builder([TargetKind::Folder {
            path: dir.to_owned(),
            file_name: Some(LOG_FILE_NAME.to_owned()),
        }]);
        if let Some(size) = max_file_size {
            builder = builder.max_file_size(size);
        }
        let (_plugin, max_level, logger) = builder.split(app.handle()).unwrap();
        (max_level, logger)
    }

    /// The acceptance test of T1.5: secrets logged with the `tracing` macros, as the app does, do not reach
    /// the log file. This is the only test that installs the global logger.
    #[test]
    fn a_secret_logged_through_tracing_is_redacted_in_the_log_file() {
        let dir = tempfile::tempdir().unwrap();
        let (max_level, logger) = file_logger(dir.path(), None);
        tauri_plugin_log::attach_logger(max_level, logger).unwrap();

        tracing::warn!(password = "hunter2-field", "signing in as {}", "alice");
        tracing::error!(
            "could not connect to postgres://alice:hunter2-url@db.example.com:5432/app"
        );
        tracing::info!("AI provider key {}", "sk-ant-api03-hunter2hunter2hunter2");
        tracing::debug!("ran CREATE ROLE app LOGIN PASSWORD 'hunter2-sql'");
        tauri_plugin_log::log::logger().flush();

        let text = fs::read_to_string(dir.path().join("noila.log")).unwrap();
        assert!(
            !text.contains("hunter2"),
            "a secret reached the log file:\n{text}"
        );
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        let expected = [
            "WARN  noila::logging::tests: signing in as alice password=[REDACTED]",
            "ERROR noila::logging::tests: could not connect to postgres://alice:[REDACTED]@db.example.com:5432/app",
            "INFO  noila::logging::tests: AI provider key [REDACTED]",
            "DEBUG noila::logging::tests: ran CREATE ROLE app LOGIN PASSWORD [REDACTED]",
        ];
        for (line, expected) in lines.iter().zip(expected) {
            // `2026-12-04T10:15:30.123Z ` comes first.
            let (time, rest) = line.split_once(' ').unwrap();
            assert_eq!(time.len(), 24, "{line}");
            assert!(time.ends_with('Z'), "{line}");
            assert_eq!(rest, expected);
        }
    }

    #[test]
    fn the_log_file_rotates_and_at_most_five_files_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        // A small size instead of 5 MB, so that a few lines rotate the file.
        let (_max_level, logger) = file_logger(dir.path(), Some(200));
        for i in 0..40 {
            logger.log(
                &Record::builder()
                    .level(Level::Info)
                    .target("noila")
                    .args(format_args!("line {i} token=hunter2"))
                    .build(),
            );
        }
        logger.flush();

        let mut names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), ROTATED_FILES_KEPT + 1, "{names:?}");
        assert!(names.contains(&"noila.log".to_owned()), "{names:?}");
        for name in &names {
            assert!(
                name.starts_with("noila") && name.ends_with(".log"),
                "{name}"
            );
            let text = fs::read_to_string(dir.path().join(name)).unwrap();
            assert!(!text.contains("hunter2"), "{name}:\n{text}");
            assert!(text.contains("token=[REDACTED]"), "{name}:\n{text}");
        }
        // The newest lines are in the active file.
        let active = fs::read_to_string(dir.path().join("noila.log")).unwrap();
        assert!(active.contains("line 39 "), "{active}");
    }

    #[test]
    fn explorer_gets_the_folder_as_one_quoted_argument() {
        assert_eq!(
            explorer_argument(Path::new(
                r"C:\Users\Ann Lee, Jr\AppData\Local\dev.noiladb.noila\logs"
            )),
            r#""C:\Users\Ann Lee, Jr\AppData\Local\dev.noiladb.noila\logs""#
        );
    }

    #[cfg(windows)]
    #[test]
    fn explorer_argument_has_no_trailing_separator() {
        assert_eq!(
            explorer_argument(Path::new(r"C:\Users\ann\logs\")),
            r#""C:\Users\ann\logs""#
        );
    }
}
