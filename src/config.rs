use std::fmt;
use std::io;
use std::path::PathBuf;

#[derive(Debug)]
pub enum ConfigError {
    DirectoryUnavailable,
    CreateDirectory { path: PathBuf, source: io::Error },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DirectoryUnavailable => {
                write!(
                    formatter,
                    "Unable to determine Shiori's per-user data directory."
                )
            }
            Self::CreateDirectory { path, source } => write!(
                formatter,
                "Unable to create Shiori's data directory '{}': {source}",
                path.display()
            ),
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::DirectoryUnavailable => None,
            Self::CreateDirectory { source, .. } => Some(source),
        }
    }
}

pub fn app_data_dir() -> Result<PathBuf, ConfigError> {
    let project_dirs = directories::ProjectDirs::from("com", "Shiori", "Shiori")
        .ok_or(ConfigError::DirectoryUnavailable)?;
    let path = project_dirs.data_local_dir().to_path_buf();

    std::fs::create_dir_all(&path).map_err(|source| ConfigError::CreateDirectory {
        path: path.clone(),
        source,
    })?;

    Ok(path)
}

pub fn database_path() -> Result<PathBuf, ConfigError> {
    Ok(app_data_dir()?.join("index.sqlite3"))
}
