use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::types::Value;
use rusqlite::{
    params, params_from_iter, Connection, OptionalExtension, Row, Transaction, TransactionBehavior,
};

use crate::paths::{
    compare_paths, decode_os_string, decode_path, drive_root, encode_os_str, encode_path,
    is_absolute_path, path_key, path_key_prefix_range, PathRelation,
};
use crate::scan_target::{validate_target_path, ScanTarget};
use crate::scanner::{Category, Entry, Mode, ScanRequest, ScanResult, ScanScope};

const SCHEMA_VERSION: i64 = 2;
const DEFAULT_PAGE_SIZE: u32 = 100;
const SCAN_HANDOFF_VERSION: u8 = 1;
const SCAN_HANDOFF_TOKEN_HEX_LENGTH: usize = 64;

#[derive(Debug)]
pub enum IndexError {
    Sqlite(rusqlite::Error),
    Io { path: PathBuf, source: io::Error },
    UnsupportedSchema(i64),
    InvalidPathEncoding,
    InvalidSettings(&'static str),
    InvalidScanResult(&'static str),
    InvalidMonth { year: i32, month: u32 },
    OffsetTooLarge,
    ClockBeforeEpoch,
    RelativeSubtree(PathBuf),
    UnverifiedRemoval(&'static str),
}

impl fmt::Display for IndexError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(source) => write!(formatter, "SQLite index operation failed: {source}"),
            Self::Io { path, source } => write!(
                formatter,
                "Unable to prepare index directory '{}': {source}",
                path.display()
            ),
            Self::UnsupportedSchema(version) => {
                write!(
                    formatter,
                    "Unsupported index database schema version {version}."
                )
            }
            Self::InvalidPathEncoding => {
                formatter.write_str("The database contains path data that cannot be decoded.")
            }
            Self::InvalidSettings(message) => {
                write!(
                    formatter,
                    "The database contains invalid settings: {message}"
                )
            }
            Self::InvalidScanResult(message) => {
                write!(formatter, "The scan result is invalid: {message}")
            }
            Self::InvalidMonth { year, month } => {
                write!(formatter, "Invalid modified month filter: {year}-{month}.")
            }
            Self::OffsetTooLarge => formatter.write_str("The query offset is too large."),
            Self::ClockBeforeEpoch => {
                formatter.write_str("The system clock is earlier than the Unix epoch.")
            }
            Self::RelativeSubtree(path) => write!(
                formatter,
                "A relative path cannot be used to remove an indexed subtree: '{}'.",
                path.display()
            ),
            Self::UnverifiedRemoval(message) => {
                write!(
                    formatter,
                    "The missing-subtree removal was refused: {message}."
                )
            }
        }
    }
}

impl std::error::Error for IndexError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(source) => Some(source),
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for IndexError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

#[derive(Clone, Debug)]
pub struct QueryFilter {
    pub mode: Mode,
    pub search: Option<String>,
    pub category: Option<Category>,
    pub drive: Option<PathBuf>,
    pub parent_folder: Option<PathBuf>,
    pub modified_month: Option<(i32, u32)>,
    pub limit: u32,
    pub offset: u64,
}

