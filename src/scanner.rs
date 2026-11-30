use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::index::Index;
use crate::paths::drive_root;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Mode {
    Media,
    Docs,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Category {
    Image,
    Video,
    Document,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub full_path: PathBuf,
    pub file_name: OsString,
    pub extension: String,
    pub parent_folder: PathBuf,
    pub drive: PathBuf,
    pub size_bytes: u64,
    pub modified_timestamp: i64,
    pub category: Category,
    pub mode: Mode,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScanScope {
    Recursive(PathBuf),
    Direct(PathBuf),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanRequest {
    pub mode: Mode,
    pub scopes: Vec<ScanScope>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanResult {
    pub mode: Mode,
    pub entries: Vec<Entry>,
    pub verified_directories: Vec<PathBuf>,
    pub unverified_paths: Vec<PathBuf>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScanEvent {
    Progress {
        count: u64,
        directory: PathBuf,
    },
    Finished(ScanResult),
    Cancelled,
    Failed(String),
}

pub fn classify_extension(extension: &str) -> Option<(Mode, Category)> {
    const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];
    const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mkv", "avi", "mov", "webm"];
    const DOCUMENT_EXTENSIONS: &[&str] =
        &["pdf", "docx", "doc", "xlsx", "xls", "pptx", "txt", "md"];

    if IMAGE_EXTENSIONS
        .iter()
        .any(|supported| extension.eq_ignore_ascii_case(supported))
    {
        Some((Mode::Media, Category::Image))
    } else if VIDEO_EXTENSIONS
        .iter()
        .any(|supported| extension.eq_ignore_ascii_case(supported))
    {
        Some((Mode::Media, Category::Video))
    } else if DOCUMENT_EXTENSIONS
        .iter()
        .any(|supported| extension.eq_ignore_ascii_case(supported))
    {
        Some((Mode::Docs, Category::Document))
    } else {
        None
    }
}
