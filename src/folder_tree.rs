//! Drive-rooted folder hierarchy built from indexed folder summaries and expanded child rows.
//!
//! The tree is synthetic: it contains only the drive roots and ancestors needed by the supplied
//! summaries and child rows, and never lists the filesystem.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::index::FolderSummary;
use crate::paths::path_key;
use crate::scanner::Entry;

#[derive(Clone, Debug)]
pub struct FolderTreeNode {
    pub path: PathBuf,
    pub name: OsString,
    /// Matching files in this folder and all of its descendants.
    pub matching_files: u64,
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
            matching_files: 0,
            folders: Vec::new(),
            files: Vec::new(),
        }
    }
}

/// Builds drive-rooted trees from folder summaries (direct matching-file counts for every
/// ancestor folder) and the files of expanded folders. Summaries for the same drive merge into
/// one tree, and counts roll up from each folder's direct count plus its descendants.
pub fn build_folder_tree(
    summaries: &[FolderSummary],
    child_pages: &[Entry],
) -> Vec<FolderTreeNode> {
    let mut roots = Vec::new();
    for summary in summaries {
        if let Some(node) = node_for(&mut roots, &summary.path) {
            node.matching_files += summary.matching_files;
        }
    }
    for entry in child_pages {
        if let Some(node) = node_for(&mut roots, &entry.parent_folder) {
            node.files.push(entry.clone());
        }
    }
    sort_and_roll_up(&mut roots);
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

/// Returns the node for `folder`, creating its drive-rooted ancestor chain as needed.
fn node_for<'a>(
    roots: &'a mut Vec<FolderTreeNode>,
    folder: &Path,
) -> Option<&'a mut FolderTreeNode> {
    let chain = ancestor_chain(folder);
    let (first, rest) = chain.split_first()?;
    let mut node = find_or_push(roots, first);
    for ancestor in rest {
        node = find_or_push(&mut node.folders, ancestor);
    }
    Some(node)
}

fn find_or_push<'a>(nodes: &'a mut Vec<FolderTreeNode>, path: &Path) -> &'a mut FolderTreeNode {
    let key = path_key(path);
    let position = match nodes.iter().position(|node| path_key(&node.path) == key) {
        Some(position) => position,
        None => {
            nodes.push(FolderTreeNode::new(path.to_path_buf()));
            nodes.len() - 1
        }
    };
    &mut nodes[position]
}

/// Sorts siblings by identity key and replaces each direct count with the recursive total.
fn sort_and_roll_up(nodes: &mut [FolderTreeNode]) -> u64 {
    nodes.sort_by_cached_key(|node| path_key(&node.path));
    let mut total = 0;
    for node in nodes {
        node.matching_files += sort_and_roll_up(&mut node.folders);
        total += node.matching_files;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::build_folder_tree;
    use crate::index::FolderSummary;
    use crate::paths::{drive_root, path_key};
    use crate::scanner::{Category, Entry, Mode};
    use std::path::PathBuf;

    fn summary(path: &str, matching_files: u64) -> FolderSummary {
        let path = PathBuf::from(path);
        FolderSummary {
            path_key: path_key(&path),
            path,
            matching_files,
        }
    }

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
    fn summary_chain_anchors_every_ancestor_at_drive_root() {
        let tree = build_folder_tree(&[summary(r"C:\Users\HP\Screenshots", 1)], &[]);

        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].path, PathBuf::from(r"C:\"));
        let users = &tree[0].folders[0];
        assert_eq!(users.name, "Users");
        let hp = &users.folders[0];
        assert_eq!(hp.name, "HP");
        let screenshots = &hp.folders[0];
        assert_eq!(screenshots.name, "Screenshots");
        assert_eq!(screenshots.matching_files, 1);
        assert_eq!(tree[0].matching_files, 1);
    }

    #[cfg(windows)]
    #[test]
    fn second_scope_on_same_drive_keeps_first_branch() {
        let tree = build_folder_tree(
            &[
                summary(r"C:\Users\HP\Documents", 2),
                summary(r"C:\Users\HP\Screenshots", 1),
            ],
            &[],
        );

        let hp = &tree[0].folders[0].folders[0];
        assert_eq!(hp.folders.len(), 2);
        assert_eq!(hp.matching_files, 3);
    }

    #[cfg(windows)]
    #[test]
    fn case_variant_summaries_dedupe_by_path_key() {
        let tree = build_folder_tree(
            &[
                summary(r"C:\Users\HP\Screenshots", 1),
                summary(r"c:\users\hp\Documents", 1),
            ],
            &[],
        );

        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].folders.len(), 1);
        assert_eq!(tree[0].folders[0].folders[0].folders.len(), 2);
    }

    #[cfg(windows)]
    #[test]
    fn child_page_attaches_files_to_their_folder_node() {
        let tree = build_folder_tree(
            &[summary(r"C:\Photos", 1), summary(r"C:\Photos\Trips", 1)],
            &[entry(r"C:\Photos\one.jpg")],
        );

        let photos = &tree[0].folders[0];
        assert_eq!(photos.files.len(), 1);
        assert!(photos.folders[0].files.is_empty());
        assert_eq!(tree[0].matching_files, 2);
    }

    #[test]
    fn empty_summaries_build_an_empty_tree() {
        assert!(build_folder_tree(&[], &[]).is_empty());
    }
}