impl QueryFilter {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            search: None,
            category: None,
            drive: None,
            parent_folder: None,
            modified_month: None,
            limit: DEFAULT_PAGE_SIZE,
            offset: 0,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QueryPage {
    pub entries: Vec<Entry>,
    pub total: u64,
}

/// A folder on the path from a matching file up to its drive root. `matching_files` counts
/// only files directly inside this folder; the tree builder rolls counts up.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FolderSummary {
    pub path: PathBuf,
    pub path_key: Vec<u8>,
    pub matching_files: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScanState {
    pub completed_at_utc_seconds: i64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RemovalReport {
    pub removed: u64,
    pub preserved_ambiguous: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ReconcileReport {
    pub removed: u64,
    pub upserted: u64,
    pub preserved_unverified: u64,
    pub preserved_ambiguous: u64,
}

pub(crate) enum ReconcileOutcome {
    Committed(ReconcileReport),
    Cancelled,
}

pub(crate) enum RemovalOutcome {
    Committed(RemovalReport),
    Cancelled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RemovalCheckpoint {
    BeforeTransaction,
    WhileLoading,
    BeforeDelete,
    AfterDelete,
    BeforeCommit,
}

pub struct Index {
    connection: Connection,
}

impl Index {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, IndexError> {
        let path = path.as_ref();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|source| IndexError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let mut connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        initialize_schema(&mut connection)?;
        Ok(Self { connection })
    }

    pub fn query(&self, filter: QueryFilter) -> Result<QueryPage, IndexError> {
        let (predicate, values) = filter_predicate(&filter)?;
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Deferred)?;
        let page = entry_page(
            &transaction,
            &predicate,
            values,
            filter.limit,
            filter.offset,
        )?;
        transaction.commit()?;
        Ok(page)
    }

    /// Returns every folder on the path from each matching file's parent up to its drive root,
    /// with the number of matching files directly inside that folder (zero for ancestors that
    /// hold only subfolders). Results are sorted by identity key.
    pub fn folder_summaries(&self, filter: &QueryFilter) -> Result<Vec<FolderSummary>, IndexError> {
        let (predicate, values) = filter_predicate(filter)?;
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Deferred)?;
        let sql = format!(
            "SELECT parent_path, MIN(full_path), COUNT(*) FROM entries WHERE {predicate} \
             GROUP BY parent_path"
        );
        let mut direct: HashMap<Vec<u8>, (PathBuf, u64)> = HashMap::new();
        {
            let mut statement = transaction.prepare(&sql)?;
            let rows = statement.query_map(params_from_iter(values.iter()), |row| {
                let parent_key: Vec<u8> = row.get(0)?;
                let sample = decode_path_sql(row, 1)?;
                let count: i64 = row.get(2)?;
                Ok((parent_key, sample, count))
            })?;
            for row in rows {
                let (parent_key, sample, count) = row?;
                let Some(folder) = sample.parent().map(Path::to_path_buf) else {
                    continue;
                };
                let count = u64::try_from(count).unwrap_or(0);
                direct.insert(parent_key, (folder, count));
            }
        }
        transaction.commit()?;

        let mut summaries: HashMap<Vec<u8>, FolderSummary> = HashMap::new();
        for (folder, count) in direct.into_values() {
            for ancestor in folder
                .ancestors()
                .filter(|ancestor| !ancestor.as_os_str().is_empty())
            {
                let key = path_key(ancestor);
                summaries
                    .entry(key.clone())
                    .or_insert_with(|| FolderSummary {
                        path: ancestor.to_path_buf(),
                        path_key: key,
                        matching_files: 0,
                    });
            }
            let key = path_key(&folder);
            if let Some(summary) = summaries.get_mut(&key) {
                summary.matching_files += count;
            }
        }
        let mut summaries: Vec<FolderSummary> = summaries.into_values().collect();
        summaries.sort_by(|left, right| left.path_key.cmp(&right.path_key));
        Ok(summaries)
    }

    /// Returns one page of files directly inside `folder` that match `filter`. Subfolder files
    /// are excluded; subfolders come from [`Index::folder_summaries`].
    pub fn folder_children(
        &self,
        filter: &QueryFilter,
        folder: &Path,
    ) -> Result<QueryPage, IndexError> {
        let (mut predicate, mut values) = filter_predicate(filter)?;
        predicate.push_str(" AND parent_path = ?");
        values.push(Value::Blob(path_key(folder)));
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Deferred)?;
        let page = entry_page(
            &transaction,
            &predicate,
            values,
            filter.limit,
            filter.offset,
        )?;
        transaction.commit()?;
        Ok(page)
    }

    pub fn reconcile(&mut self, result: ScanResult) -> Result<ReconcileReport, IndexError> {
        match self.reconcile_ref(&result, || false)? {
            ReconcileOutcome::Committed(report) => Ok(report),
            ReconcileOutcome::Cancelled => {
                unreachable!("non-cancellable reconciliation reported cancellation")
            }
        }
    }

    pub(crate) fn reconcile_ref<F>(
        &mut self,
        result: &ScanResult,
        cancellation_requested: F,
    ) -> Result<ReconcileOutcome, IndexError>
    where
        F: FnOnce() -> bool,
    {
        if result.entries.iter().any(|entry| {
            entry.mode != result.mode
                || matches!(
                    (entry.mode, entry.category),
                    (Mode::Media, Category::Document)
                        | (Mode::Docs, Category::Image | Category::Video)
                )
        }) {
            return Err(IndexError::InvalidScanResult(
                "an entry has a mode or category that does not match the scan",
            ));
        }
        let transaction = self.connection.transaction()?;
        let old_entries = load_mode_paths(&transaction, result.mode)?;
        let mut report = ReconcileReport::default();

        for (path_key, full_path, parent_path) in old_entries {
            match protection_by_unverified(&full_path, &parent_path, &result.unverified_paths) {
                UnverifiedProtection::Contained => {
                    report.preserved_unverified += 1;
                    continue;
                }
                UnverifiedProtection::Ambiguous => {
                    report.preserved_ambiguous += 1;
                    continue;
                }
                UnverifiedProtection::None => {}
            }

            let fully_verified = result
                .verified_directories
                .iter()
                .any(|directory| compare_paths(&parent_path, directory) == PathRelation::Equal);
            if !fully_verified {
                if result.verified_directories.iter().any(|directory| {
                    compare_paths(&parent_path, directory) == PathRelation::Ambiguous
                }) {
                    report.preserved_ambiguous += 1;
                }
                continue;
            }

            transaction.execute(
                "DELETE FROM entries WHERE mode = ?1 AND path_key = ?2",
                params![mode_key(result.mode), path_key],
            )?;
            report.removed += 1;
        }

        for entry in &result.entries {
            insert_entry(&transaction, entry)?;
            report.upserted += 1;
        }

        if !result.verified_directories.is_empty() {
            let completed_at = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| IndexError::ClockBeforeEpoch)?
                .as_secs();
            let completed_at =
                i64::try_from(completed_at).map_err(|_| IndexError::ClockBeforeEpoch)?;
            transaction.execute(
                "INSERT INTO mode_scan_state (mode, completed_at_utc_seconds) VALUES (?1, ?2) \
                 ON CONFLICT(mode) DO UPDATE SET completed_at_utc_seconds = excluded.completed_at_utc_seconds",
                params![mode_key(result.mode), completed_at],
            )?;
        }
        if cancellation_requested() {
            transaction.rollback()?;
            return Ok(ReconcileOutcome::Cancelled);
        }
        transaction.commit()?;
        Ok(ReconcileOutcome::Committed(report))
    }

    /// `verified_drive` must be a drive root such as `C:\`. Nothing is deleted if the
    /// arguments are not verifiably consistent.
    pub fn remove_missing_subtree(
        &mut self,
        missing_path: impl AsRef<Path>,
        verified_parent: impl AsRef<Path>,
        verified_drive: impl AsRef<Path>,
    ) -> Result<RemovalReport, IndexError> {
        match self.remove_missing_subtree_ref(
            missing_path,
            verified_parent,
            verified_drive,
            |_| false,
        )? {
            RemovalOutcome::Committed(report) => Ok(report),
            RemovalOutcome::Cancelled => {
                unreachable!("non-cancellable subtree removal reported cancellation")
            }
        }
    }

