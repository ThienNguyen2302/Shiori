use shiori::scanner::{classify_extension, Category, Mode};

#[test]
fn classify_extension_recognizes_each_supported_category() {
    let cases = [
        ("jpg", Mode::Media, Category::Image),
        ("jpeg", Mode::Media, Category::Image),
        ("png", Mode::Media, Category::Image),
        ("webp", Mode::Media, Category::Image),
        ("gif", Mode::Media, Category::Image),
        ("bmp", Mode::Media, Category::Image),
        ("mp4", Mode::Media, Category::Video),
        ("mkv", Mode::Media, Category::Video),
        ("avi", Mode::Media, Category::Video),
        ("mov", Mode::Media, Category::Video),
        ("webm", Mode::Media, Category::Video),
        ("pdf", Mode::Docs, Category::Document),
        ("docx", Mode::Docs, Category::Document),
        ("doc", Mode::Docs, Category::Document),
        ("xlsx", Mode::Docs, Category::Document),
        ("xls", Mode::Docs, Category::Document),
        ("pptx", Mode::Docs, Category::Document),
        ("txt", Mode::Docs, Category::Document),
        ("md", Mode::Docs, Category::Document),
    ];

    for (extension, mode, category) in cases {
        assert_eq!(
            classify_extension(extension),
            Some((mode, category)),
            "extension {extension}"
        );
    }
}

#[test]
fn classify_extension_is_ascii_case_insensitive() {
    assert_eq!(
        classify_extension("JpG"),
        Some((Mode::Media, Category::Image))
    );
    assert_eq!(
        classify_extension("DoCx"),
        Some((Mode::Docs, Category::Document))
    );
}

#[test]
fn classify_extension_recognizes_extensions_in_other_mode() {
    assert_eq!(
        classify_extension("pdf"),
        Some((Mode::Docs, Category::Document))
    );
}

#[test]
fn classify_extension_rejects_unknown_extensions() {
    assert_eq!(classify_extension("unknown"), None);
}
