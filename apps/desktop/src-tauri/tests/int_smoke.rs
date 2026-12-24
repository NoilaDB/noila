//! The WebDriver smoke test of the app (T2.8, MASTER.md §13): the object tree opens a saved connection to a MySQL
//! test container, lists its databases and tables, a double click opens a table's rows in a tab, and the table's
//! context menu shows its structure and its DDL in others. Since T2.9 (ADR-0026): the server ends the app's
//! connection, the tree shows it lost and reconnects it only when asked, and closing the window quits the app, which
//! closes its connection first, so that the server counts no aborted client. Since T3.2 (ADR-0030): the rows show in
//! the data grid, whose table for screen readers holds each value and NULL as "NULL, no value", on a session of the
//! tab's own, which closes with the tab. Since T3.3 (ADR-0031): the tab's filter panel sorts and filters the rows on
//! the server. Since T3.6 (ADR-0034): a cell is copied, into the page instead of the clipboard, and shown in the cell
//! viewer.
//!
//! It drives the app that `pnpm check:int` builds into `target/webdriver` (scripts/lib/webdriver.mjs): its own
//! identifier, and every app directory in `target/webdriver/noila-data`, which this test empties first, so nothing
//! of an installed Noila is read or written. The drivers come from `pnpm webdriver:setup` (ADR-0025).
//!
//! The test connects as a user without a password, so that nothing goes to the operating system's credential
//! store, and turns the automatic update check off, so that the app makes no request to the internet.
//!
//! It needs Docker, the drivers and a display, so `pnpm check` compiles and ignores it; `pnpm check:int` runs it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use noila_storage::{ConnectionFields, Storage};
use noila_test_support::{
    AppSession, ENTER, Element, ServerImage, TauriDriver, TestServer, WebDriverTools, program,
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

/// Prints the app's log when the test fails, after the failure's own message. It is declared before the app, so that
/// the app has ended when it prints.
struct AppLogOnFailure(PathBuf);

impl Drop for AppLogOnFailure {
    #[expect(
        clippy::print_stderr,
        reason = "a failed test's output is where CI shows the app's log"
    )]
    fn drop(&mut self) {
        if std::thread::panicking() {
            match std::fs::read_to_string(&self.0) {
                Ok(log) => eprintln!("\nThe app's log, {}:\n{log}", self.0.display()),
                Err(error) => eprintln!(
                    "\nThe app's log, {}, could not be read: {error}",
                    self.0.display()
                ),
            }
        }
    }
}

/// Records, in the page, the pointer, mouse and key events that reach it and each change of a row's `aria-expanded`,
/// with their times, the last 200 of them. A failed step prints them (KI-39: on Linux, the connection was once found
/// collapsed after Reconnect, without anything in the test that collapses it).
const EVENT_LOG_SCRIPT: &str = r#"
const log = [];
window.__smokeEvents = log;
const start = performance.now();
const describe = (node) => {
  const element = node instanceof Element ? node : node && node.parentElement;
  if (!element) {
    return String(node);
  }
  const item = element.closest('[role]') || element;
  const role = item.getAttribute('role') || item.tagName.toLowerCase();
  const level = item.getAttribute('aria-level');
  const text = (item.textContent || '').trim().slice(0, 40);
  return role + (level ? ' level ' + level : '') + ' "' + text + '"';
};
const record = (line) => {
  log.push((performance.now() - start).toFixed(0) + ' ms ' + line);
  if (log.length > 200) {
    log.shift();
  }
};
for (const type of ['pointerdown', 'pointerup', 'mousedown', 'mouseup', 'click', 'auxclick', 'dblclick', 'contextmenu', 'keydown']) {
  window.addEventListener(type, (event) => {
    const what = type === 'keydown'
      ? ' key ' + event.key
      : ' button ' + event.button + ' detail ' + event.detail + ' at ' + event.clientX + ',' + event.clientY;
    record(type + what + ' on ' + describe(event.target));
  }, true);
}
new MutationObserver((mutations) => {
  for (const mutation of mutations) {
    record('aria-expanded ' + mutation.oldValue + ' -> ' + mutation.target.getAttribute('aria-expanded') + ' on ' + describe(mutation.target));
  }
}).observe(document.body, { subtree: true, attributes: true, attributeFilter: ['aria-expanded'], attributeOldValue: true });
return null;
"#;