    pub(crate) fn remove_missing_subtree_ref<F>(
        &mut self,
        missing_path: impl AsRef<Path>,
        verified_parent: impl AsRef<Path>,
        verified_drive: impl AsRef<Path>,
        mut cancellation_requested: F,
    ) -> Result<RemovalOutcome, IndexError>
    where
        F: FnMut(RemovalCheckpoint) -> bool,
    {
        let missing_path = missing_path.as_ref();
        let verified_parent = verified_parent.as_ref();
        let verified_drive = verified_drive.as_ref();
        for path in [missing_path, verified_parent, verified_drive] {
            if !is_absolute_path(path) {
                return Err(IndexError::RelativeSubtree(path.to_path_buf()));
            }
        }
        if compare_paths(missing_path, verified_parent) != PathRelation::Descendant {
            return Err(IndexError::UnverifiedRemoval(
                "the missing path is not strictly inside the verified parent",
            ));
        }
        if compare_paths(&drive_root(missing_path), verified_drive) != PathRelation::Equal {
            return Err(IndexError::UnverifiedRemoval(
                "the missing path is not on the verified drive",
            ));
        }
        if cancellation_requested(RemovalCheckpoint::BeforeTransaction) {
            return Ok(RemovalOutcome::Cancelled);
        }

        let transaction = self.connection.transaction()?;
        let mut statement = transaction.prepare("SELECT mode, path_key, full_path FROM entries")?;
        let mut candidates = Vec::new();
        let mut cancelled_while_loading = false;
        {
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Vec<u8>>(1)?,
                    row.get::<_, Vec<u8>>(2)?,
                ))
            })?;
            for row in rows {
                let (mode, key, encoded_path) = row?;
                let indexed_path =
                    decode_path(&encoded_path).map_err(|_| IndexError::InvalidPathEncoding)?;
                candidates.push((mode, key, indexed_path));
                if cancellation_requested(RemovalCheckpoint::WhileLoading) {
                    cancelled_while_loading = true;
                    break;
                }
            }
        }
        drop(statement);
        if cancelled_while_loading {
            transaction.rollback()?;
            return Ok(RemovalOutcome::Cancelled);
        }

        let mut report = RemovalReport::default();
        for (mode, key, indexed_path) in candidates {
            if cancellation_requested(RemovalCheckpoint::BeforeDelete) {
                transaction.rollback()?;
                return Ok(RemovalOutcome::Cancelled);
            }
            match compare_paths(&indexed_path, missing_path) {
                PathRelation::Ancestor | PathRelation::Disjoint => continue,
                PathRelation::Ambiguous => {
                    report.preserved_ambiguous += 1;
                    continue;
                }
                PathRelation::Equal | PathRelation::Descendant => {}
            }
            let verified = compare_paths(&indexed_path, verified_parent)
                == PathRelation::Descendant
                && compare_paths(&drive_root(&indexed_path), verified_drive) == PathRelation::Equal;
            if !verified {
                report.preserved_ambiguous += 1;
                continue;
            }
            transaction.execute(
                "DELETE FROM entries WHERE mode = ?1 AND path_key = ?2",
                params![mode, key],
            )?;
            report.removed += 1;
            if cancellation_requested(RemovalCheckpoint::AfterDelete) {
                transaction.rollback()?;
                return Ok(RemovalOutcome::Cancelled);
            }
        }
        if cancellation_requested(RemovalCheckpoint::BeforeCommit) {
            transaction.rollback()?;
            return Ok(RemovalOutcome::Cancelled);
        }
        transaction.commit()?;
        Ok(RemovalOutcome::Committed(report))
    }

    pub fn consent_given(&self) -> Result<bool, IndexError> {
        read_consent_given(&self.connection)
    }

    pub fn set_consent_given(&mut self, consent_given: bool) -> Result<(), IndexError> {
        self.connection.execute(
            "INSERT INTO settings (key, value) VALUES ('consent_given', ?1) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![vec![u8::from(consent_given)]],
        )?;
        Ok(())
    }

    pub fn scan_target(&self) -> Result<Option<ScanTarget>, IndexError> {
        let value: Option<Vec<u8>> = self
            .connection
            .query_row(
                "SELECT value FROM settings WHERE key = 'scan_target'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        value.map(|bytes| decode_scan_target(&bytes)).transpose()
    }

    pub fn set_scan_target(&mut self, target: &ScanTarget) -> Result<(), IndexError> {
        let encoded = encode_scan_target(target)?;
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "INSERT INTO settings (key, value) VALUES ('scan_target', ?1) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![encoded],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn save_scan_handoff(
        &mut self,
        token: &str,
        requester_sid: &str,
        request: &ScanRequest,
    ) -> Result<(), IndexError> {
        validate_scan_handoff_token(token)?;
        validate_requester_sid(requester_sid)?;
        let encoded = encode_scan_handoff(requester_sid, request)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !read_consent_given(&transaction)? {
            return Err(IndexError::InvalidSettings(
                "scan handoff requires saved local-indexing consent",
            ));
        }
        transaction.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)",
            params![scan_handoff_setting_key(token), encoded],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn consume_scan_handoff(
        &mut self,
        token: &str,
        command_line_sid: &str,
        elevated_process_sid: &str,
    ) -> Result<ScanRequest, IndexError> {
        validate_scan_handoff_token(token)?;
        validate_requester_sid(command_line_sid)?;
        validate_requester_sid(elevated_process_sid)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value: Option<Vec<u8>> = transaction
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![scan_handoff_setting_key(token)],
                |row| row.get(0),
            )
            .optional()?;
        let value = value.ok_or(IndexError::InvalidSettings(
            "scan handoff token is missing or already consumed",
        ))?;
        let (stored_sid, request) = decode_scan_handoff(&value)?;
        if stored_sid != command_line_sid || stored_sid != elevated_process_sid {
            return Err(IndexError::InvalidSettings(
                "scan handoff requester does not match the current user",
            ));
        }
        if !read_consent_given(&transaction)? {
            return Err(IndexError::InvalidSettings(
                "scan handoff requires saved local-indexing consent",
            ));
        }
        transaction.execute(
            "DELETE FROM settings WHERE key = ?1",
            params![scan_handoff_setting_key(token)],
        )?;
        transaction.commit()?;
        Ok(request)
    }

    pub fn discard_scan_handoff(&mut self, token: &str) -> Result<bool, IndexError> {
        validate_scan_handoff_token(token)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let removed = transaction.execute(
            "DELETE FROM settings WHERE key = ?1",
            params![scan_handoff_setting_key(token)],
        )?;
        transaction.commit()?;
        Ok(removed == 1)
    }

    pub fn selected_drives(&self) -> Result<Vec<PathBuf>, IndexError> {
        let value: Option<Vec<u8>> = self
            .connection
            .query_row(
                "SELECT value FROM settings WHERE key = 'selected_drives'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        value
            .map(|bytes| decode_path_list(&bytes))
            .transpose()
            .map(|paths| paths.unwrap_or_default())
    }

    pub fn set_selected_drives(&mut self, drives: &[PathBuf]) -> Result<(), IndexError> {
        let encoded = encode_selected_drives(drives)?;
        self.connection.execute(
            "INSERT INTO settings (key, value) VALUES ('selected_drives', ?1) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![encoded],
        )?;
        Ok(())
    }

    pub fn set_consent_and_selected_drives(
        &mut self,
        consent_given: bool,
        drives: &[PathBuf],
    ) -> Result<(), IndexError> {
        let encoded_drives = encode_selected_drives(drives)?;
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "INSERT INTO settings (key, value) VALUES ('selected_drives', ?1) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![encoded_drives],
        )?;
        transaction.execute(
            "INSERT INTO settings (key, value) VALUES ('consent_given', ?1) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![vec![u8::from(consent_given)]],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn scan_state(&self, mode: Mode) -> Result<Option<ScanState>, IndexError> {
        let timestamp: Option<i64> = self
            .connection
            .query_row(
                "SELECT completed_at_utc_seconds FROM mode_scan_state WHERE mode = ?1",
                params![mode_key(mode)],
                |row| row.get(0),
            )
            .optional()?;
        Ok(timestamp.map(|completed_at_utc_seconds| ScanState {
            completed_at_utc_seconds,
        }))
    }
}

