//! In-app updates (MASTER.md §9.2, ADR-0003, ADR-0015).
//!
//! The updater plugin reads the endpoint, the public key and `requireSignedVersion` from `tauri.conf.json`. The
//! webview has no permission for the plugin's own commands; it calls the commands here. A check stores the update
//! it found, and [`install_update`] installs only that one, after the user clicked: it downloads the package,
//! verifies the signature, then hands it to the platform installer and restarts. A failed signature check stops
//! the update before anything is installed, and is logged.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use noila_storage::Storage;
use semver::Version;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Error, Update, Updater, UpdaterBuilder, UpdaterExt};
use tauri_plugin_window_state::{AppHandleExt, StateFlags};
use time::format_description::well_known::Rfc3339;

use crate::error::{CommandError, chain};
use crate::redact::redact;

/// The setting behind "Check for updates automatically". Unset means on (MASTER.md §9.2).
pub const CHECK_AUTOMATICALLY_KEY: &str = "updater.check_automatically";

/// A connection to the update host that takes longer than this fails.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// A request fails when no data arrives for this long. There is no limit on the whole download, which may be slow.
const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// Whether the release `offered` is an update for the running version `current`.
///
/// - Only a newer version is an update, by semantic-version precedence; build metadata is ignored. Equal and older
///   versions are not, so a manifest cannot downgrade the app.
/// - A pre-release is not offered to a stable version: there is no beta channel (MASTER.md §4). GitHub's "latest
///   release" is never a pre-release anyway; this rule holds if that changes.
pub fn is_update(current: &Version, offered: &Version) -> bool {
    if !offered.pre.is_empty() && current.pre.is_empty() {
        return false;
    }
    offered.cmp_precedence(current).is_gt()
}

/// Noila's settings on top of the plugin's configuration.
pub fn configure(builder: UpdaterBuilder) -> UpdaterBuilder {
    builder
        .version_comparator(|current, release| is_update(&current, &release.version))
        .configure_client(|client| {
            client
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(READ_TIMEOUT)
        })
}

/// The update that the last check found, kept for [`install_update`].
#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<Update>>);

impl PendingUpdate {
    fn lock(&self) -> MutexGuard<'_, Option<Update>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// An available update, as the update dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// The new version.
    pub version: String,
    /// The running version.
    pub current_version: String,
    /// When the release was published, in RFC 3339, if the manifest says.
    pub date: Option<String>,
    /// The release notes in Markdown, untrusted: the UI renders them without raw HTML (MASTER.md §7.6).
    pub notes: Option<String>,
}

impl UpdateInfo {
    fn of(update: &Update) -> Self {
        Self {
            version: update.version.clone(),
            current_version: update.current_version.clone(),
            date: update.date.and_then(|date| date.format(&Rfc3339).ok()),
            notes: update.body.clone().filter(|notes| !notes.trim().is_empty()),
        }
    }
}

/// The updater settings that the UI shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettings {
    /// Check shortly after start-up and once a day.
    pub check_automatically: bool,
}

