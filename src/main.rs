fn main() -> eframe::Result<()> {
    let startup = match shiori::config::database_path() {
        Ok(path) => shiori::ui::StartupState::Ready(path),
        Err(error) => shiori::ui::StartupState::Failed(error.to_string()),
    };

    let admin_status = shiori::ui::AdminStatus::from_detection(shiori::admin::is_elevated());

    eframe::run_native(
        "Shiori",
        eframe::NativeOptions::default(),
        Box::new(move |_creation_context| {
            Ok(Box::new(shiori::ui::App::new(startup, admin_status)))
        }),
    )
}
