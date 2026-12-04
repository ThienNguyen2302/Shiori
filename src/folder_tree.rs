//! Folder hierarchy derived from one page of indexed entries.
//!
//! The tree is synthetic: it contains only the ancestors needed by the supplied entries and
//! never lists the filesystem.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::paths::path_key;
use crate::scanner::Entry;

#[derive(Clone, Debug)]
pub struct FolderTreeNode {
    pub path: PathBuf,
    pub name: OsString,
    pub folders: Vec<FolderTreeNode>,
    pub files: Vec<Entry>,
}

impl FolderTreeNode {
    fn new(path: PathBuf) -> Self {
        let name = path
            .file_name()
            .map(|name| name.to_os_string())
            .unwrap_or_else(|| path.as_os_str().to_os_string());
        Self {
            path,
            name,
            folders: Vec::new(),
            files: Vec::new(),
        }
    }

    /// Number of files in this folder and all of its descendants.
    pub fn file_count(&self) -> usize {
        self.files.len()
            + self
                .folders
                .iter()
                .map(FolderTreeNode::file_count)
                .sum::<usize>()
    }
}

/// Builds a folder tree rooted at each entry's drive (or top-level ancestor). Files keep the
/// order in which they appear in `entries`; sibling folders are ordered by path identity key.
pub fn build_folder_tree(entries: &[Entry]) -> Vec<FolderTreeNode> {
    let mut roots = Vec::new();
    for entry in entries {
        let chain = ancestor_chain(&entry.parent_folder);
        if chain.is_empty() {
            continue;
        }
        insert(&mut roots, &chain, entry.clone());
    }
    sort_folders(&mut roots);
    roots
}

fn ancestor_chain(folder: &Path) -> Vec<PathBuf> {
    let mut chain: Vec<PathBuf> = folder
        .ancestors()
        .filter(|ancestor| !ancestor.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .collect();
    chain.reverse();
    chain
}

fn insert(nodes: &mut Vec<FolderTreeNode>, chain: &[PathBuf], entry: Entry) {
    let Some((first, rest)) = chain.split_first() else {
        return;
    };
    let key = path_key(first);
    let position = match nodes.iter().position(|node| path_key(&node.path) == key) {
        Some(position) => position,
        None => {
            nodes.push(FolderTreeNode::new(first.clone()));
            nodes.len() - 1
        }
    };
    if rest.is_empty() {
        nodes[position].files.push(entry);
    } else {
        insert(&mut nodes[position].folders, rest, entry);
    }
}

fn sort_folders(nodes: &mut [FolderTreeNode]) {
    nodes.sort_by_cached_key(|node| path_key(&node.path));
    for node in nodes {
        sort_folders(&mut node.folders);
    }
}

#[cfg(test)]
mod tests {
    use super::build_folder_tree;
    use crate::paths::drive_root;
    use crate::scanner::{Category, Entry, Mode};
    use std::path::PathBuf;

    fn entry(path: &str) -> Entry {
        let full_path = PathBuf::from(path);
        Entry {
            file_name: full_path.file_name().unwrap().to_os_string(),
            extension: full_path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            parent_folder: full_path.parent().unwrap().to_path_buf(),
            drive: drive_root(&full_path),
            size_bytes: 0,
            modified_timestamp: 0,
            category: Category::Image,
            mode: Mode::Media,
            full_path,
        }
    }

    #[cfg(windows)]
    #[test]
    fn tree_contains_only_ancestors_and_files_from_the_given_page() {
        let tree = build_folder_tree(&[
            entry(r"C:\Photos\one.jpg"),
            entry(r"C:\Photos\two.jpg"),
            entry(r"C:\Photos\Trips\three.jpg"),
            entry(r"D:\Docs\four.jpg"),
        ]);

        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].path, PathBuf::from(r"C:\"));
        assert_eq!(tree[1].path, PathBuf::from(r"D:\"));
        assert_eq!(tree[0].folders.len(), 1);
        let photos = &tree[0].folders[0];
        assert_eq!(photos.path, PathBuf::from(r"C:\Photos"));
        assert_eq!(photos.files.len(), 2);
        assert_eq!(photos.folders.len(), 1);
        assert_eq!(photos.folders[0].files.len(), 1);
        assert_eq!(tree[1].folders[0].files.len(), 1);
        assert_eq!(tree.iter().map(|root| root.file_count()).sum::<usize>(), 4);
    }

    #[cfg(windows)]
    #[test]
    fn ascii_case_variants_share_one_folder_node() {
        let tree = build_folder_tree(&[
            entry(r"C:\Photos\one.jpg"),
            entry(r"c:\PHOTOS\two.jpg"),
        ]);

        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].folders.len(), 1);
        assert_eq!(tree[0].folders[0].path, PathBuf::from(r"C:\Photos"));
        assert_eq!(tree[0].folders[0].files.len(), 2);
    }

    #[cfg(windows)]
    #[test]
    fn single_nested_file_creates_only_its_ancestor_chain() {
        let tree = build_folder_tree(&[entry(r"C:\A\B\C\file.jpg")]);

        assert_eq!(tree.len(), 1);
        let a = &tree[0].folders;
        assert_eq!(a.len(), 1);
        assert!(a[0].files.is_empty());
        let b = &a[0].folders;
        assert_eq!(b.len(), 1);
        let c = &b[0].folders;
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].path, PathBuf::from(r"C:\A\B\C"));
        assert_eq!(c[0].files.len(), 1);
        assert!(c[0].folders.is_empty());
    }

    #[test]
    fn empty_page_builds_an_empty_tree() {
        assert!(build_folder_tree(&[]).is_empty());
    }
}