/// Checks the update endpoint. Returns the update if there is one, and keeps it for `install_update`.
#[tauri::command]
#[specta::specta]
pub async fn check_for_update(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<Option<UpdateInfo>, CommandError> {
    let updater = configure(app.updater_builder())
        .build()
        .map_err(|error| failure(Step::Check, &error))?;
    let update = check(&updater).await?;
    let info = update.as_ref().map(UpdateInfo::of);
    *pending.lock() = update;
    Ok(info)
}

/// Downloads, verifies and installs the update that the last check found, then restarts Noila. On Windows the
/// installer closes Noila and starts the new version; on Linux and macOS the new version is in place when the
/// installer returns, and Noila restarts itself. Returns only on failure.
#[tauri::command]
#[specta::specta]
pub async fn install_update(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<(), CommandError> {
    let Some(update) = pending.lock().clone() else {
        return Err(CommandError::new(
            "UPDATE_NONE_PENDING",
            "There is no update to install. Check for updates first.",
        ));
    };
    let bytes = download(&update).await?;
    tracing::info!("installing the update to {}", update.version);
    // The window-state plugin saves on exit, which the Windows installer's exit skips.
    if let Err(error) = app.save_window_state(StateFlags::all()) {
        tracing::warn!("could not save the window state before the update: {error}");
    }
    // The installers can wait for the user: a password prompt on Linux, the installer window on Windows.
    let installed =
        tauri::async_runtime::spawn_blocking(move || update.install(bytes).map_err(Failure::from))
            .await
            .unwrap_or_else(|error| Err(Failure::Join(error.to_string())));
    match installed {
        Ok(()) => {
            tracing::info!("the update is installed; restarting");
            app.restart()
        }
        Err(Failure::Plugin(error)) => Err(failure(Step::Install, &error)),
        Err(Failure::Join(detail)) => {
            tracing::error!("update install failed (UPDATE_INSTALL_FAILED): {detail}");
            Err(CommandError::new(
                "UPDATE_INSTALL_FAILED",
                "The update could not be installed.",
            )
            .with_detail(detail))
        }
    }
}

/// Whether Noila checks for updates automatically.
#[tauri::command]
#[specta::specta]
pub fn get_update_settings(storage: State<'_, Storage>) -> Result<UpdateSettings, CommandError> {
    let check_automatically = storage
        .setting::<bool>(CHECK_AUTOMATICALLY_KEY)
        .map_err(|error| setting_failure("read", &error))?
        .unwrap_or(true);
    Ok(UpdateSettings {
        check_automatically,
    })
}

/// Turns the automatic update check on or off.
#[tauri::command]
#[specta::specta]
pub fn set_update_check_automatically(
    storage: State<'_, Storage>,
    enabled: bool,
) -> Result<(), CommandError> {
    storage
        .set_setting(CHECK_AUTOMATICALLY_KEY, &enabled)
        .map_err(|error| setting_failure("save", &error))?;
    tracing::info!(
        "automatic update checks turned {}",
        if enabled { "on" } else { "off" }
    );
    Ok(())
}

fn setting_failure(action: &str, error: &noila_storage::Error) -> CommandError {
    let detail = redact(&chain(error)).into_owned();
    tracing::error!("could not {action} the update setting: {detail}");
    CommandError::new(
        "SETTING_FAILED",
        format!(
            "The setting could not be {}.",
            if action == "read" { "read" } else { "saved" }
        ),
    )
    .with_detail(detail)
}

/// Asks the endpoint for a release and applies [`is_update`].
async fn check(updater: &Updater) -> Result<Option<Update>, CommandError> {
    let update = updater
        .check()
        .await
        .map_err(|error| failure(Step::Check, &error))?;
    match &update {
        Some(update) => tracing::info!(
            "update {} is available (running {})",
            update.version,
            update.current_version
        ),
        None => tracing::info!("no update available"),
    }
    Ok(update)
}

/// Downloads the package and verifies its signature. The plugin verifies again before it installs.
async fn download(update: &Update) -> Result<Vec<u8>, CommandError> {
    tracing::info!("downloading the update to {}", update.version);
    update
        .download(|_chunk, _total| {}, || {})
        .await
        .map_err(|error| failure(Step::Download, &error))
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Check,
    Download,
    Install,
}

/// A failed install on the blocking thread.
enum Failure {
    Plugin(Error),
    Join(String),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Plugin(error)
    }
}

/// Whether `error` comes from verifying the package's signature, or the version it was signed for.
fn is_signature_error(error: &Error) -> bool {
    matches!(
        error,
        Error::Minisign(_)
            | Error::Base64(_)
            | Error::SignatureUtf8(_)
            | Error::SignedVersionMismatch { .. }
            | Error::MissingSignedVersion
    )
}

/// Logs a failed update step and turns it into the command error for the UI.
fn failure(step: Step, error: &Error) -> CommandError {
    let (code, message) = if is_signature_error(error) {
        (
            "UPDATE_SIGNATURE_INVALID",
            "The update was not installed: its signature is not valid.",
        )
    } else {
        match step {
            Step::Check => ("UPDATE_CHECK_FAILED", "Noila could not check for updates."),
            Step::Download => (
                "UPDATE_DOWNLOAD_FAILED",
                "The update could not be downloaded.",
            ),
            Step::Install => (
                "UPDATE_INSTALL_FAILED",
                "The update could not be installed.",
            ),
        }
    };
    let detail = redact(&chain(error)).into_owned();
    let step = match step {
        Step::Check => "check",
        Step::Download => "download",
        Step::Install => "install",
    };
    tracing::error!("update {step} failed ({code}): {detail}");
    CommandError::new(code, message).with_detail(detail)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    use semver::Version;
    use serde_json::json;
    use tauri::test::MockRuntime;
    use tauri_plugin_updater::{Updater, UpdaterExt};

    use super::{
        CHECK_AUTOMATICALLY_KEY, UpdateInfo, check, configure, download, is_signature_error,
        is_update,
    };
    use crate::test_support::{CapturedLog, log_on_this_thread};

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn a_newer_version_is_an_update() {
        for (current, offered) in [
            ("0.1.0", "0.1.1"),
            ("0.1.9", "0.2.0"),
            ("0.9.0", "0.10.0"),
            ("0.1.0", "1.0.0"),
            ("1.2.3", "1.2.4"),
        ] {
            assert!(
                is_update(&version(current), &version(offered)),
                "{current} -> {offered}"
            );
        }
    }

    #[test]
    fn the_same_or_an_older_version_is_not_an_update() {
        for (current, offered) in [
            ("0.1.1", "0.1.1"),
            ("0.1.1", "0.1.0"),
            ("0.10.0", "0.9.0"),
            ("1.0.0", "0.99.99"),
        ] {
            assert!(
                !is_update(&version(current), &version(offered)),
                "{current} -> {offered}"
            );
        }
    }

    #[test]
    fn build_metadata_is_ignored() {
        assert!(!is_update(&version("0.1.0"), &version("0.1.0+build.2")));
        assert!(!is_update(
            &version("0.1.0+build.2"),
            &version("0.1.0+build.1")
        ));
        assert!(is_update(
            &version("0.1.0+build.9"),
            &version("0.1.1+build.1")
        ));
    }

    #[test]
    fn a_pre_release_is_offered_only_to_a_pre_release() {
        assert!(!is_update(&version("0.1.0"), &version("0.2.0-beta.1")));
        assert!(!is_update(&version("0.1.0"), &version("1.0.0-rc.1")));
        assert!(is_update(
            &version("0.2.0-beta.1"),
            &version("0.2.0-beta.2")
        ));
        assert!(is_update(&version("0.2.0-beta.2"), &version("0.2.0")));
        assert!(!is_update(
            &version("0.2.0-beta.2"),
            &version("0.2.0-beta.1")
        ));
        assert!(!is_update(&version("0.2.0"), &version("0.2.0-rc.1")));
    }

    #[test]
    fn the_shipped_configuration_requires_signed_versions() {
        let context = crate::context();
        let updater = context.config().plugins.0.get("updater").unwrap();
        assert_eq!(
            updater["endpoints"],
            json!(["https://github.com/noiladb/noila/releases/latest/download/latest.json"])
        );
        assert_eq!(updater["requireSignedVersion"], json!(true));
        assert_eq!(updater["windows"]["installMode"], json!("passive"));
        assert!(updater.get("dangerousInsecureTransportProtocol").is_none());
        assert!(updater.get("dangerousAcceptInvalidCerts").is_none());
        assert!(updater.get("dangerousAcceptInvalidHostnames").is_none());
        assert!(updater.get("allowDowngrades").is_none());
        // The public key from CLAUDE.md, minisign key ID 534ADD5776746771.
        let key = updater["pubkey"].as_str().unwrap();
        assert!(key.starts_with(
            "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDUzNEFERDU3NzY3NDY3NzEK"
        ));
    }

    #[test]
    fn the_setting_key_is_accepted_by_storage() {
        let dir = tempfile::tempdir().unwrap();
        let storage = noila_storage::Storage::open_in_dir(dir.path()).unwrap();
        assert_eq!(
            storage.setting::<bool>(CHECK_AUTOMATICALLY_KEY).unwrap(),
            None
        );
        storage
            .set_setting(CHECK_AUTOMATICALLY_KEY, &false)
            .unwrap();
        assert_eq!(
            storage.setting::<bool>(CHECK_AUTOMATICALLY_KEY).unwrap(),
            Some(false)
        );
    }

    // A throwaway minisign key pair made for these tests with `tauri signer generate`; its private key was deleted.
    // TEST_SIGNATURE signs TEST_ARTIFACT with `--app-version 9.9.9`; UNVERSIONED_SIGNATURE signs it without a
    // version, as the Tauri CLI did before it recorded one. OTHER_KEY_SIGNATURE signs it with `--app-version 9.9.9`
    // and a second throwaway key, also deleted.
    const TEST_PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDM1QjM2REFGREU2QTU4NEUKUldST1dHcmVyMjJ6Tld1bUVJN1dmeXhxckJ0VFFCeGZMbzJNdzRKbzdicUFmWGdOMjFlZGYzb3AK";
    const TEST_ARTIFACT: &[u8] = b"Noila updater test artifact\n";
    const TEST_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVST1dHcmVyMjJ6TllhdnhHNnFUZjR4OHdrQ1pwT096SXZQenQ5ZGJqYUowbWx0SWF6ZGNmcm9JdEZmYUJ0bGx1L3g2Nm0xOElPS3poeDEyRTRMUWFFV2RaNm1ieFpSUlFjPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk2NjQ1NTE4CWZpbGU6YXJ0aWZhY3QudHh0CXZlcnNpb246OS45LjkKRTBCUkFIT1R6MU4vOHBzRUphZURtcFdROCtWbDBRSGIrZHFDRjh1OU8wWGlaVGdMQUtJYzV5U0hkU3N4UGQyMm9LeEQrbVV2dUw3TWJ5b3EwbVh2REE9PQo=";
    const UNVERSIONED_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVST1dHcmVyMjJ6TlNkdkRhWTkxRE1BZ0RabEZVMHYweDNQUnErTktDMUROcWl6dE5KUVdYdjNJc3E0L3lOQ05PdXhnQ0ZscktZekVuM3Y5bTB2dzcyc3QzOG5KWkl3dFFFPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk2NjQ1NTI4CWZpbGU6dW52ZXJzaW9uZWQudHh0CklvZHlQKyt5dTFvZGtvVVNBb1FNd3ZaS3daRWZHWjZQOWUrbzdjaGoyOHVyL2hZRHliWi9NL2lWMTIrVFBiaG9Gd1Nxd1BrUStVKzdUUXdpUlltMkRBPT0K";

    const OTHER_KEY_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUVkhnU0g4TFlXcElEcG5yRTdnamdHdjJuWVhkVTZKcW02MUtTTmhnME93TXVnUjFwZVpUek5uNG55d1ZyeUdSN0lNWU5hZ1lUY3ZkMkhsRDVranIybDg2bzZ3QnBFQmcwPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk2NjQ1ODIzCWZpbGU6b3RoZXIta2V5LnR4dAl2ZXJzaW9uOjkuOS45CmFCeVVNdlpKV0g3MXlyUWRWa2c2UktxVTJmNW03UG1PWURqUksyZmdGS2VGL2c4TnhVaG9oVExDdVpudHZKNWQvSW1aa3QxdW1KenBSeElrR0Z4eUJRPT0K";

    /// The platform key the tests use instead of the running system's.
    const TEST_TARGET: &str = "noila-test";

    /// What the test server announces and serves.
    struct Release {
        version: &'static str,
        signature: &'static str,
        artifact: Vec<u8>,
    }

    /// Serves `latest.json` and the artifact over plain HTTP on 127.0.0.1 until the test process ends. Returns the
    /// manifest URL.
    fn serve(release: Release) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let manifest = json!({
            "version": release.version,
            "notes": "### Fixed\n- The update test.",
            "pub_date": "2026-12-07T10:00:00Z",
            "platforms": {
                TEST_TARGET: { "url": format!("{base}/artifact"), "signature": release.signature },
            },
        })
        .to_string()
        .into_bytes();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut request_line = String::new();
                let mut reader = BufReader::new(&stream);
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                // The rest of the request head.
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
                    line.clear();
                }
                let path = request_line.split_whitespace().nth(1).unwrap_or_default();
                let (status, body) = match path {
                    "/latest.json" => ("200 OK", manifest.clone()),
                    "/artifact" => ("200 OK", release.artifact.clone()),
                    _ => ("404 Not Found", Vec::new()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        format!("{base}/latest.json")
    }

    /// The app with the updater plugin and the configuration from `tauri.conf.json`, on the mock runtime. The
    /// running version is the mock's 0.1.0.
    fn mock_app() -> tauri::App<MockRuntime> {
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().plugins = crate::context().config().plugins.clone();
        tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap()
    }

    /// Noila's updater, pointed at the test server and the test key.
    fn test_updater(app: &tauri::App<MockRuntime>, manifest_url: &str) -> Updater {
        configure(app.updater_builder())
            .endpoints(vec![manifest_url.parse().unwrap()])
            .unwrap()
            .pubkey(TEST_PUBLIC_KEY)
            .target(TEST_TARGET)
            .no_proxy()
            .build()
            .unwrap()
    }

    #[test]
    fn a_correctly_signed_update_is_found_and_verified() {
        let app = mock_app();
        let url = serve(Release {
            version: "9.9.9",
            signature: TEST_SIGNATURE,
            artifact: TEST_ARTIFACT.to_vec(),
        });
        let updater = test_updater(&app, &url);

        tauri::async_runtime::block_on(async {
            let update = check(&updater).await.unwrap().unwrap();
            assert_eq!(
                UpdateInfo::of(&update),
                UpdateInfo {
                    version: "9.9.9".to_owned(),
                    current_version: "0.1.0".to_owned(),
                    date: Some("2026-12-07T10:00:00Z".to_owned()),
                    notes: Some("### Fixed\n- The update test.".to_owned()),
                }
            );
            assert_eq!(download(&update).await.unwrap(), TEST_ARTIFACT);
        });
    }

    /// Checks that the release served by the test server fails its signature check: the download returns
    /// `UPDATE_SIGNATURE_INVALID` and is logged, and the plugin's install step refuses the package too, before
    /// any installer runs. (The test package is not an installer either, so a regression there could not install
    /// anything.)
    fn assert_rejected(release: Release) {
        let app = mock_app();
        let served = release.artifact.clone();
        let url = serve(release);
        let updater = test_updater(&app, &url);
        let log = Arc::new(CapturedLog::default());
        let _guard = log_on_this_thread(log.clone());

        let (error, install_error) = tauri::async_runtime::block_on(async {
            let update = check(&updater).await.unwrap().unwrap();
            let error = download(&update).await.unwrap_err();
            (error, update.install(&served).unwrap_err())
        });

        assert_eq!(error.code, "UPDATE_SIGNATURE_INVALID");
        assert_eq!(
            error.message,
            "The update was not installed: its signature is not valid."
        );
        assert!(is_signature_error(&install_error), "{install_error}");
        let lines = log.lines();
        let logged = lines.iter().filter(|line| {
            line.starts_with(
                "ERROR noila::updater: update download failed (UPDATE_SIGNATURE_INVALID): ",
            )
        });
        assert_eq!(logged.count(), 1, "{lines:#?}");
    }

    #[test]
    fn a_tampered_package_is_rejected_and_logged() {
        let mut artifact = TEST_ARTIFACT.to_vec();
        artifact[0] ^= 0x20;
        assert_rejected(Release {
            version: "9.9.9",
            signature: TEST_SIGNATURE,
            artifact,
        });
    }

    #[test]
    fn a_package_signed_by_another_key_is_rejected() {
        assert_rejected(Release {
            version: "9.9.9",
            signature: OTHER_KEY_SIGNATURE,
            artifact: TEST_ARTIFACT.to_vec(),
        });
    }

    #[test]
    fn a_package_signed_for_another_version_is_rejected() {
        // A manifest that pairs a newer version number with an older, validly signed package.
        assert_rejected(Release {
            version: "9.9.10",
            signature: TEST_SIGNATURE,
            artifact: TEST_ARTIFACT.to_vec(),
        });
    }

    #[test]
    fn a_package_signed_without_a_version_is_rejected() {
        assert_rejected(Release {
            version: "9.9.9",
            signature: UNVERSIONED_SIGNATURE,
            artifact: TEST_ARTIFACT.to_vec(),
        });
    }

    #[test]
    fn an_older_release_is_not_offered() {
        let app = mock_app();
        let url = serve(Release {
            version: "0.0.9",
            signature: TEST_SIGNATURE,
            artifact: TEST_ARTIFACT.to_vec(),
        });
        let updater = test_updater(&app, &url);
        let update = tauri::async_runtime::block_on(check(&updater)).unwrap();
        assert!(update.is_none());
    }

    #[test]
    fn an_unreachable_endpoint_is_a_check_failure() {
        let app = mock_app();
        // A port that was free a moment ago: nothing listens there.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let updater = test_updater(&app, &format!("http://127.0.0.1:{port}/latest.json"));
        let Err(error) = tauri::async_runtime::block_on(check(&updater)) else {
            panic!("the check succeeded");
        };
        assert_eq!(error.code, "UPDATE_CHECK_FAILED");
        assert!(error.detail.is_some());
    }
}
