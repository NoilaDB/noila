//! The app's WebDriver smoke tests (T2.8, ADR-0025): `tauri-driver` in a process of its own, and a minimal W3C
//! WebDriver client for it. `tauri-driver` starts the platform's own driver (Microsoft Edge WebDriver on Windows,
//! `WebKitWebDriver` on Linux), which starts the app; `pnpm webdriver:setup` installs them under
//! `target/webdriver`, and `pnpm check:int` builds the app for them there.

use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::HarnessError;

/// The key of an element reference in the W3C WebDriver protocol.
pub const ELEMENT_KEY: &str = "element-6066-11e4-a52e-4f735466cecf";

/// How long [`AppSession::find`] waits for an element by default.
pub const FIND_TIMEOUT: Duration = Duration::from_secs(20);

/// How long `tauri-driver` may take to answer once started.
const START_TIMEOUT: Duration = Duration::from_secs(30);

/// How long one WebDriver request may take; starting the app is the slowest.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);

/// How long `tauri-driver` may take to exit once asked to.
const STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// `<repository>/target/webdriver`, where `pnpm webdriver:setup` installs the drivers and `pnpm check:int` puts
/// the app built for them.
pub fn webdriver_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/webdriver")
        .components()
        .collect()
}

/// The file name of a program on this platform: `name.exe` on Windows.
pub fn program(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}

/// The drivers that `pnpm webdriver:setup` installed.
#[derive(Debug, Clone)]
pub struct WebDriverTools {
    tauri_driver: PathBuf,
    /// Microsoft Edge WebDriver on Windows; `None` where `tauri-driver` finds the platform's driver on `PATH`.
    native_driver: Option<PathBuf>,
}

impl WebDriverTools {
    /// The drivers in `directory`, as `pnpm webdriver:setup` installs them.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] naming the missing file and the command that installs it.
    pub fn installed_in(directory: &Path) -> Result<Self, HarnessError> {
        let tauri_driver = directory.join("bin").join(program("tauri-driver"));
        let native_driver = cfg!(windows).then(|| directory.join(program("msedgedriver")));
        for file in std::iter::once(&tauri_driver).chain(native_driver.as_ref()) {
            if !file.is_file() {
                return Err(HarnessError::WebDriver(format!(
                    "{} is missing: run pnpm webdriver:setup",
                    file.display()
                )));
            }
        }
        Ok(Self {
            tauri_driver,
            native_driver,
        })
    }
}

/// A free TCP port on `127.0.0.1`, as the operating system picks it.
fn free_port() -> Result<u16, HarnessError> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port())
}

/// The W3C error in a response body, as `error: message`.
pub fn error_text(body: &Value) -> Option<String> {
    let value = body.get("value")?;
    let error = value.get("error")?.as_str()?;
    let message = value
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some(format!("{error}: {message}"))
}

/// The capabilities that ask `tauri-driver` to start `application`.
pub fn capabilities(application: &Path) -> Value {
    json!({
        "capabilities": {
            "alwaysMatch": {
                "tauri:options": { "application": application.to_string_lossy() }
            }
        }
    })
}

/// The mouse buttons of [`click_actions`], as the W3C actions number them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// The main button, usually the left one.
    Main = 0,
    /// The secondary button, usually the right one, which opens a context menu.
    Secondary = 2,
}

/// The pointer actions of `count` clicks of `button` on `element`, `x` pixels right of its center.
pub fn click_actions(element: &str, button: Button, count: usize, x: i32) -> Value {
    let button = button as u8;
    let mut actions = vec![json!({
        "type": "pointerMove",
        "duration": 0,
        "origin": { ELEMENT_KEY: element },
        "x": x,
        "y": 0,
    })];
    for _ in 0..count {
        actions.push(json!({ "type": "pointerDown", "button": button }));
        actions.push(json!({ "type": "pointerUp", "button": button }));
    }
    json!({
        "actions": [{
            "type": "pointer",
            "id": "mouse",
            "parameters": { "pointerType": "mouse" },
            "actions": actions,
        }]
    })
}

/// The WebDriver code of the Enter key, for [`key_actions`].
pub const ENTER: char = '\u{E007}';

/// The key actions that type `text` on the focused element, one key down and up for each character. WebDriver's
/// codes from U+E000 stand for keys such as [`ENTER`].
pub fn key_actions(text: &str) -> Value {
    let actions: Vec<Value> = text
        .chars()
        .flat_map(|key| {
            let key = key.to_string();
            [
                json!({ "type": "keyDown", "value": key }),
                json!({ "type": "keyUp", "value": key }),
            ]
        })
        .collect();
    json!({ "actions": [{ "type": "key", "id": "keyboard", "actions": actions }] })
}

