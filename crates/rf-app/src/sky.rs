//! The Moon night sky behind the main window in the night theme: the stars and the crescent of the Moon apps (the Electron app's
//! CSS sky), as two pictures made by `tools/make_sky.py`. Drawn under everything, like a background picture of the user's own,
//! which replaces it.

use std::sync::{Arc, LazyLock};

use gpui_kit::*;

static STARS: LazyLock<Arc<Image>> =
    LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../assets/moon-sky-stars.png").to_vec())));
static MOON: LazyLock<Arc<Image>> =
    LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../assets/moon-sky-moon.png").to_vec())));

/// The sky's layers, for the bottom of the window's stack.
pub fn layers() -> [AnyElement; 2] {
    [
        // the stars cover the window (the picture is 1600 x 1000 at twice the pixels, the size the CSS tiles had)
        img(STARS.clone()).absolute().inset_0().size_full().object_fit(ObjectFit::Cover).into_any_element(),
        // the crescent at the top right, partly outside the window: its 260 px disc at top -70 and right -40, as in CSS; the
        // picture has 90 px of room for the glow on each side
        img(MOON.clone()).absolute().top(px(-160.)).right(px(-130.)).w(px(440.)).h(px(440.)).into_any_element(),
    ]
}
