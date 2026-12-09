use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathRelation {
    Equal,
    Ancestor,
    Descendant,
    Disjoint,
    Ambiguous,
}

#[derive(Debug)]
pub struct PathEncodingError;

impl std::fmt::Display for PathEncodingError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("path data cannot be decoded on this platform")
    }
}

impl std::error::Error for PathEncodingError {}

pub fn compare_paths(path: &Path, root: &Path) -> PathRelation {
    let path_components: Vec<Component<'_>> = path.components().collect();
    let root_components: Vec<Component<'_>> = root.components().collect();

    if path_components.contains(&Component::ParentDir)
        || root_components.contains(&Component::ParentDir)
    {
        return PathRelation::Ambiguous;
    }

    for (path_component, root_component) in path_components.iter().zip(&root_components) {
        let left = path_component.as_os_str();
        let right = root_component.as_os_str();
        if left == right {
            continue;
        }

        let left_text = left.to_string_lossy();
        let right_text = right.to_string_lossy();
        if !left_text.is_ascii() || !right_text.is_ascii() {
            return PathRelation::Ambiguous;
        }
        if left_text.eq_ignore_ascii_case(&right_text) {
            continue;
        }

        return PathRelation::Disjoint;
    }

    match path_components.len().cmp(&root_components.len()) {
        std::cmp::Ordering::Equal => PathRelation::Equal,
        std::cmp::Ordering::Greater => PathRelation::Descendant,
        std::cmp::Ordering::Less => PathRelation::Ancestor,
    }
}

pub fn is_absolute_path(path: &Path) -> bool {
    path.is_absolute()
}

pub fn encode_os_str(value: &OsStr) -> Vec<u8> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let mut bytes = vec![b'W'];
        for unit in value.encode_wide() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes
    }

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let mut bytes = vec![b'U'];
        bytes.extend_from_slice(value.as_bytes());
        bytes
    }

    #[cfg(not(any(windows, unix)))]
    {
        let mut bytes = vec![b'T'];
        bytes.extend_from_slice(value.to_string_lossy().as_bytes());
        bytes
    }
}

pub fn decode_os_string(bytes: &[u8]) -> Result<OsString, PathEncodingError> {
    let (tag, data) = bytes.split_first().ok_or(PathEncodingError)?;

    #[cfg(windows)]
    if *tag == b'W' && data.len() % 2 == 0 {
        use std::os::windows::ffi::OsStringExt;
        let wide: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        return Ok(OsString::from_wide(&wide));
    }

    #[cfg(unix)]
    if *tag == b'U' {
        use std::os::unix::ffi::OsStringExt;
        return Ok(OsString::from_vec(data.to_vec()));
    }

    #[cfg(not(any(windows, unix)))]
    if *tag == b'T' {
        return std::str::from_utf8(data)
            .map(OsString::from)
            .map_err(|_| PathEncodingError);
    }

    Err(PathEncodingError)
}

pub fn encode_path(path: &Path) -> Vec<u8> {
    encode_os_str(path.as_os_str())
}

pub fn decode_path(bytes: &[u8]) -> Result<PathBuf, PathEncodingError> {
    decode_os_string(bytes).map(PathBuf::from)
}

fn fold_ascii_unit(unit: u16) -> u16 {
    if (u16::from(b'A')..=u16::from(b'Z')).contains(&unit) {
        unit + 32
    } else {
        unit
    }
}

/// Normalized, ASCII-folded identity units. Each component contributes its folded units and a
/// NUL terminator; paths cannot contain NUL, so the terminator keeps boundaries unambiguous.
/// `Path::components` normalizes `/` and `\`, repeated separators, and trailing separators.
pub fn ascii_fold_key(path: &Path) -> Vec<u16> {
    let mut units = Vec::new();
    for component in path.components() {
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            units.extend(component.as_os_str().encode_wide().map(fold_ascii_unit));
        }
        #[cfg(not(windows))]
        units.extend(
            component
                .as_os_str()
                .to_string_lossy()
                .encode_utf16()
                .map(fold_ascii_unit),
        );
        units.push(0);
    }
    units
}