/// `tauri-driver`, listening on a free port of `127.0.0.1`. Dropping it stops it, and with it the platform's
/// driver and every app that they started.
#[derive(Debug)]
pub struct TauriDriver {
    child: Child,
    base: String,
    http: reqwest::Client,
}

impl TauriDriver {
    /// Starts `tauri-driver` and waits until it answers.
    ///
    /// # Errors
    ///
    /// [`HarnessError::Io`] if it cannot be started, and [`HarnessError::WebDriver`] if it exits or does not
    /// answer in time.
    pub async fn start(tools: &WebDriverTools) -> Result<Self, HarnessError> {
        let port = free_port()?;
        let native_port = free_port()?;
        let mut command = Command::new(&tools.tauri_driver);
        command
            .args(["--port", &port.to_string()])
            .args(["--native-port", &native_port.to_string()])
            .stdin(Stdio::null());
        if let Some(native) = &tools.native_driver {
            command.arg("--native-driver").arg(native);
        }
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|error| HarnessError::WebDriver(format!("no HTTP client: {error}")))?;
        let mut driver = Self {
            child: command.spawn()?,
            base: format!("http://127.0.0.1:{port}"),
            http,
        };
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            if let Some(status) = driver.child.try_wait()? {
                return Err(HarnessError::WebDriver(format!(
                    "tauri-driver exited at start with {status}"
                )));
            }
            if driver
                .http
                .get(format!("{}/status", driver.base))
                .send()
                .await
                .is_ok_and(|response| response.status().is_success())
            {
                return Ok(driver);
            }
            if Instant::now() > deadline {
                return Err(HarnessError::WebDriver(format!(
                    "tauri-driver did not answer on port {port} within {} s",
                    START_TIMEOUT.as_secs()
                )));
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Starts `application` in a new WebDriver session.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] with the driver's error.
    pub async fn launch(&self, application: &Path) -> Result<AppSession<'_>, HarnessError> {
        if !application.is_file() {
            return Err(HarnessError::WebDriver(format!(
                "{} is missing: pnpm check:int builds it",
                application.display()
            )));
        }
        let value = self
            .send(
                reqwest::Method::POST,
                "/session",
                Some(capabilities(application)),
            )
            .await?;
        let id = value
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| HarnessError::WebDriver(format!("no session ID in {value}")))?;
        Ok(AppSession {
            driver: self,
            id: id.to_owned(),
        })
    }

    /// Sends a WebDriver command and returns the `value` of its answer.
    async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, HarnessError> {
        let failed = |error: reqwest::Error| HarnessError::WebDriver(format!("{path}: {error}"));
        let mut request = self.http.request(method, format!("{}{path}", self.base));
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(failed)?;
        let status = response.status();
        let body: Value = response.json().await.map_err(failed)?;
        if let Some(error) = error_text(&body) {
            return Err(HarnessError::WebDriver(format!("{path}: {error}")));
        }
        if !status.is_success() {
            return Err(HarnessError::WebDriver(format!("{path}: HTTP {status}")));
        }
        Ok(body.get("value").cloned().unwrap_or(Value::Null))
    }

    /// Stops `tauri-driver`. On Windows it runs in a job object that ends the platform's driver and the app with
    /// it; on Unix it ends them itself when it gets `SIGTERM`, which `Child::kill` would not give it time to do.
    fn stop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(None)) {
            return;
        }
        if cfg!(unix) {
            let terminated = Command::new("kill")
                .args(["-TERM", &self.child.id().to_string()])
                .status()
                .is_ok_and(|status| status.success());
            let deadline = Instant::now() + STOP_TIMEOUT;
            while terminated && Instant::now() < deadline {
                if !matches!(self.child.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        // Already gone, or nothing more to do about it: the test reports its own failure.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for TauriDriver {
    fn drop(&mut self) {
        self.stop();
    }
}

/// An element of the app's page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element(String);

impl Element {
    /// The element as an argument of [`AppSession::execute`]: the script gets the element itself.
    pub fn reference(&self) -> Value {
        json!({ ELEMENT_KEY: self.0 })
    }
}

/// A WebDriver session with the app that it started. [`AppSession::close`] ends the session, which closes the
/// app; [`TauriDriver`] stops everything left when it is dropped.
#[derive(Debug)]
pub struct AppSession<'a> {
    driver: &'a TauriDriver,
    id: String,
}

impl AppSession<'_> {
    async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, HarnessError> {
        self.driver
            .send(method, &format!("/session/{}{path}", self.id), body)
            .await
    }

    /// The first element that `xpath` selects, once there is one, waiting up to `timeout`.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] if none appears in time, with the driver's last answer.
    pub async fn find_within(
        &self,
        xpath: &str,
        timeout: Duration,
    ) -> Result<Element, HarnessError> {
        let deadline = Instant::now() + timeout;
        let query = json!({ "using": "xpath", "value": xpath });
        loop {
            match self
                .send(reqwest::Method::POST, "/element", Some(query.clone()))
                .await
            {
                Ok(value) => {
                    let id = value
                        .get(ELEMENT_KEY)
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            HarnessError::WebDriver(format!("no element reference in {value}"))
                        })?;
                    return Ok(Element(id.to_owned()));
                }
                Err(error) if Instant::now() > deadline => {
                    return Err(HarnessError::WebDriver(format!(
                        "nothing matched {xpath} within {} s: {error}",
                        timeout.as_secs()
                    )));
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
            }
        }
    }

    /// [`AppSession::find_within`] with [`FIND_TIMEOUT`].
    ///
    /// # Errors
    ///
    /// As [`AppSession::find_within`].
    pub async fn find(&self, xpath: &str) -> Result<Element, HarnessError> {
        self.find_within(xpath, FIND_TIMEOUT).await
    }

    /// Clicks the center of `element`, as the user would.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] with the driver's error.
    pub async fn click(&self, element: &Element) -> Result<(), HarnessError> {
        self.send(
            reqwest::Method::POST,
            &format!("/element/{}/click", element.0),
            Some(json!({})),
        )
        .await
        .map(drop)
    }

    /// Types `text` into `element`, as the user would, after the text that it holds.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] with the driver's error.
    pub async fn type_text(&self, element: &Element, text: &str) -> Result<(), HarnessError> {
        self.send(
            reqwest::Method::POST,
            &format!("/element/{}/value", element.0),
            Some(json!({ "text": text })),
        )
        .await
        .map(drop)
    }

    /// Performs actions, then releases every button and key.
    async fn perform(&self, actions: Value) -> Result<(), HarnessError> {
        self.send(reqwest::Method::POST, "/actions", Some(actions))
            .await?;
        self.send(reqwest::Method::DELETE, "/actions", None)
            .await
            .map(drop)
    }

    /// Types `text` on the page's focused element with key actions, as on a keyboard: unlike
    /// [`AppSession::type_text`], the keys go to whatever has the focus, such as a grid that draws on a canvas.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] with the driver's error.
    pub async fn press_keys(&self, text: &str) -> Result<(), HarnessError> {
        self.perform(key_actions(text)).await
    }

    /// Double-clicks the center of `element`.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] with the driver's error.
    pub async fn double_click(&self, element: &Element) -> Result<(), HarnessError> {
        self.perform(click_actions(&element.0, Button::Main, 2, 0))
            .await
    }

    /// Right-clicks `element`, `x` pixels right of its center, which opens its context menu.
    ///
    /// WebKitWebDriver 2.50 sends the release of the right button as a release of the main one, so the page also sees
    /// a click of the main button there. Two right-clicks at one point within the double-click time are then a double
    /// click of the main button (KI-39): a test that right-clicks one element twice in a row moves the second by `x`.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] with the driver's error.
    pub async fn context_click(&self, element: &Element, x: i32) -> Result<(), HarnessError> {
        self.perform(click_actions(&element.0, Button::Secondary, 1, x))
            .await
    }

    /// Runs `script` in the page as the body of a function, with `args` as its arguments, and returns its result.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] with the driver's error, or the script's.
    pub async fn execute(&self, script: &str, args: Value) -> Result<Value, HarnessError> {
        self.send(
            reqwest::Method::POST,
            "/execute/sync",
            Some(json!({ "script": script, "args": args })),
        )
        .await
    }

    /// The rendered text of `element`.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] with the driver's error.
    pub async fn text(&self, element: &Element) -> Result<String, HarnessError> {
        let value = self
            .send(
                reqwest::Method::GET,
                &format!("/element/{}/text", element.0),
                None,
            )
            .await?;
        Ok(value.as_str().unwrap_or_default().to_owned())
    }

    /// Ends the session; the platform's driver closes the app.
    ///
    /// # Errors
    ///
    /// [`HarnessError::WebDriver`] with the driver's error.
    pub async fn close(self) -> Result<(), HarnessError> {
        self.send(reqwest::Method::DELETE, "", None).await.map(drop)
    }
}
