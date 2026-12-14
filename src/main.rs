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

    eframe::run_native(
        "Shiori",
        eframe::NativeOptions::default(),
        Box::new(move |creation_context| {
            shiori::theme::apply(&creation_context.egui_ctx);
            Ok(Box::new(shiori::ui::App::new(startup, admin_status)))
        }),
    )
}
