//! Local input trace for reproducing development UI problems.
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: u64 = 5 * 1024 * 1024;

pub struct InteractionLog {
    path: Option<PathBuf>,
    file: Option<File>,
    bytes: u64,
    sequence: u64,
}
impl Default for InteractionLog {
    fn default() -> Self {
        // The development launcher already provides this path. Normal builds do not log input.
        let path = std::env::var_os("CIC_DRAFT_PATH")
            .map(|p| PathBuf::from(p).with_file_name("interactions.log"));
        let mut result = Self {
            path,
            file: None,
            bytes: 0,
            sequence: 0,
        };
        result.open();
        result.record(
            "session",
            format!(
                "pid={} version={}",
                std::process::id(),
                env!("CARGO_PKG_VERSION")
            ),
        );
        result
    }
}
impl InteractionLog {
    fn open(&mut self) {
        if let Some(path) = &self.path {
            match OpenOptions::new().create(true).append(true).open(path) {
                Ok(file) => {
                    self.bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
                    self.file = Some(file);
                }
                Err(error) => bevy::log::warn!("Cannot open interaction trace: {error}"),
            }
        }
    }
    pub fn enabled(&self) -> bool {
        self.file.is_some()
    }
    pub fn record(&mut self, kind: &str, detail: impl AsRef<str>) {
        if self.file.is_none() {
            return;
        }
        if self.bytes >= LIMIT {
            self.file.take();
            if let Some(path) = &self.path {
                if let Err(error) = std::fs::rename(path, path.with_extension("previous.log")) {
                    bevy::log::warn!("Cannot rotate interaction trace: {error}");
                    return;
                }
            }
            self.open();
        }
        self.sequence += 1;
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let line = format!(
            "{timestamp} pid={} seq={} {kind} {}\n",
            std::process::id(),
            self.sequence,
            detail.as_ref()
        );
        if let Some(file) = &mut self.file {
            if let Err(error) = file.write_all(line.as_bytes()) {
                bevy::log::warn!("Cannot write interaction trace: {error}");
                self.file = None;
            } else {
                self.bytes += line.len() as u64;
            }
        }
    }
}
