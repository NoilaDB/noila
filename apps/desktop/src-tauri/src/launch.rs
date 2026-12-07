//! Handing a folder or a web link to the operating system (ADR-0012, ADR-0015).
//!
//! Windows starts `explorer.exe`, which opens a folder in File Explorer and a web link in the default browser.
//! Linux and macOS use the `open` crate: `xdg-open` and similar launchers, `/usr/bin/open`.

#[cfg(windows)]
use std::ffi::OsStr;
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::process::Command;

/// Starts `%SystemRoot%\explorer.exe` with `argument`, which the caller has already quoted. The full path, so that
/// no other `explorer.exe` on the search path is started. explorer.exe hands the request to the running File
/// Explorer and exits; its exit code is not meaningful (it is 1 on success), so it is only collected, on another
/// thread.
#[cfg(windows)]
pub fn explorer(argument: &OsStr) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;

    let explorer = std::env::var_os("SystemRoot").map_or_else(
        || PathBuf::from("explorer.exe"),
        |root| PathBuf::from(root).join("explorer.exe"),
    );
    let mut child = Command::new(explorer).raw_arg(argument).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Opens `target`, a folder or a web link, with the desktop's launcher.
#[cfg(not(windows))]
pub fn with_desktop(target: impl AsRef<std::ffi::OsStr>) -> std::io::Result<()> {
    open::that_detached(target)
}
