#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn shiori_icon_data() -> Result<egui::IconData, image::ImageError> {
    let rgba = image::load_from_memory(include_bytes!("../images/shiori.png"))?.into_rgba8();

    Ok(egui::IconData {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

fn main() -> eframe::Result<()> {
    let admin_status = shiori::ui::AdminStatus::from_detection(shiori::admin::is_elevated());
    let startup = match shiori::admin::parse_scan_handoff_args(std::env::args_os().skip(1)) {
        Err(message) => shiori::ui::StartupState::Failed(message),
        Ok(None) => match shiori::config::database_path() {
            Ok(path) => shiori::ui::StartupState::Ready(path),
            Err(error) => shiori::ui::StartupState::Failed(error.to_string()),
        },
        Ok(Some(handoff)) => match shiori::admin::current_user_sid() {
            Err(error) => shiori::ui::StartupState::Failed(format!(
                "The elevated scan handoff could not verify the current user: {error}"
            )),
            Ok(process_sid) if process_sid != handoff.requester_sid => {
                shiori::ui::StartupState::Failed(
                    "The elevated scan handoff belongs to a different Windows user.".to_owned(),
                )
            }
            Ok(process_sid) => match &admin_status {
                shiori::ui::AdminStatus::Elevated => match shiori::config::database_path() {
                    Ok(database_path) => shiori::ui::StartupState::ContinueScan {
                        database_path,
                        token: handoff.token,
                        requester_sid: handoff.requester_sid,
                        process_sid,
                    },
                    Err(error) => shiori::ui::StartupState::Failed(format!(
                        "The elevated scan database path could not be resolved: {error}"
                    )),
                },
                shiori::ui::AdminStatus::Standard => shiori::ui::StartupState::Failed(
                    "The elevated scan handoff was received by a non-Administrator process."
                        .to_owned(),
                ),
                shiori::ui::AdminStatus::Unknown(message) => {
                    shiori::ui::StartupState::Failed(format!(
                        "The elevated scan handoff could not verify Administrator status: {message}"
                    ))
                }
            },
        },
    };

    let icon = shiori_icon_data().map_err(|error| eframe::Error::AppCreation(Box::new(error)))?;
    let mut options = eframe::NativeOptions::default();
    options.viewport = options.viewport.with_icon(icon);

    eframe::run_native(
        "Shiori",
        options,
        Box::new(move |creation_context| {
            shiori::theme::apply(&creation_context.egui_ctx);
            Ok(Box::new(shiori::ui::App::new(startup, admin_status)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::shiori_icon_data;

    #[test]
    fn embedded_shiori_icon_has_transparent_rgba_pixels() {
        let icon = shiori_icon_data().expect("embedded Shiori icon should decode");

        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        assert!(icon.rgba.iter().skip(3).step_by(4).any(|&alpha| alpha == 0));
    }
}
