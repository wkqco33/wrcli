//! Polling-based config file watcher.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use super::Config;
use crate::error::{Result, WrCliError};

/// Maximum sleep slice so `stop()` returns promptly even with a long watch interval.
const STOP_POLL_SLICE: Duration = Duration::from_millis(25);

impl Config {
    /// Registers a config file change callback (Viper's `OnConfigChange`).
    pub fn on_config_change<F>(mut self, f: F) -> Self
    where
        F: Fn(&Config) + Send + Sync + 'static,
    {
        self.on_change = Some(super::ChangeCallback(std::sync::Arc::new(f)));
        self
    }

    /// Sets the polling interval for detecting changes (default 1 second).
    pub fn set_watch_interval(mut self, interval: Duration) -> Self {
        self.watch_interval = interval;
        self
    }

    /// Watches the config file for changes (Viper's `WatchConfig`).
    ///
    /// [`Config::on_config_change`] and [`Config::read_in_config`] must be called first.
    /// Dropping the returned [`ConfigWatcher`] stops watching.
    pub fn watch_config(&mut self) -> Result<ConfigWatcher> {
        let callback = self
            .on_change
            .clone()
            .ok_or(WrCliError::ConfigWatchNotReady)?;
        let path = self
            .loaded_file
            .clone()
            .ok_or(WrCliError::ConfigWatchNotReady)?;
        let mut spec = self.clone();
        spec.on_change = None;
        let interval = self.watch_interval;
        let initial = read_file_snapshot(&path).ok();

        let stop = Arc::new(AtomicBool::new(false));
        let last_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let stop_thread = Arc::clone(&stop);
        let error_slot = Arc::clone(&last_error);
        let handle = std::thread::spawn(move || {
            let mut last_snapshot = initial;
            while !sleep_unless_stopped(&stop_thread, interval) {
                match read_file_snapshot(&path) {
                    Err(e) => {
                        record_error(
                            &error_slot,
                            Some(format!("failed to read '{}': {e}", path.display())),
                        );
                    }
                    Ok(current) => {
                        if last_snapshot.as_deref() == Some(current.as_str()) {
                            continue;
                        }
                        last_snapshot = Some(current);
                        let mut reloaded = spec.clone();
                        match reloaded.read_in_config() {
                            Ok(()) => {
                                record_error(&error_slot, None);
                                callback.call(&reloaded);
                            }
                            Err(e) => record_error(
                                &error_slot,
                                Some(format!("failed to reload '{}': {e}", path.display())),
                            ),
                        }
                    }
                }
            }
        });
        Ok(ConfigWatcher {
            stop,
            last_error,
            handle: Some(handle),
        })
    }
}

/// Updates the shared error slot and logs only on state transitions.
fn record_error(slot: &Arc<Mutex<Option<String>>>, error: Option<String>) {
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if *guard == error {
        return;
    }
    if let Some(msg) = &error {
        log::warn!("config watcher: {msg}");
    }
    *guard = error;
}

/// Sleeps for `interval` in bounded slices. Returns `true` when stopped early.
fn sleep_unless_stopped(stop: &AtomicBool, interval: Duration) -> bool {
    let mut remaining = interval;
    while !remaining.is_zero() {
        if stop.load(Ordering::Relaxed) {
            return true;
        }
        let chunk = remaining.min(STOP_POLL_SLICE);
        std::thread::sleep(chunk);
        remaining = remaining.saturating_sub(chunk);
    }
    stop.load(Ordering::Relaxed)
}

/// Watcher handle returned by [`Config::watch_config`]. Dropping it stops the watcher thread.
pub struct ConfigWatcher {
    stop: Arc<AtomicBool>,
    last_error: Arc<Mutex<Option<String>>>,
    handle: Option<JoinHandle<()>>,
}

impl ConfigWatcher {
    /// Stops watching and waits for the thread to finish.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    /// Last reload/read error observed by the watcher, or `None` if healthy.
    pub fn last_error(&self) -> Option<String> {
        self.last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Drop for ConfigWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

fn read_file_snapshot(path: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(path)
}