fn encode_selected_drives(drives: &[PathBuf]) -> Result<Vec<u8>, IndexError> {
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for drive in drives {
        if seen.insert(path_key(drive)) {
            unique.push(drive);
        }
    }
    encode_path_list(&unique)
}

fn encode_scan_target(target: &ScanTarget) -> Result<Vec<u8>, IndexError> {
    match target {
        ScanTarget::All => Ok(vec![0]),
        ScanTarget::Custom(path) => {
            validate_target_path(path).map_err(|_| {
                IndexError::InvalidSettings(
                    "custom scan target must be absolute and contain no parent components",
                )
            })?;
            let mut bytes = vec![1];
            bytes.extend(encode_path(path));
            Ok(bytes)
        }
    }
}

fn scan_handoff_setting_key(token: &str) -> String {
    format!("pending_scan_handoff:{token}")
}

fn validate_scan_handoff_token(token: &str) -> Result<(), IndexError> {
    if token.len() == SCAN_HANDOFF_TOKEN_HEX_LENGTH
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        Ok(())
    } else {
        Err(IndexError::InvalidSettings(
            "scan handoff token must be 256-bit lowercase hexadecimal",
        ))
    }
}

fn validate_requester_sid(sid: &str) -> Result<(), IndexError> {
    let mut parts = sid.split('-');
    let valid_header = parts.next() == Some("S") && parts.next() == Some("1");
    let authority = parts
        .next()
        .and_then(|part| canonical_decimal(part, 0x0000_ffff_ffff_ffff));
    let sub_authorities: Vec<_> = parts.collect();
    let valid_sub_authorities = (1..=15).contains(&sub_authorities.len())
        && sub_authorities
            .iter()
            .all(|part| canonical_decimal(part, u32::MAX as u64).is_some());
    if valid_header && authority.is_some() && valid_sub_authorities {
        Ok(())
    } else {
        Err(IndexError::InvalidSettings(
            "scan handoff requester SID is not canonical",
        ))
    }
}

fn canonical_decimal(value: &str, maximum: u64) -> Option<u64> {
    if value.is_empty()
        || (value.len() > 1 && value.starts_with('0'))
        || !value.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    value
        .parse::<u64>()
        .ok()
        .filter(|number| *number <= maximum)
}

fn encode_scan_handoff(requester_sid: &str, request: &ScanRequest) -> Result<Vec<u8>, IndexError> {
    if request.scopes.is_empty() {
        return Err(IndexError::InvalidSettings(
            "scan handoff must contain at least one recursive scope",
        ));
    }

    let mut bytes = vec![SCAN_HANDOFF_VERSION];
    append_length_prefixed(&mut bytes, requester_sid.as_bytes())?;
    bytes.push(match request.mode {
        Mode::Media => 0,
        Mode::Docs => 1,
    });
    let scope_count = u32::try_from(request.scopes.len())
        .map_err(|_| IndexError::InvalidSettings("scan handoff contains too many scopes"))?;
    bytes.extend_from_slice(&scope_count.to_le_bytes());
    for scope in &request.scopes {
        let ScanScope::Recursive(path) = scope else {
            return Err(IndexError::InvalidSettings(
                "scan handoff only accepts recursive scopes",
            ));
        };
        validate_target_path(path).map_err(|_| {
            IndexError::InvalidSettings(
                "scan handoff paths must be absolute and contain no parent components",
            )
        })?;
        bytes.push(1);
        append_length_prefixed(&mut bytes, &encode_path(path))?;
    }
    Ok(bytes)
}