/// Identity key for deduplication and lookup. ASCII letters are lowercased and separators are
/// normalized per component, so ASCII case and separator spellings share one key. Non-ASCII
/// code units and bytes are never changed. Use it only for identity and filters; display paths
/// must still be stored and read with `encode_path`/`decode_path`.
pub fn path_key(path: &Path) -> Vec<u8> {
    #[cfg(windows)]
    {
        let mut bytes = vec![b'W'];
        for unit in ascii_fold_key(path) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes
    }

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let mut bytes = vec![b'U'];
        for component in path.components() {
            bytes.extend(
                component
                    .as_os_str()
                    .as_bytes()
                    .iter()
                    .map(u8::to_ascii_lowercase),
            );
            bytes.push(0);
        }
        bytes
    }

    #[cfg(not(any(windows, unix)))]
    {
        let mut bytes = vec![b'T'];
        for component in path.components() {
            let text = component.as_os_str().to_string_lossy().to_ascii_lowercase();
            bytes.extend_from_slice(text.as_bytes());
            bytes.push(0);
        }
        bytes
    }
}

/// Lower-inclusive, upper-exclusive `path_key` bounds matching `path` and every descendant.
/// Because each component ends with a NUL terminator, sibling prefixes such as `Photos-old`
/// fall outside the range of `Photos`.
pub fn path_key_prefix_range(path: &Path) -> (Vec<u8>, Vec<u8>) {
    let lower = path_key(path);
    let mut upper = lower.clone();
    let last = upper
        .iter()
        .rposition(|byte| *byte != u8::MAX)
        .expect("path keys begin with a platform tag");
    upper[last] += 1;
    upper.truncate(last + 1);
    (lower, upper)
}

pub fn drive_root(path: &Path) -> PathBuf {
    let mut root = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => root.push(prefix.as_os_str()),
            Component::RootDir => {
                root.push(std::path::MAIN_SEPARATOR_STR);
                break;
            }
            _ => break,
        }
    }
    root
}

#[cfg(windows)]
pub fn available_drive_roots() -> Vec<PathBuf> {
    // SAFETY: GetLogicalDrives takes no arguments and only reads system state.
    let mask = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    (0..26u32)
        .filter(|bit| mask & (1 << bit) != 0)
        .map(|bit| PathBuf::from(format!("{}:\\", char::from(b'A' + bit as u8))))
        .collect()
}

#[cfg(not(windows))]
pub fn available_drive_roots() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::{path_key, path_key_prefix_range};
    use std::path::Path;

    fn in_path_range(root: &str, candidate: &str) -> bool {
        let (lower, upper) = path_key_prefix_range(Path::new(root));
        let key = path_key(Path::new(candidate));
        lower <= key && key < upper
    }

    #[cfg(windows)]
    #[test]
    fn path_key_prefix_range_respects_components_and_drive_roots() {
        assert!(in_path_range(r"C:\Photos", r"C:\Photos\one.jpg"));
        assert!(in_path_range(r"C:\Photos", r"C:\Photos\Nested\two.jpg"));
        assert!(in_path_range(r"C:\Photos", r"c:\PHOTOS\three.jpg"));
        assert!(!in_path_range(r"C:\Photos", r"C:\Photos-old\three.jpg"));
        assert!(!in_path_range(r"C:\Photos", r"C:\Photo\four.jpg"));
        assert!(in_path_range(r"C:\", r"C:\Photos\one.jpg"));
        assert!(!in_path_range(r"C:\", r"D:\Photos\one.jpg"));
        assert_eq!(
            path_key_prefix_range(Path::new(r"C:\Photos\")),
            path_key_prefix_range(Path::new(r"C:\Photos\\"))
        );
        assert_eq!(
            path_key_prefix_range(Path::new(r"C:\Photos\")),
            path_key_prefix_range(Path::new(r"C:\Photos"))
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn path_key_prefix_range_respects_components() {
        assert!(in_path_range("/photos", "/photos/one.jpg"));
        assert!(in_path_range("/photos", "/photos/nested/two.jpg"));
        assert!(!in_path_range("/photos", "/photos-old/three.jpg"));
        assert!(in_path_range("/", "/photos/one.jpg"));
    }
}
