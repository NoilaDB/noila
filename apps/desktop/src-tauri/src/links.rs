//! Web links from the UI, such as those in release notes, open in the system browser (MASTER.md §7.6,
//! ADR-0015). The webview cannot navigate away or open windows itself; it asks this command, which accepts only
//! `https` links.

use url::Url;

use crate::error::CommandError;
use crate::redact::redact;

/// Opens `url` in the system browser. Called when a link in rendered Markdown is clicked, and by "Release notes"
/// in the help menu.
#[tauri::command]
#[specta::specta]
pub fn open_external_link(url: String) -> Result<(), CommandError> {
    let link = checked_link(&url).map_err(|reason| {
        tracing::warn!("refused to open a link: {reason}");
        CommandError::new("LINK_NOT_ALLOWED", "Only https links can be opened.").with_detail(reason)
    })?;
    // Only the host: a link's path or query could carry something private.
    tracing::info!(
        "opening a link to {} in the system browser",
        link.host_str().unwrap_or_default()
    );
    open_in_browser(&link).map_err(|error| {
        tracing::error!("could not open a link: {error}");
        CommandError::new("LINK_OPEN_FAILED", "The link could not be opened.")
            .with_detail(redact(&error.to_string()))
    })
}

/// Parses `text` and accepts it only as an `https` link without a user name or password.
fn checked_link(text: &str) -> Result<Url, &'static str> {
    let url = Url::parse(text).map_err(|_| "not a valid URL")?;
    if url.scheme() != "https" {
        return Err("not an https link");
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err("the link has no host");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("the link contains a user name or password");
    }
    // The serialized URL percent-encodes `"`, so it cannot end the quoted argument on Windows. Checked anyway.
    if url.as_str().contains('"') {
        return Err("the link contains a double quote");
    }
    Ok(url)
}

/// Windows: `explorer.exe` with the link in double quotes opens it in the default browser, as it opens the log
/// folder (ADR-0012).
#[cfg(windows)]
fn open_in_browser(link: &Url) -> std::io::Result<()> {
    crate::launch::explorer(std::ffi::OsStr::new(&format!("\"{}\"", link.as_str())))
}

#[cfg(not(windows))]
fn open_in_browser(link: &Url) -> std::io::Result<()> {
    crate::launch::with_desktop(link.as_str())
}

#[cfg(test)]
mod tests {
    use super::{checked_link, open_external_link};

    #[test]
    fn https_links_are_accepted() {
        for link in [
            "https://github.com/noiladb/noila/releases/tag/v0.1.1",
            "https://example.com/a,b?q=1#part",
            "HTTPS://Example.COM/",
        ] {
            assert!(checked_link(link).is_ok(), "{link}");
        }
    }

    #[test]
    fn other_schemes_and_malformed_links_are_refused() {
        for link in [
            "http://example.com/",
            "javascript:alert(1)",
            "file:///C:/Windows/System32/cmd.exe",
            "mailto:someone@example.com",
            "ftp://example.com/",
            "noila://settings",
            "/relative/path",
            "github.com/noiladb/noila",
            "",
            "https://",
        ] {
            assert!(checked_link(link).is_err(), "{link}");
        }
    }

    #[test]
    fn links_with_credentials_are_refused() {
        for link in [
            "https://user@example.com/",
            "https://user:secret@example.com/",
            "https://:secret@example.com/",
        ] {
            assert_eq!(
                checked_link(link).unwrap_err(),
                "the link contains a user name or password",
                "{link}"
            );
        }
    }

    #[test]
    fn quotes_and_spaces_are_percent_encoded() {
        let link = checked_link("https://example.com/a\"b c?x=\"y z\"#\"f\"").unwrap();
        assert!(!link.as_str().contains('"'), "{link}");
        assert!(!link.as_str().contains(' '), "{link}");
    }

    #[test]
    fn a_refused_link_is_a_command_error_and_opens_nothing() {
        let error = open_external_link("file:///etc/passwd".to_owned()).unwrap_err();
        assert_eq!(error.code, "LINK_NOT_ALLOWED");
        assert_eq!(error.detail.as_deref(), Some("not an https link"));
    }
}