fn append_length_prefixed(bytes: &mut Vec<u8>, value: &[u8]) -> Result<(), IndexError> {
    let length = u32::try_from(value.len())
        .map_err(|_| IndexError::InvalidSettings("scan handoff field is too large"))?;
    bytes.extend_from_slice(&length.to_le_bytes());
    bytes.extend_from_slice(value);
    Ok(())
}

fn decode_scan_handoff(bytes: &[u8]) -> Result<(String, ScanRequest), IndexError> {
    let mut cursor = 0;
    if take_bytes(bytes, &mut cursor, 1)?[0] != SCAN_HANDOFF_VERSION {
        return Err(IndexError::InvalidSettings(
            "scan handoff version is unsupported",
        ));
    }
    let sid_bytes = take_length_prefixed(bytes, &mut cursor)?;
    let requester_sid = std::str::from_utf8(sid_bytes)
        .map_err(|_| IndexError::InvalidSettings("scan handoff SID is malformed"))?
        .to_owned();
    validate_requester_sid(&requester_sid)?;
    let mode = match take_bytes(bytes, &mut cursor, 1)?[0] {
        0 => Mode::Media,
        1 => Mode::Docs,
        _ => {
            return Err(IndexError::InvalidSettings(
                "scan handoff mode is malformed",
            ))
        }
    };
    let count = u32::from_le_bytes(
        take_bytes(bytes, &mut cursor, 4)?
            .try_into()
            .map_err(|_| IndexError::InvalidSettings("scan handoff scope count is malformed"))?,
    ) as usize;
    if count == 0 || count > bytes.len().saturating_sub(cursor) / 5 {
        return Err(IndexError::InvalidSettings(
            "scan handoff scope count is malformed",
        ));
    }

    let mut scopes = Vec::with_capacity(count);
    for _ in 0..count {
        if take_bytes(bytes, &mut cursor, 1)?[0] != 1 {
            return Err(IndexError::InvalidSettings(
                "scan handoff contains a non-recursive scope",
            ));
        }
        let path_bytes = take_length_prefixed(bytes, &mut cursor)?;
        let path = decode_path(path_bytes).map_err(|_| IndexError::InvalidPathEncoding)?;
        validate_target_path(&path).map_err(|_| {
            IndexError::InvalidSettings(
                "scan handoff paths must be absolute and contain no parent components",
            )
        })?;
        scopes.push(ScanScope::Recursive(path));
    }
    if cursor != bytes.len() {
        return Err(IndexError::InvalidSettings(
            "scan handoff contains trailing data",
        ));
    }
    Ok((requester_sid, ScanRequest { mode, scopes }))
}

fn take_bytes<'a>(
    bytes: &'a [u8],
    cursor: &mut usize,
    length: usize,
) -> Result<&'a [u8], IndexError> {
    let end = (*cursor)
        .checked_add(length)
        .filter(|end| *end <= bytes.len())
        .ok_or(IndexError::InvalidSettings("scan handoff is truncated"))?;
    let value = &bytes[*cursor..end];
    *cursor = end;
    Ok(value)
}

fn take_length_prefixed<'a>(bytes: &'a [u8], cursor: &mut usize) -> Result<&'a [u8], IndexError> {
    let length = u32::from_le_bytes(
        take_bytes(bytes, cursor, 4)?
            .try_into()
            .map_err(|_| IndexError::InvalidSettings("scan handoff field is malformed"))?,
    ) as usize;
    take_bytes(bytes, cursor, length)
}

fn read_consent_given(connection: &Connection) -> Result<bool, IndexError> {
    let value: Option<Vec<u8>> = connection
        .query_row(
            "SELECT value FROM settings WHERE key = 'consent_given'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    match value.as_deref() {
        None => Ok(false),
        Some(bytes) if bytes.len() == 1 && bytes[0] == 0 => Ok(false),
        Some(bytes) if bytes.len() == 1 && bytes[0] == 1 => Ok(true),
        Some(_) => Err(IndexError::InvalidSettings(
            "consent flag must be a single zero or one byte",
        )),
    }
}

fn decode_scan_target(bytes: &[u8]) -> Result<ScanTarget, IndexError> {
    match bytes.first() {
        Some(&0) if bytes.len() == 1 => Ok(ScanTarget::All),
        Some(&0) => Err(IndexError::InvalidSettings(
            "all scan target contains trailing data",
        )),
        Some(&1) => {
            let path = decode_path(&bytes[1..]).map_err(|_| IndexError::InvalidPathEncoding)?;
            validate_target_path(&path).map_err(|_| {
                IndexError::InvalidSettings(
                    "custom scan target must be absolute and contain no parent components",
                )
            })?;
            Ok(ScanTarget::Custom(path))
        }
        _ => Err(IndexError::InvalidSettings("unknown scan target encoding")),
    }
}