/// Runs `script` in the page, and gives its result as text, or why there is none.
async fn page_text(app: &AppSession<'_>, script: &str) -> String {
    match app.execute(script, serde_json::json!([])).await {
        Ok(serde_json::Value::String(text)) => text,
        Ok(other) => other.to_string(),
        Err(error) => format!("unknown: {error}"),
    }
}

/// Fails the test with `message`, the tree's rows and the events that the page recorded.
async fn fail(app: &AppSession<'_>, message: &str) -> ! {
    let shown = page_text(
        app,
        "const tree = document.querySelector('[role=tree]'); \
         return tree ? tree.innerText + '\\n(' + tree.querySelectorAll('[role=treeitem]').length + ' rows: ' \
         + [...tree.querySelectorAll('[role=treeitem]')].map((row) => row.getAttribute('aria-level') + ' ' \
         + row.textContent.trim()).join(' | ') + ')' : 'no tree';",
    )
    .await;
    let events = page_text(
        app,
        "return window.__smokeEvents ? window.__smokeEvents.join('\\n') : 'no event log';",
    )
    .await;
    panic!("{message}\nThe tree shows:\n{shown}\nThe page's events:\n{events}")
}

/// Finds `xpath`, or fails with what the page shows instead.
async fn find(app: &AppSession<'_>, xpath: &str, what: &str) -> Element {
    match app.find(xpath).await {
        Ok(element) => element,
        Err(error) => fail(app, &format!("{what}: {error}")).await,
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

/// The IDs of the app's connections to the server, in order.
async fn app_connections(server: &TestServer) -> Vec<String> {
    let output = ok(
        server
            .query(&format!(
                "SELECT ID FROM information_schema.PROCESSLIST WHERE USER = '{SMOKE_USER}' ORDER BY ID"
            ))
            .await,
        "the app's connections",
    );
    output.lines().map(str::to_owned).collect()
}

/// Waits up to 15 s until the app's connections to the server are `expected`, and returns them.
async fn wait_for_connections(
    server: &TestServer,
    what: &str,
    expected: impl Fn(&[String]) -> bool,
) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let connections = app_connections(server).await;
        if expected(&connections) {
            return connections;
        }
        assert!(Instant::now() < deadline, "{what}: {connections:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The server's count of clients that went away without closing their connection.
async fn aborted_clients(server: &TestServer) -> u64 {
    let output = ok(
        server
            .query("SHOW GLOBAL STATUS LIKE 'Aborted_clients'")
            .await,
        "Aborted_clients",
    );
    let value = output.trim().split('\t').nth(1).unwrap_or_default();
    ok(value.parse(), &format!("Aborted_clients in {output:?}"))
}

/// Opens the connection's context menu with a right-click `x` pixels right of the row's center, and chooses `item`.
/// Two menus in a row are opened at points far apart: on Linux, WebKitWebDriver makes two right-clicks at one point a
/// double click of the main button, which collapses the connection (KI-39).
async fn connection_menu(app: &AppSession<'_>, item: &str, x: i32) {
    let connection = find(app, &tree_row(1, CONNECTION, false), "the connection").await;
    ok(
        app.context_click(&connection, x).await,
        "the connection's context menu",
    );
    click(
        app,
        &format!(
            "//*[@role='menuitem' and normalize-space(.) = {}]",
            literal(item)
        ),
    )
    .await;
}

/// Finds a row and clicks it.
async fn click(app: &AppSession<'_>, xpath: &str) -> Element {
    let element = find(app, xpath, xpath).await;
    if let Err(error) = app.click(&element).await {
        fail(app, &format!("clicking {xpath}: {error}")).await;
    }
    element
}

/// Selects a cell of the grid by focusing it in the grid's table for screen readers. The first focus of the grid selects
/// its first cell, so the cell is focused until it is selected.
async fn select_cell(app: &AppSession<'_>, cell: &Element, what: &str) {
    let started = Instant::now();
    loop {
        let selected = ok(
            app.execute(
                "arguments[0].focus(); return arguments[0].getAttribute('aria-selected');",
                serde_json::json!([cell.reference()]),
            )
            .await,
            &format!("selecting {what}"),
        );
        if selected == "true" {
            return;
        }
        if started.elapsed() > Duration::from_secs(10) {
            fail(app, &format!("{what} was not selected")).await;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Keeps what the page copies in `window.__copied`, so that the test neither reads nor changes the clipboard of the
/// person at the computer. The webview's own `ClipboardItem` is used.
const CLIPBOARD_SCRIPT: &str = r#"
window.__copied = [];
if (!navigator.clipboard) {
  return 'no clipboard in this page';
}
navigator.clipboard.write = async (items) => {
  const blob = await items[0].getType('text/plain');
  window.__copied.push(await blob.text());
};
navigator.clipboard.writeText = async (text) => {
  window.__copied.push(text);
};
return 'ready';
"#;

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
                 GRANT SELECT, SHOW VIEW ON noila_fixture.* TO '{SMOKE_USER}'@'%'; \
                 GRANT UPDATE ON noila_fixture.texts TO '{SMOKE_USER}'@'%'"
            ))
            .await,
        "creating the smoke test's user",
    );
    seed(&directory.join("noila-data"), config.dial.port);

    let _log = AppLogOnFailure(directory.join("noila-data").join("logs").join("noila.log"));
    let driver = ok(TauriDriver::start(&tools).await, "starting tauri-driver");
    let app = ok(driver.launch(&application).await, "starting the app");
    ok(
        app.execute(EVENT_LOG_SCRIPT, serde_json::json!([])).await,
        "recording the page's events",
    );

    // A double click on the connection opens it and lists its databases; the server's own come last.
    let connection = find(&app, &tree_row(1, CONNECTION, false), "the connection").await;
    ok(
        app.double_click(&connection).await,
        "opening the connection",
    );
    click(&app, &tree_row(2, "noila_fixture", true)).await;
    click(&app, &tree_row(3, "Tables", false)).await;

    // The table's rows open in a selected tab, on a session of the tab's own.
    let table = find(&app, &tree_row(4, "texts", true), "the texts table").await;
    ok(app.double_click(&table).await, "opening the table");
    // Tab titles are checked by their text in the DOM, not with Get Element Text: WebKitWebDriver 2.50 returns no
    // text for an element with `overflow: hidden` that holds only text, such as the title's truncated span (ADR-0025).
    find(
        &app,
        "//*[@role='tab' and @aria-selected='true' and normalize-space(.) = 'texts']",
        "the table's data tab, selected",
    )
    .await;
    // The grid draws on a canvas; its table for screen readers holds the visible rows' values.
    let grid = "//*[@role='tabpanel' and not(@hidden)]//section[@aria-label='The rows of texts']//table[@role='grid']";
    find(
        &app,
        &format!(
            "{grid}//tr[td[normalize-space(.) = 'uzbek_latin']]/td[normalize-space(.) = {}]",
            literal("Oʻzbekiston Respublikasi, gʻalaba, maʼno")
        ),
        "the Uzbek text in the grid",
    )
    .await;
    find(
        &app,
        &format!("{grid}//tr[td[normalize-space(.) = 'null']]/td[last()][normalize-space(.) = 'NULL, no value']"),
        "NULL in the grid",
    )
    .await;
    find(
        &app,
        &format!(
            "{grid}//tr[td[normalize-space(.) = 'empty']]/td[last()][normalize-space(.) = '']"
        ),
        "the empty string in the grid",
    )
    .await;
    find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[@role='status' and normalize-space(.) = '8 rows']",
        "the count of rows",
    )
    .await;
    wait_for_connections(&server, "the tree's session and the data tab's", |found| {
        found.len() == 2
    })
    .await;

    // The filter panel sorts the rows by id, descending, and keeps those after the sixth: rows 8 and 7.
    click(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//button[normalize-space(.) = 'Filter']",
    )
    .await;
    let panel = "//*[@role='tabpanel' and not(@hidden)]//form[@aria-label='Filters and sort']";
    click(
        &app,
        &format!(
            "{panel}//select[@id=//label[normalize-space(.) = 'Sort by']/@for]/option[@value='id']"
        ),
    )
    .await;
    click(
        &app,
        &format!("{panel}//select[@id=//label[normalize-space(.) = 'Order']/@for]/option[@value='descending']"),
    )
    .await;
    let condition = find(
        &app,
        &format!("{panel}//input[@id=//label[normalize-space(.) = 'SQL condition']/@for]"),
        "the SQL condition",
    )
    .await;
    ok(
        app.type_text(&condition, "id > 6").await,
        "typing the condition",
    );
    click(
        &app,
        &format!("{panel}//button[normalize-space(.) = 'Apply']"),
    )
    .await;
    find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[@role='status' and normalize-space(.) = '2 rows']",
        "the count of the filtered rows",
    )
    .await;
    find(
        &app,
        &format!("({grid}//tr[td])[1][td[normalize-space(.) = 'mixed']]"),
        "row 8 first, sorted by id descending",
    )
    .await;
    find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[normalize-space(.) = 'Sorted by id, descending']",
        "the sort in the status line",
    )
    .await;

    // The grid edits row 8's value: focusing a cell of the grid's table for screen readers selects it, a typed key
    // opens the cell's editor with that key, and Enter keeps the value (T3.4). Apply writes it in one transaction.
    find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[@role='toolbar' and @aria-label='Edits']",
        "the edit toolbar of a table with a key",
    )
    .await;
    let value_cell = find(
        &app,
        &format!("({grid}//tr[td])[1]/td[last()]"),
        "row 8's value",
    )
    .await;
    select_cell(&app, &value_cell, "row 8's value").await;
    ok(app.press_keys("N").await, "typing into the grid");
    let editor = find(
        &app,
        "//textarea[@aria-label='Value of value']",
        "the cell's editor",
    )
    .await;
    ok(
        app.type_text(&editor, "ew value").await,
        "typing the new value",
    );
    ok(
        app.press_keys(&ENTER.to_string()).await,
        "keeping the new value",
    );
    find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[@role='toolbar' and @aria-label='Edits']//*[normalize-space(.) = '1 row edited']",
        "the staged edit",
    )
    .await;
    find(
        &app,
        &format!("({grid}//tr[td])[1]/td[last()][normalize-space(.) = 'New value, changed']"),
        "the changed value, marked",
    )
    .await;
    click(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[@role='toolbar']//button[normalize-space(.) = 'Apply']",
    )
    .await;
    find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[@role='status' and normalize-space(.) = 'Saved: 0 added, 1 changed, 0 deleted.']",
        "the applied edit",
    )
    .await;
    assert_eq!(
        ok(
            server
                .query("SELECT value FROM noila_fixture.texts WHERE id = 8")
                .await,
            "reading row 8",
        )
        .trim(),
        "New value"
    );
    find(
        &app,
        &format!("({grid}//tr[td])[1]/td[last()][normalize-space(.) = 'New value']"),
        "the saved value, read again",
    )
    .await;

    // The Copy menu and Ctrl+C copy the selected cell, and the cell viewer shows it (T3.6).
    let clipboard = ok(
        app.execute(CLIPBOARD_SCRIPT, serde_json::json!([])).await,
        "keeping what the page copies",
    );
    assert_eq!(clipboard, "ready");
    let saved = find(
        &app,
        &format!("({grid}//tr[td])[1]/td[last()]"),
        "row 8's saved value",
    )
    .await;
    select_cell(&app, &saved, "row 8's saved value").await;
    click(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//button[normalize-space(.) = 'Copy']",
    )
    .await;
    click(
        &app,
        "//*[@role='menuitem' and normalize-space(.) = 'SQL INSERT']",
    )
    .await;
    find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[@role='status' and normalize-space(.) = 'Copied 1 row: SQL INSERT']",
        "the copied row's message",
    )
    .await;
    // WebDriver's keys would need a chord; the grid gets the same event that the keyboard makes.
    ok(
        app.execute(
            "arguments[0].focus(); arguments[0].dispatchEvent(new KeyboardEvent('keydown', \
             { key: 'c', code: 'KeyC', ctrlKey: true, bubbles: true, cancelable: true })); return null;",
            serde_json::json!([saved.reference()]),
        )
        .await,
        "pressing Ctrl+C in the grid",
    );
    find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[@role='status' and normalize-space(.) = 'Copied 1 row: Values only']",
        "the message of Ctrl+C",
    )
    .await;
    assert_eq!(
        ok(
            app.execute("return window.__copied;", serde_json::json!([]))
                .await,
            "what was copied",
        ),
        serde_json::json!([
            "INSERT INTO `texts` (`value`) VALUES ('New value');\n",
            "New value"
        ])
    );
    let viewer =
        "//*[@role='tabpanel' and not(@hidden)]//button[normalize-space(.) = 'Cell viewer']";
    click(&app, viewer).await;
    let shown = find(
        &app,
        "//section[@aria-label='Cell viewer']//textarea[@aria-label='Value of value']",
        "the value in the cell viewer",
    )
    .await;
    assert_eq!(
        ok(
            app.execute(
                "return arguments[0].value;",
                serde_json::json!([shown.reference()]),
            )
            .await,
            "the cell viewer's text",
        ),
        "New value"
    );
    click(&app, viewer).await;

    // A transaction on the tab's session (T3.5): the tab shows it, closing the tab asks how to end it, and a
    // rollback ends it.
    let begin =
        "//*[@role='tabpanel' and not(@hidden)]//button[normalize-space(.) = 'Begin transaction']";
    click(&app, begin).await;
    find(
        &app,
        "//*[@role='tab' and @aria-selected='true']//*[@aria-label='Transaction open']",
        "the open transaction's mark on the tab",
    )
    .await;
    click(&app, "//button[@aria-label='Close texts']").await;
    find(
        &app,
        "//dialog[@open]//*[normalize-space(.) = 'End the transaction before closing?']",
        "the question before closing a tab with a transaction",
    )
    .await;
    click(
        &app,
        "//dialog[@open]//button[normalize-space(.) = 'Cancel']",
    )
    .await;
    click(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//button[normalize-space(.) = 'Rollback']",
    )
    .await;
    find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[@role='status' and starts-with(normalize-space(.), 'Rolled back:')]",
        "the rolled back transaction",
    )
    .await;
    find(&app, begin, "Begin, offered again").await;

    // A staged new row makes closing the tab ask; that is checked at the end, when the tab closes.
    click(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//*[@role='toolbar']//button[normalize-space(.) = 'Add row']",
    )
    .await;

    // The context menu opens the structure in a second tab.
    ok(
        app.context_click(&table, 0).await,
        "the table's context menu",
    );
    click(
        &app,
        "//*[@role='menuitem' and normalize-space(.) = 'Show structure']",
    )
    .await;
    find(
        &app,
        "//*[@role='tab' and @aria-selected='true' and normalize-space(.) = 'texts structure']",
        "the structure tab, selected",
    )
    .await;
    let cell = "//*[@role='tabpanel' and not(@hidden)]//td[normalize-space(.) = 'varchar(40)']";
    find(&app, cell, "the label column's type").await;
    let panel = find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]",
        "the tab's panel",
    )
    .await;
    let text = ok(app.text(&panel).await, "the panel's text");
    for expected in ["Columns", "id", "label", "value", "varchar(255)", "PRIMARY"] {
        assert!(text.contains(expected), "{expected} is not in:\n{text}");
    }

    // The context menu, under the app's Content Security Policy, opens the DDL in a third tab. The menu opens at
    // another point than the last: two right-clicks at one point can be a double click (KI-39).
    ok(
        app.context_click(&table, 40).await,
        "the table's context menu",
    );
    click(
        &app,
        "//*[@role='menuitem' and normalize-space(.) = 'Show DDL']",
    )
    .await;
    find(
        &app,
        "//*[@role='tab' and @aria-selected='true' and normalize-space(.) = 'texts DDL']",
        "the DDL tab, selected",
    )
    .await;
    let ddl = find(
        &app,
        "//*[@role='tabpanel' and not(@hidden)]//pre[contains(., 'CREATE TABLE')]",
        "the DDL",
    )
    .await;
    let text = ok(app.text(&ddl).await, "the DDL's text");
    assert!(
        text.starts_with("CREATE TABLE `texts`") && text.contains("PRIMARY KEY (`id`)"),
        "unexpected DDL:\n{text}"
    );

    // Closing the data tab asks, because of its new row, and then closes its session.
    click(&app, "//button[@aria-label='Close texts']").await;
    find(
        &app,
        "//dialog[@open]//*[normalize-space(.) = 'Discard the edits?']",
        "the question before closing a tab with edits",
    )
    .await;
    click(
        &app,
        "//dialog[@open]//button[normalize-space(.) = 'Discard and close']",
    )
    .await;
    wait_for_connections(
        &server,
        "the data tab's session, closed with its tab",
        |found| found.len() == 1,
    )
    .await;

    // The server ends the app's connection. The tree finds it lost when it next uses it, and connects again only
    // when the user reconnects (MASTER.md §7.2).
    let killed = wait_for_connections(&server, "the tree's metadata session", |found| {
        found.len() == 1
    })
    .await;
    ok(server.query(&format!("KILL {}", killed[0])).await, "KILL");
    connection_menu(&app, "Refresh", 0).await;
    find(
        &app,
        &tree_row(2, "Connection lost", false),
        "the lost connection's row",
    )
    .await;
    let found = app_connections(&server).await;
    assert!(
        found.iter().all(|id| *id == killed[0]),
        "the app connected again by itself: {found:?}"
    );
    connection_menu(&app, "Reconnect", 40).await;
    find(
        &app,
        &tree_row(4, "texts", true),
        "the table, listed again after reconnecting",
    )
    .await;
    wait_for_connections(&server, "one new connection", |found| {
        found.len() == 1 && found[0] != killed[0]
    })
    .await;

    // Closing the window quits the app as it does for a user; ending the WebDriver session would end its process
    // instead. The app closes its connection first, so the server does not count an aborted client.
    let aborted = aborted_clients(&server).await;
    ok(
        app.execute(
            "setTimeout(() => window.__TAURI_INTERNALS__.invoke('plugin:window|close', { label: 'main' }), 100); \
             return null;",
            serde_json::json!([]),
        )
        .await,
        "closing the window",
    );
    wait_for_connections(
        &server,
        "the app quit and closed its connection (the smoke build may close its window: webdriver-close)",
        <[String]>::is_empty,
    )
    .await;
    assert_eq!(
        aborted_clients(&server).await,
        aborted,
        "the app quit without closing its connection"
    );
    drop(app);
    drop(driver);
    ok(server.stop().await, "removing the container");
}
