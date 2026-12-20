use std::path::PathBuf;

/// Every failure the engine reports. The UI maps each kind to one plain sentence and one action button;
/// the `Display` text is the technical detail behind "Show details".
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the game is running: {0}")]
    GameRunning(String),
    #[error("no internet or the server could not be reached: {0}")]
    Network(String),
    #[error("download did not match: expected {expected}, got {actual}")]
    HashMismatch { expected: String, actual: String },
    #[error("download has the wrong size: expected {expected} bytes, got {actual}")]
    SizeMismatch { expected: u64, actual: u64 },
    #[error("the mod list's signature is missing or wrong")]
    BadSignature,
    #[error("unsafe archive: {0}")]
    UnsafeArchive(String),
    #[error("invalid registry entry: {0}")]
    Invalid(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("{0}")]
    ManagedElsewhere(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("the disk is full")]
    DiskFull,
    #[error("no permission to write to {0}")]
    ReadOnly(PathBuf),
    #[error("folder not found: {0}")]
    FolderMissing(PathBuf),
    #[error("{0}")]
    Other(String),
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
    #[error("bad JSON in {context}: {source}")]
    Json {
        context: String,
        #[source]
        source: serde_json::Error,
    },
}

impl Error {
    /// A short machine-readable kind the UI uses to choose its message and button.
    pub fn kind(&self) -> &'static str {
        match self {
            Error::GameRunning(_) => "game_running",
            Error::Network(_) => "network",
            Error::HashMismatch { .. } | Error::SizeMismatch { .. } => "download_corrupt",
            Error::BadSignature => "bad_signature",
            Error::UnsafeArchive(_) => "unsafe_archive",
            Error::Invalid(_) => "invalid",
            Error::Conflict(_) => "conflict",
            Error::ManagedElsewhere(_) => "managed_elsewhere",
            Error::NotFound(_) => "not_found",
            Error::DiskFull => "disk_full",
            Error::ReadOnly(_) => "read_only",
            Error::FolderMissing(_) => "folder_missing",
            Error::Other(_) | Error::Json { .. } => "other",
            Error::Io { source, .. } => io_kind(source),
        }
    }
}

fn io_kind(e: &std::io::Error) -> &'static str {
    use std::io::ErrorKind as K;
    match e.kind() {
        K::StorageFull | K::QuotaExceeded => "disk_full",
        K::PermissionDenied | K::ReadOnlyFilesystem => "read_only",
        K::NotFound => "not_found",
        _ => match e.raw_os_error() {
            // ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL
            Some(112) | Some(39) => "disk_full",
            // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION: a file is in use (often by the game)
            Some(32) | Some(33) => "file_in_use",
            _ => "other",
        },
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Adds context to IO errors: `fs::read(p).ctx(|| format!("reading {}", p.display()))?`.
pub trait IoContext<T> {
    fn ctx<F: FnOnce() -> String>(self, f: F) -> Result<T>;
}

impl<T> IoContext<T> for std::result::Result<T, std::io::Error> {
    fn ctx<F: FnOnce() -> String>(self, f: F) -> Result<T> {
        self.map_err(|source| Error::Io {
            context: f(),
            source,
        })
    }
}

impl<T> IoContext<T> for std::result::Result<T, serde_json::Error> {
    fn ctx<F: FnOnce() -> String>(self, f: F) -> Result<T> {
        self.map_err(|source| Error::Json {
            context: f(),
            source,
        })
    }
}