fn initialize_schema(connection: &mut Connection) -> Result<(), IndexError> {
    let version = user_version(connection)?;
    if version > SCHEMA_VERSION {
        return Err(IndexError::UnsupportedSchema(version));
    }
    if version == SCHEMA_VERSION {
        return Ok(());
    }

    // Immediate locks the database before the version is re-read, so concurrent openers cannot
    // both run a migration. Dropping the transaction on any error rolls the database back.
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match user_version(&transaction)? {
        0 => create_schema(&transaction)?,
        1 => migrate_v1_to_v2(&transaction)?,
        SCHEMA_VERSION => return Ok(()),
        other => return Err(IndexError::UnsupportedSchema(other)),
    }
    transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    transaction.commit()?;
    Ok(())
}

fn user_version(connection: &Connection) -> Result<i64, IndexError> {
    Ok(connection.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

/// Rekeys every v1 row from its preserved `full_path`. Version 1 stored raw path encodings as
/// identities, so stale rows are rebuilt with `path_key`. Rows are replayed in `full_path` order,
/// so when several old rows share one identity, the last one in that order wins deterministically.
fn migrate_v1_to_v2(transaction: &Transaction<'_>) -> Result<(), IndexError> {
    let entries: Vec<Entry> = {
        let mut statement = transaction.prepare(
            "SELECT full_path, file_name, extension, size_bytes, modified_timestamp, category, mode \
             FROM entries ORDER BY full_path ASC",
        )?;
        let rows = statement.query_map([], entry_from_row)?;
        rows.collect::<rusqlite::Result<Vec<Entry>>>()?
    };
    transaction.execute("DELETE FROM entries", [])?;
    for entry in &entries {
        insert_entry(transaction, entry)?;
    }
    Ok(())
}

fn create_schema(transaction: &Transaction<'_>) -> Result<(), IndexError> {
    transaction.execute_batch(
        "CREATE TABLE entries (
             mode TEXT NOT NULL CHECK (mode IN ('media', 'docs')),
             path_key BLOB NOT NULL,
             full_path BLOB NOT NULL,
             path_search TEXT NOT NULL,
             file_name BLOB NOT NULL,
             file_name_search TEXT NOT NULL,
             extension TEXT NOT NULL,
             extension_search TEXT NOT NULL,
             parent_path BLOB NOT NULL,
             parent_search TEXT NOT NULL,
             drive_path BLOB NOT NULL,
             size_bytes INTEGER NOT NULL,
             modified_timestamp INTEGER NOT NULL,
             category TEXT NOT NULL CHECK (category IN ('image', 'video', 'document')),
             PRIMARY KEY (mode, path_key)
         ) WITHOUT ROWID;
         CREATE INDEX entries_mode_name ON entries(mode, file_name_search);
         CREATE INDEX entries_mode_extension ON entries(mode, extension_search);
         CREATE INDEX entries_mode_category ON entries(mode, category);
         CREATE INDEX entries_mode_parent ON entries(mode, parent_path);
         CREATE INDEX entries_mode_drive ON entries(mode, drive_path);
         CREATE INDEX entries_mode_modified ON entries(mode, modified_timestamp);
         CREATE INDEX entries_path_order ON entries(path_key);
         CREATE TABLE settings (
             key TEXT PRIMARY KEY NOT NULL,
             value BLOB NOT NULL
         ) WITHOUT ROWID;
         CREATE TABLE mode_scan_state (
             mode TEXT PRIMARY KEY NOT NULL CHECK (mode IN ('media', 'docs')),
             completed_at_utc_seconds INTEGER NOT NULL
         ) WITHOUT ROWID;",
    )?;
    Ok(())
}

fn insert_entry(transaction: &Transaction<'_>, entry: &Entry) -> Result<(), IndexError> {
    let key = path_key(&entry.full_path);
    let full_path = encode_path(&entry.full_path);
    let path_search = entry.full_path.to_string_lossy().to_lowercase();
    let file_name_search = entry.file_name.to_string_lossy().to_lowercase();
    let extension_search = entry.extension.to_lowercase();
    let parent_path = path_key(&entry.parent_folder);
    let parent_search = entry.parent_folder.to_string_lossy().to_lowercase();
    let drive_path = path_key(&entry.drive);

    transaction.execute(
        "INSERT INTO entries (
             mode, path_key, full_path, path_search, file_name, file_name_search,
             extension, extension_search, parent_path, parent_search, drive_path,
             size_bytes, modified_timestamp, category
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT(mode, path_key) DO UPDATE SET
             full_path = excluded.full_path,
             path_search = excluded.path_search,
             file_name = excluded.file_name,
             file_name_search = excluded.file_name_search,
             extension = excluded.extension,
             extension_search = excluded.extension_search,
             parent_path = excluded.parent_path,
             parent_search = excluded.parent_search,
             drive_path = excluded.drive_path,
             size_bytes = excluded.size_bytes,
             modified_timestamp = excluded.modified_timestamp,
             category = excluded.category",
        params![
            mode_key(entry.mode),
            key,
            full_path,
            path_search,
            encode_os_str(&entry.file_name),
            file_name_search,
            entry.extension,
            extension_search,
            parent_path,
            parent_search,
            drive_path,
            i64::try_from(entry.size_bytes).map_err(|_| {
                IndexError::InvalidScanResult("file size exceeds SQLite's integer range")
            })?,
            entry.modified_timestamp,
            category_key(entry.category),
        ],
    )?;
    Ok(())
}

fn load_mode_paths(
    transaction: &Transaction<'_>,
    mode: Mode,
) -> Result<Vec<(Vec<u8>, PathBuf, PathBuf)>, IndexError> {
    // parent_path holds an identity key, so the parent is derived from the decoded full_path.
    let mut statement =
        transaction.prepare("SELECT path_key, full_path FROM entries WHERE mode = ?1")?;
    let rows = statement.query_map(params![mode_key(mode)], |row| {
        Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?))
    })?;
    let mut entries = Vec::new();
    for row in rows {
        let (key, full_path) = row?;
        let full_path = decode_path(&full_path).map_err(|_| IndexError::InvalidPathEncoding)?;
        let parent = full_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        entries.push((key, full_path, parent));
    }
    Ok(entries)
}

