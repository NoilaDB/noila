//! Helpers for the unit tests of several modules.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, Once, PoisonError};
use std::thread::{self, ThreadId};

use tauri_plugin_log::log::{self, LevelFilter, Log, Metadata, Record};

/// The loggers registered by [`log_on_this_thread`], by thread.
static THREAD_LOGGERS: LazyLock<Mutex<HashMap<ThreadId, Arc<dyn Log>>>> =
    LazyLock::new(Mutex::default);

fn thread_loggers() -> MutexGuard<'static, HashMap<ThreadId, Arc<dyn Log>>> {
    THREAD_LOGGERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// The global logger of the test binary. The `log` crate allows one per process, and tests run in parallel
/// threads, so it hands each record to the logger that the current thread registered. A test sees only its own
/// lines; records from threads without a logger are dropped.
struct ThreadRouter;

impl ThreadRouter {
    fn current() -> Option<Arc<dyn Log>> {
        // Cloned out, so that the lock is not held while the logger runs.
        thread_loggers().get(&thread::current().id()).cloned()
    }
}

impl Log for ThreadRouter {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        Self::current().is_some_and(|logger| logger.enabled(metadata))
    }

    fn log(&self, record: &Record<'_>) {
        if let Some(logger) = Self::current() {
            logger.log(record);
        }
    }

    fn flush(&self) {
        if let Some(logger) = Self::current() {
            logger.flush();
        }
    }
}

static ROUTER: ThreadRouter = ThreadRouter;

/// Removes the current thread's logger when dropped.
#[must_use = "the logger is removed when the guard is dropped"]
pub struct ThreadLogGuard(ThreadId);

impl Drop for ThreadLogGuard {
    fn drop(&mut self) {
        thread_loggers().remove(&self.0);
    }
}

/// Sends the log records of the current thread, including `tracing` events, to `logger` until the guard is
/// dropped. Code that a test awaits with `tauri::async_runtime::block_on` runs on the test's thread too.
pub fn log_on_this_thread(logger: Arc<dyn Log>) -> ThreadLogGuard {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        log::set_logger(&ROUTER).unwrap();
        // Each registered logger applies its own level.
        log::set_max_level(LevelFilter::Trace);
    });
    let id = thread::current().id();
    thread_loggers().insert(id, logger);
    ThreadLogGuard(id)
}

/// A logger that keeps each record as a `LEVEL target: message` line.
#[derive(Default)]
pub struct CapturedLog(Mutex<Vec<String>>);

impl CapturedLog {
    pub fn lines(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Log for CapturedLog {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!(
                "{} {}: {}",
                record.level(),
                record.target(),
                record.args()
            ));
    }

    fn flush(&self) {}
}
