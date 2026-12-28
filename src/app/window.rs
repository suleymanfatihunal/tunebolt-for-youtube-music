//! Pencerenin Windows'a özgü yanları: başlık çubuğunun rengi ve deneme sırasında ekran dışında durması.

use slint::winit_030::{WinitWindowAccessor, winit};
use winit::window::Theme;

use super::{mini, trial};
use crate::App;
use crate::store::Appearance;

/// Pencereler oluşturulmadan önce çağrılır.
pub fn prepare(appearance: Appearance, graphics: bool) -> Result<(), slint::PlatformError> {
    let hidden = trial::on();
    let renderer = if graphics { "femtovg" } else { "software" };
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name(std::env::var("TUNEBOLT_RENDERER").unwrap_or_else(|_| renderer.into()))
        .with_winit_window_attributes_hook(move |attributes| {
            let attributes = attributes.with_theme(theme(appearance));
            if hidden { attributes.with_active(false).with_position(mini::OFFSCREEN) } else { attributes }
        })
        .select()
}

/// `light`: temanın kendi zemini varsa açık olup olmadığı; pencere çerçevesi ona uyar.
pub fn dress(ui: &App, appearance: Appearance, light: Option<bool>) {
    use slint::ComponentHandle;
    let appearance = light.map_or(appearance, |light| if light { Appearance::Light } else { Appearance::Dark });
    ui.window().with_winit_window(|window| window.set_theme(theme(appearance)));
}

fn theme(appearance: Appearance) -> Option<Theme> {
    match appearance {
        Appearance::Dark => Some(Theme::Dark),
        Appearance::Light => Some(Theme::Light),
        Appearance::System => None,
    }
}
