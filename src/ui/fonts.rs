use gpui::App;
use std::borrow::Cow;

pub const UI_FONT: &str = "Katagami Text";
pub const CODE_FONT: &str = "Paper Mono";
#[allow(dead_code)]
pub const MATH_FONT: &str = "Fira Math";

/// Fonts are embedded in the executable so the installed build never depends on loose files.
pub fn load_bundled_fonts(cx: &mut App) {
    let blobs: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../../assets/fonts/KatagamiText[wght].ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/KatagamiText-Italic[wght].ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/PaperMono-Thin.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/PaperMono-ExtraLight.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/PaperMono-Light.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/PaperMono-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/PaperMono-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/PaperMono-SemiBold.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/PaperMono-Bold.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/PaperMono-ExtraBold.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/FiraMath-Regular.otf")),
    ];
    if let Err(e) = cx.text_system().add_fonts(blobs) {
        eprintln!("font yükleme hatası: {e}");
    }
}