enum UnverifiedProtection {
    None,
    Contained,
    Ambiguous,
}

fn protection_by_unverified(
    full_path: &Path,
    parent: &Path,
    unverified: &[PathBuf],
) -> UnverifiedProtection {
    let mut ambiguous = false;
    for path in unverified {
        match compare_paths(full_path, path) {
            PathRelation::Equal | PathRelation::Descendant => {
                return UnverifiedProtection::Contained
            }
            PathRelation::Ambiguous => ambiguous = true,
            PathRelation::Ancestor | PathRelation::Disjoint => {}
        }
        if compare_paths(parent, path) == PathRelation::Ambiguous {
            ambiguous = true;
        }
    }
    if ambiguous {
        UnverifiedProtection::Ambiguous
    } else {
        UnverifiedProtection::None
    }
}

fn filter_predicate(filter: &QueryFilter) -> Result<(String, Vec<Value>), IndexError> {
    if let Some((year, month)) = filter.modified_month {
        if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
            return Err(IndexError::InvalidMonth { year, month });
        }
    }

    let mut clauses = vec!["mode = ?".to_owned()];
    let mut values = vec![Value::Text(mode_key(filter.mode).to_owned())];

    if let Some(search) = filter.search.as_deref().filter(|text| !text.is_empty()) {
        clauses.push(
            "(instr(file_name_search, ?) > 0 OR instr(extension_search, ?) > 0 \
             OR instr(path_search, ?) > 0)"
                .to_owned(),
        );
        let search = search.to_lowercase();
        values.push(Value::Text(search.clone()));
        values.push(Value::Text(search.clone()));
        values.push(Value::Text(search));
    }

    if let Some(category) = filter.category {
        clauses.push("category = ?".to_owned());
        values.push(Value::Text(category_key(category).to_owned()));
    }

    if let Some(drive) = filter.drive.as_deref() {
        clauses.push("drive_path = ?".to_owned());
        values.push(Value::Blob(path_key(drive)));
    }

    if let Some(parent) = filter.parent_folder.as_deref() {
        let (lower, upper) = path_key_prefix_range(parent);
        clauses.push("path_key >= ? AND path_key < ?".to_owned());
        values.push(Value::Blob(lower));
        values.push(Value::Blob(upper));
    }

    if let Some((year, month)) = filter.modified_month {
        clauses
            .push("strftime('%Y-%m', modified_timestamp, 'unixepoch', 'localtime') = ?".to_owned());
        values.push(Value::Text(format!("{year:04}-{month:02}")));
    }

    Ok((clauses.join(" AND "), values))
}

fn entry_page(
    transaction: &Transaction<'_>,
    predicate: &str,
    values: Vec<Value>,
    limit: u32,
    offset: u64,
) -> Result<QueryPage, IndexError> {
    let count_sql = format!("SELECT COUNT(*) FROM entries WHERE {predicate}");
    let total: i64 = transaction.query_row(&count_sql, params_from_iter(values.iter()), |row| {
        row.get(0)
    })?;

    let offset = i64::try_from(offset).map_err(|_| IndexError::OffsetTooLarge)?;
    let mut page_values = values;
    page_values.push(Value::Integer(i64::from(limit)));
    page_values.push(Value::Integer(offset));
    let query_sql = format!(
        "SELECT full_path, file_name, extension, size_bytes, modified_timestamp, category, mode \
         FROM entries WHERE {predicate} ORDER BY path_key ASC LIMIT ? OFFSET ?"
    );
    let mut entries = Vec::new();
    {
        let mut statement = transaction.prepare(&query_sql)?;
        let rows = statement.query_map(params_from_iter(page_values.iter()), entry_from_row)?;
        for row in rows {
            entries.push(row?);
        }
    }
    Ok(QueryPage {
        entries,
        total: total as u64,
    })
}

fn entry_from_row(row: &Row<'_>) -> rusqlite::Result<Entry> {
    let full_path = decode_path_sql(row, 0)?;
    let file_name = decode_os_string_sql(row, 1)?;
    let extension: String = row.get(2)?;
    // Parent and drive are derived from the stored display path so they keep original case;
    // the parent_path/drive_path columns hold case-folded identity keys only.
    let parent_folder = full_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let drive = drive_root(&full_path);
    let size_bytes: i64 = row.get(3)?;
    let category = parse_category(row, 5)?;
    let mode = parse_mode(row, 6)?;
    Ok(Entry {
        full_path,
        file_name,
        extension,
        parent_folder,
        drive,
        size_bytes: u64::try_from(size_bytes).map_err(|_| {
            rusqlite::Error::FromSqlConversionFailure(
                3,
                rusqlite::types::Type::Integer,
                Box::new(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "negative file size stored in index",
                )),
            )
        })?,
        modified_timestamp: row.get(4)?,
        category,
        mode,
    })
}

fn decode_path_sql(row: &Row<'_>, index: usize) -> rusqlite::Result<PathBuf> {
    let bytes: Vec<u8> = row.get(index)?;
    decode_path(&bytes).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Blob,
            Box::new(error),
        )
    })
}

fn decode_os_string_sql(row: &Row<'_>, index: usize) -> rusqlite::Result<std::ffi::OsString> {
    let bytes: Vec<u8> = row.get(index)?;
    decode_os_string(&bytes).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Blob,
            Box::new(error),
        )
    })
}

