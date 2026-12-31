use chrono::Local;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static LOG_FILE: OnceLock<Mutex<Option<File>>> = OnceLock::new();

pub fn log_path() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("rotary")
        .join("rotary.log")
}

pub fn init() {
    let path = log_path();
    let file = if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()
    } else {
        None
    };
    let _ = LOG_FILE.set(Mutex::new(file));
}

pub fn enabled_debug() -> bool {
    match std::env::var("ROTARY_DEBUG") {
        Ok(value) => !value.is_empty() && value != "0" && !value.eq_ignore_ascii_case("false"),
        Err(_) => false,
    }
}

pub fn write_log(level: &str, message: &str) {
    let line = format!(
        "{} {:<5} {}",
        Local::now().format("%Y-%m-%d %H:%M:%S"),
        level,
        message
    );
    eprintln!("{line}");
    if let Some(lock) = LOG_FILE.get() {
        if let Ok(mut guard) = lock.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = writeln!(file, "{line}");
                let _ = file.flush();
            }
        }
    }
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => { $crate::logger::write_log("INFO", &format!($($arg)*)) };
}

#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => { $crate::logger::write_log("WARN", &format!($($arg)*)) };
}

#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => { $crate::logger::write_log("ERROR", &format!($($arg)*)) };
}

#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => {
        if $crate::logger::enabled_debug() {
            $crate::logger::write_log("DEBUG", &format!($($arg)*));
        }
    };
}

