use std::path::{Component, Path, PathBuf};

use crate::paths::is_absolute_path;
use crate::scanner::{Mode, ScanRequest, ScanScope};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScanTarget {
    All,
    Custom(PathBuf),
}

pub fn scan_request(
    mode: Mode,
    target: &ScanTarget,
    available_roots: &[PathBuf],
) -> Result<ScanRequest, String> {
    let scopes = match target {
        ScanTarget::All => {
            if available_roots.is_empty() {
                return Err("no available drive roots to scan".to_owned());
            }
            available_roots
                .iter()
                .map(|root| {
                    validate_target_path(root).map_err(|error| error.to_owned())?;
                    Ok(ScanScope::Recursive(root.clone()))
                })
                .collect::<Result<Vec<_>, String>>()?
        }
        ScanTarget::Custom(path) => {
            validate_target_path(path).map_err(|error| error.to_owned())?;
            vec![ScanScope::Recursive(path.clone())]
        }
    };
    Ok(ScanRequest { mode, scopes })
}

pub(crate) fn validate_target_path(path: &Path) -> Result<(), &'static str> {
    if !is_absolute_path(path) {
        return Err("scan target must be an absolute path");
    }
    if path
        .components()
        .any(|component| component == Component::ParentDir)
    {
        return Err("scan target must not contain parent components");
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::scanner::{Mode, ScanScope};
    use std::path::PathBuf;

    #[test]
    fn all_snapshots_available_roots_and_rejects_an_empty_set() {
        let roots = vec![PathBuf::from(r"C:\"), PathBuf::from(r"D:\")];
        let request = scan_request(Mode::Docs, &ScanTarget::All, &roots).unwrap();
        assert_eq!(request.mode, Mode::Docs);
        assert_eq!(
            request.scopes,
            roots
                .into_iter()
                .map(ScanScope::Recursive)
                .collect::<Vec<_>>()
        );
        assert!(scan_request(Mode::Docs, &ScanTarget::All, &[]).is_err());
    }

    #[test]
    fn custom_scans_only_the_exact_folder_and_rejects_relative_paths() {
        let folder = PathBuf::from(r"C:\Photos\Summer");
        let target = ScanTarget::Custom(folder.clone());
        let request = scan_request(Mode::Media, &target, &[]).unwrap();
        assert_eq!(request.scopes, vec![ScanScope::Recursive(folder)]);
        assert!(scan_request(
            Mode::Media,
            &ScanTarget::Custom(PathBuf::from(r"..\unsafe")),
            &[]
        )
        .is_err());
    }
}