fn parse_category(row: &Row<'_>, index: usize) -> rusqlite::Result<Category> {
    match row.get::<_, String>(index)?.as_str() {
        "image" => Ok(Category::Image),
        "video" => Ok(Category::Video),
        "document" => Ok(Category::Document),
        _ => Err(rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Text,
            Box::new(io::Error::new(
                io::ErrorKind::InvalidData,
                "unknown category in index",
            )),
        )),
    }
}

fn parse_mode(row: &Row<'_>, index: usize) -> rusqlite::Result<Mode> {
    match row.get::<_, String>(index)?.as_str() {
        "media" => Ok(Mode::Media),
        "docs" => Ok(Mode::Docs),
        _ => Err(rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Text,
            Box::new(io::Error::new(
                io::ErrorKind::InvalidData,
                "unknown mode in index",
            )),
        )),
    }
}

fn encode_path_list(paths: &[&PathBuf]) -> Result<Vec<u8>, IndexError> {
    let count = u32::try_from(paths.len())
        .map_err(|_| IndexError::InvalidSettings("too many selected drives"))?;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&count.to_le_bytes());
    for path in paths {
        let encoded = encode_path(path);
        let length = u32::try_from(encoded.len())
            .map_err(|_| IndexError::InvalidSettings("selected drive path is too long"))?;
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(&encoded);
    }
    Ok(bytes)
}

fn decode_path_list(bytes: &[u8]) -> Result<Vec<PathBuf>, IndexError> {
    if bytes.len() < 4 {
        return Err(IndexError::InvalidSettings(
            "selected drive list is truncated",
        ));
    }
    let count = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    if count > (bytes.len() - 4) / 5 {
        return Err(IndexError::InvalidSettings(
            "selected drive count exceeds the stored path data",
        ));
    }
    let mut offset = 4;
    let mut paths = Vec::with_capacity(count);
    for _ in 0..count {
        let length_bytes = bytes
            .get(offset..offset + 4)
            .ok_or(IndexError::InvalidSettings(
                "selected drive path length is truncated",
            ))?;
        let length = u32::from_le_bytes(length_bytes.try_into().unwrap()) as usize;
        offset += 4;
        let encoded = bytes
            .get(offset..offset + length)
            .ok_or(IndexError::InvalidSettings(
                "selected drive path is truncated",
            ))?;
        offset += length;
        paths.push(decode_path(encoded).map_err(|_| IndexError::InvalidPathEncoding)?);
    }
    if offset != bytes.len() {
        return Err(IndexError::InvalidSettings(
            "selected drive list contains trailing data",
        ));
    }
    Ok(paths)
}

fn mode_key(mode: Mode) -> &'static str {
    match mode {
        Mode::Media => "media",
        Mode::Docs => "docs",
    }
}

fn category_key(category: Category) -> &'static str {
    match category {
        Category::Image => "image",
        Category::Video => "video",
        Category::Document => "document",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn removal_test_entry(path: &Path, mode: Mode, category: Category) -> Entry {
        Entry {
            full_path: path.to_path_buf(),
            file_name: path.file_name().unwrap().to_os_string(),
            extension: path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            parent_folder: path.parent().unwrap().to_path_buf(),
            drive: drive_root(path),
            size_bytes: 1,
            modified_timestamp: 1_700_000_000,
            category,
            mode,
        }
    }

    fn removal_test_scan(mode: Mode, entries: Vec<Entry>, directory: PathBuf) -> ScanResult {
        ScanResult {
            mode,
            entries,
            verified_directories: vec![directory],
            unverified_paths: Vec::new(),
            warnings: Vec::new(),
        }
    }

    #[test]
    fn cancellation_after_delete_rolls_back_subtree_and_scan_state() {
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("index.sqlite");
        let missing_folder = directory.path().join("Gone");
        let media_path = missing_folder.join("photo.jpg");
        let docs_path = missing_folder.join("report.pdf");
        let mut index = Index::open(&database).unwrap();
        index
            .reconcile(removal_test_scan(
                Mode::Media,
                vec![removal_test_entry(
                    &media_path,
                    Mode::Media,
                    Category::Image,
                )],
                missing_folder.clone(),
            ))
            .unwrap();
        index
            .reconcile(removal_test_scan(
                Mode::Docs,
                vec![removal_test_entry(
                    &docs_path,
                    Mode::Docs,
                    Category::Document,
                )],
                missing_folder.clone(),
            ))
            .unwrap();
        let media_state = index.scan_state(Mode::Media).unwrap();
        let docs_state = index.scan_state(Mode::Docs).unwrap();
        drop(index);

        let mut index = Index::open(&database).unwrap();
        let outcome = index
            .remove_missing_subtree_ref(
                &missing_folder,
                directory.path(),
                drive_root(directory.path()),
                |checkpoint| checkpoint == RemovalCheckpoint::AfterDelete,
            )
            .unwrap();
        assert!(matches!(outcome, RemovalOutcome::Cancelled));
        drop(index);

        let index = Index::open(&database).unwrap();
        assert_eq!(
            index
                .query(QueryFilter::new(Mode::Media))
                .unwrap()
                .entries
                .into_iter()
                .map(|entry| entry.full_path)
                .collect::<Vec<_>>(),
            vec![media_path]
        );
        assert_eq!(
            index
                .query(QueryFilter::new(Mode::Docs))
                .unwrap()
                .entries
                .into_iter()
                .map(|entry| entry.full_path)
                .collect::<Vec<_>>(),
            vec![docs_path]
        );
        assert_eq!(index.scan_state(Mode::Media).unwrap(), media_state);
        assert_eq!(index.scan_state(Mode::Docs).unwrap(), docs_state);
    }
}
