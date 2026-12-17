use std::path::Path;

use crate::scan_target::ScanTarget;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScanMenuAction {
    RescanCurrentTarget,
    ScanAllDrives,
    ChooseFolder,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanMenuItem {
    pub action: ScanMenuAction,
    pub title: String,
    pub hint: Option<String>,
    pub enabled: bool,
}

pub fn scan_menu_items(target: &ScanTarget, controls_disabled: bool) -> Vec<ScanMenuItem> {
    let enabled = !controls_disabled;
    let mut items = Vec::with_capacity(3);

    if let ScanTarget::Custom(path) = target {
        items.push(ScanMenuItem {
            action: ScanMenuAction::RescanCurrentTarget,
            title: format!("Rescan \"{}\"", target_name(path)),
            hint: Some(path.display().to_string()),
            enabled,
        });
    }

    items.push(ScanMenuItem {
        action: ScanMenuAction::ScanAllDrives,
        title: "All available drives".to_owned(),
        hint: None,
        enabled,
    });
    items.push(ScanMenuItem {
        action: ScanMenuAction::ChooseFolder,
        title: "Choose a folder/drive\u{2026}".to_owned(),
        hint: None,
        enabled,
    });

    items
}

fn target_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn actions(items: &[ScanMenuItem]) -> Vec<ScanMenuAction> {
        items.iter().map(|item| item.action).collect()
    }

    #[test]
    fn menu_order_puts_rescan_first_then_all_then_choose() {
        let target = ScanTarget::Custom(PathBuf::from(r"C:\Photos\Summer"));
        let items = scan_menu_items(&target, false);
        assert_eq!(
            actions(&items),
            vec![
                ScanMenuAction::RescanCurrentTarget,
                ScanMenuAction::ScanAllDrives,
                ScanMenuAction::ChooseFolder,
            ]
        );
    }

    #[test]
    fn rescan_is_hidden_while_target_is_all() {
        let items = scan_menu_items(&ScanTarget::All, false);
        assert_eq!(
            actions(&items),
            vec![ScanMenuAction::ScanAllDrives, ScanMenuAction::ChooseFolder]
        );
    }

    #[test]
    fn invalid_custom_target_rescan_is_enabled_and_named() {
        let target = ScanTarget::Custom(PathBuf::from(r"..\unsafe"));
        let items = scan_menu_items(&target, false);
        let rescan = &items[0];
        assert_eq!(rescan.action, ScanMenuAction::RescanCurrentTarget);
        assert!(rescan.enabled);
        assert_eq!(rescan.title, r#"Rescan "unsafe""#);
        assert_eq!(rescan.hint.as_deref(), Some(r"..\unsafe"));
    }

    #[test]
    fn every_item_is_disabled_while_scan_controls_are_disabled() {
        let target = ScanTarget::Custom(PathBuf::from(r"C:\Photos"));
        assert!(scan_menu_items(&target, true)
            .iter()
            .all(|item| !item.enabled));
        assert!(scan_menu_items(&ScanTarget::All, true)
            .iter()
            .all(|item| !item.enabled));
    }
}
