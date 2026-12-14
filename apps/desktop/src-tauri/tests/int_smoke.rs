//! The WebDriver smoke test of the app (T2.8, MASTER.md §13): the object tree opens a saved connection to a MySQL
//! test container, lists its databases and tables, a double click opens a table's structure in a tab, and the
//! table's context menu shows its DDL in another.
//!
//! It drives the app that `pnpm check:int` builds into `target/webdriver` (scripts/lib/webdriver.mjs): its own
//! identifier, and every app directory in `target/webdriver/noila-data`, which this test empties first, so nothing
//! of an installed Noila is read or written. The drivers come from `pnpm webdriver:setup` (ADR-0025).
//!
//! The test connects as a user without a password, so that nothing goes to the operating system's credential
//! store, and turns the automatic update check off, so that the app makes no request to the internet.
//!
//! It needs Docker, the drivers and a display, so `pnpm check` compiles and ignores it; `pnpm check:int` runs it.

use std::path::Path;

use noila_storage::{ConnectionFields, Storage};
use noila_test_support::{
    AppSession, Element, ServerImage, TauriDriver, TestServer, WebDriverTools, program,
    webdriver_dir,
};

/// The account of the smoke test, without a password: it may read `noila_fixture`, nothing else.
const SMOKE_USER: &str = "noila_smoke";

/// The connection's name in the tree.
const CONNECTION: &str = "Smoke test";

/// The setting that turns the automatic update check off (apps/desktop/src-tauri/src/updater.rs).
const CHECK_AUTOMATICALLY_KEY: &str = "updater.check_automatically";

fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

/// An XPath string literal for `text`, which has no apostrophe.
fn literal(text: &str) -> String {
    assert!(!text.contains('\''), "{text} needs another quote");
    format!("'{text}'")
}

/// The tree row at `level` whose text is `text`, or starts with it when `exact` is false.
fn tree_row(level: u8, text: &str, exact: bool) -> String {
    let test = if exact {
        format!("normalize-space(string(.)) = {}", literal(text))
    } else {
        format!("starts-with(normalize-space(string(.)), {})", literal(text))
    };
    format!("//*[@role='treeitem' and @aria-level='{level}' and {test}]")
}

/// Empties the app's data directory and saves the smoke test's connection and settings in a new app database.
fn seed(data: &Path, port: u16) {
    if data.exists() {
        ok(
            std::fs::remove_dir_all(data),
            "emptying the app's data directory",
        );
    }
    let storage = ok(Storage::open_in_dir(data), "creating the app database");
    ok(
        storage.set_setting(CHECK_AUTOMATICALLY_KEY, &false),
        "turning the update check off",
    );
    let fields = ConnectionFields {
        group_id: None,
        name: CONNECTION.to_owned(),
        color: None,
        production: false,
        engine: "mysql".to_owned(),
        host: "127.0.0.1".to_owned(),
        port,
        user: SMOKE_USER.to_owned(),
        database: None,
        tls_mode: "preferred".to_owned(),
        tls_ca_file: None,
        tls_client_cert_file: None,
        password_secret: None,
        client_key_secret: None,
        ssh: None,
    };
    ok(storage.create_connection(&fields), "saving the connection");
}

/// Finds a row and clicks it.
async fn click(app: &AppSession<'_>, xpath: &str) -> Element {
    let element = ok(app.find(xpath).await, xpath);
    ok(app.click(&element).await, &format!("clicking {xpath}"));
    element
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker, the WebDriver tools and the app built for them: run with pnpm check:int"]
async fn the_tree_opens_a_table_of_a_saved_connection() {
    // The WebDriver client is reqwest, which this package builds with `rustls-no-provider` for the updater
    // (ADR-0006): it needs the provider that the app installs in `main`, though it only speaks plain HTTP here.
    #[expect(
        deprecated,
        reason = "ring stays the provider until ADR-0006 is revised"
    )]
    let provider = rustls::crypto::ring::default_provider();
    let _ = provider.install_default();
    let directory = webdriver_dir();
    let tools = ok(
        WebDriverTools::installed_in(&directory),
        "the WebDriver tools",
    );
    let application = directory.join(program("noila"));

    let server = ok(
        TestServer::start(ServerImage::MySql84).await,
        "MySQL 8.4 did not start",
    );
    // The harness's check that the port is its own container's (R3), before the app is given it.
    let config = ok(server.connection_config().await, "the connection settings");
    ok(
        server
            .query(&format!(
                "CREATE USER '{SMOKE_USER}'@'%' IDENTIFIED BY ''; \
                 GRANT SELECT, SHOW VIEW ON noila_fixture.* TO '{SMOKE_USER}'@'%'"
            ))
            .await,
        "creating the smoke test's user",
    );
    seed(&directory.join("noila-data"), config.dial.port);

    let driver = ok(TauriDriver::start(&tools).await, "starting tauri-driver");
    let app = ok(driver.launch(&application).await, "starting the app");

    // A double click on the connection opens it and lists its databases; the server's own come last.
    let connection = ok(
        app.find(&tree_row(1, CONNECTION, false)).await,
        "the connection",
    );
    ok(
        app.double_click(&connection).await,
        "opening the connection",
    );
    click(&app, &tree_row(2, "noila_fixture", true)).await;
    click(&app, &tree_row(3, "Tables", false)).await;

    // The table's structure opens in a selected tab.
    let table = ok(
        app.find(&tree_row(4, "texts", true)).await,
        "the texts table",
    );
    ok(app.double_click(&table).await, "opening the table");
    // Tab titles are checked by their text in the DOM, not with Get Element Text: WebKitWebDriver 2.50 returns no
    // text for an element with `overflow: hidden` that holds only text, such as the title's truncated span (ADR-0025).
    ok(
        app.find("//*[@role='tab' and @aria-selected='true' and normalize-space(.) = 'texts']")
            .await,
        "the table's tab, selected",
    );
    let cell = "//*[@role='tabpanel' and not(@hidden)]//td[normalize-space(.) = 'varchar(40)']";
    ok(app.find(cell).await, "the label column's type");
    let panel = ok(
        app.find("//*[@role='tabpanel' and not(@hidden)]").await,
        "the tab's panel",
    );
    let text = ok(app.text(&panel).await, "the panel's text");
    for expected in ["Columns", "id", "label", "value", "varchar(255)", "PRIMARY"] {
        assert!(text.contains(expected), "{expected} is not in:\n{text}");
    }

    // The context menu, under the app's Content Security Policy, opens the DDL in a second tab.
    ok(app.context_click(&table).await, "the table's context menu");
    click(
        &app,
        "//*[@role='menuitem' and normalize-space(.) = 'Show DDL']",
    )
    .await;
    ok(
        app.find("//*[@role='tab' and @aria-selected='true' and normalize-space(.) = 'texts DDL']")
            .await,
        "the DDL tab, selected",
    );
    let ddl = ok(
        app.find("//*[@role='tabpanel' and not(@hidden)]//pre[contains(., 'CREATE TABLE')]")
            .await,
        "the DDL",
    );
    let text = ok(app.text(&ddl).await, "the DDL's text");
    assert!(
        text.starts_with("CREATE TABLE `texts`") && text.contains("PRIMARY KEY (`id`)"),
        "unexpected DDL:\n{text}"
    );

    ok(app.close().await, "closing the app");
    drop(driver);
    ok(server.stop().await, "removing the container");
}
