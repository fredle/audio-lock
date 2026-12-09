//! Just enough of app-factory's house theme (`template/src/theme.rs`) for the
//! factory's `feedback.rs`, in an app that has not had the design pass yet.
//! It takes its colours from egui's current look and changes nothing else.
//! `main.rs` loads it as `theme` (`#[path = "theme_lite.rs"] mod theme;`);
//! `./factory.ps1 polish` replaces it with the real theme.

use eframe::egui::{self, Color32, FontFamily, Stroke};

#[derive(Clone, Copy)]
pub struct Palette {
    pub surface: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub control: Color32,
    pub track: Color32,
    pub error: Color32,
}

pub fn palette(ctx: &egui::Context) -> Palette {
    let v = ctx.style_of(ctx.theme()).visuals.clone();
    Palette {
        surface: v.window_fill,
        border: v.widgets.noninteractive.bg_stroke.color,
        text: v.text_color(),
        muted: v.weak_text_color(),
        accent: v.selection.bg_fill,
        on_accent: Color32::WHITE,
        control: v.widgets.inactive.weak_bg_fill,
        track: v.widgets.inactive.bg_fill,
        error: v.error_fg_color,
    }
}

/// The small text size used by the Store line (src/rate.rs).
pub fn small() -> egui::FontId {
    egui::FontId::proportional(11.5)
}

/// A text link in a given font, in the accent colour (src/rate.rs).
pub fn link(ui: &mut egui::Ui, text: &str, font: egui::FontId) -> egui::Response {
    let colour = ui.visuals().hyperlink_color;
    let response = ui.add(
        egui::Label::new(egui::RichText::new(text).font(font).color(colour)).sense(egui::Sense::click()),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// egui's default fonts have no semibold, so this is the regular face.
pub fn semibold() -> FontFamily {
    FontFamily::Proportional
}

pub fn card(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(16, 12))
}

/// Adds Windows' East Asian fonts for the display language (and Windows'
/// own language) so those scripts show. egui's built-in fonts stay as the
/// fallback and supply the symbols.
pub fn install_fonts(ctx: &egui::Context, languages: &[crate::i18n::Lang]) {
    let fonts_dir = std::path::PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into()))
        .join("Fonts");
    let mut fonts = egui::FontDefinitions::default();
    for lang in languages {
        // The shift puts mixed text on one baseline: some of these fonts sit
        // higher on the line than the Latin font.
        for (file, shift) in lang.system_fonts() {
            if fonts.font_data.contains_key(*file) {
                break;
            }
            let Ok(bytes) = std::fs::read(fonts_dir.join(file)) else {
                continue;
            };
            let data = egui::FontData::from_owned(bytes).tweak(egui::FontTweak {
                y_offset_factor: *shift,
                ..Default::default()
            });
            fonts.font_data.insert((*file).to_owned(), std::sync::Arc::new(data));
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push((*file).to_owned());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}
