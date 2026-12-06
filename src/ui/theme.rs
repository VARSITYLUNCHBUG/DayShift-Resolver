//! Colours, type and spacing for light and dark mode. Every colour the UI uses comes from a
//! `Palette`, so the two modes can't drift apart. The type is embedded, except for the console and
//! fallback faces, which come from Windows when they're there.

use eframe::egui::{
    self, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Response, RichText, Stroke, TextStyle, Theme, ThemePreference, Ui, ViewportCommand,
    Visuals, WidgetText, viewport::SystemTheme,
};
use std::path::Path;
use std::sync::Arc;

/// The heading face, for page titles and the headline.
pub const HEADING: &str = "heading";
/// Figtree semibold, for a value that needs emphasis without changing size.
pub const STRONG: &str = "strong";
/// Barlow Condensed, for the wordmark only.
pub const LOGO: &str = "logo";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// The window behind everything.
    pub ground: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub strong_line: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Identity only: the logo, a dot, a focus ring. Never a button fill.
    pub brand: Color32,
    pub on_brand: Color32,
    /// Failures only.
    pub danger: Color32,
    /// The one primary button on a screen.
    pub primary: Color32,
    pub on_primary: Color32,
}

/// Dark, the default. Warm ink and cream against a near-black violet.
const DARK: Palette = Palette {
    ground: Color32::from_rgb(0x11, 0x10, 0x19),
    surface: Color32::from_rgb(0x1a, 0x18, 0x24),
    raised: Color32::from_rgb(0x23, 0x20, 0x31),
    line: Color32::from_rgb(0x32, 0x2e, 0x44),
    strong_line: Color32::from_rgb(0x45, 0x3f, 0x5c),
    text: Color32::from_rgb(0xf3, 0xef, 0xe6),
    muted: Color32::from_rgb(0xa8, 0xa2, 0xb5),
    brand: Color32::from_rgb(0xff, 0x8d, 0xc3),
    on_brand: Color32::from_rgb(0x11, 0x10, 0x19),
    danger: Color32::from_rgb(0xff, 0x6b, 0x6b),
    primary: Color32::from_rgb(0xf3, 0xef, 0xe6),
    on_primary: Color32::from_rgb(0x11, 0x10, 0x19),
};

/// Light, from the same kit. The kit leaves the raised tone and strong line undefined, so they're
/// a step of the cream and a step of the line.
const LIGHT: Palette = Palette {
    ground: Color32::from_rgb(0xf6, 0xf2, 0xea),
    surface: Color32::from_rgb(0xff, 0xff, 0xff),
    raised: Color32::from_rgb(0xfb, 0xf8, 0xf2),
    line: Color32::from_rgb(0xdd, 0xd5, 0xc7),
    strong_line: Color32::from_rgb(0xc4, 0xb9, 0xa6),
    text: Color32::from_rgb(0x16, 0x14, 0x1f),
    muted: Color32::from_rgb(0x62, 0x5c, 0x6e),
    brand: Color32::from_rgb(0xc2, 0x40, 0x7f),
    on_brand: Color32::WHITE,
    danger: Color32::from_rgb(0xc9, 0x3a, 0x4b),
    primary: Color32::from_rgb(0x16, 0x14, 0x1f),
    on_primary: Color32::WHITE,
};

pub fn palette(dark: bool) -> Palette {
    if dark { DARK } else { LIGHT }
}

/// The palette for a UI, following egui's current mode.
pub fn of(ui: &Ui) -> Palette {
    palette(ui.visuals().dark_mode)
}

fn visuals(theme: Theme) -> Visuals {
    let colours = palette(theme == Theme::Dark);
    let mut visuals = match theme {
        Theme::Dark => Visuals::dark(),
        Theme::Light => Visuals::light(),
    };
    let pill = CornerRadius::same(14);
    visuals.override_text_color = Some(colours.text);
    visuals.panel_fill = colours.ground;
    visuals.window_fill = colours.surface;
    visuals.extreme_bg_color = colours.ground;
    visuals.faint_bg_color = colours.raised;
    visuals.window_stroke = Stroke::new(1.0, colours.line);
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.menu_corner_radius = CornerRadius::same(12);
    visuals.selection.bg_fill = colours.strong_line;
    visuals.selection.stroke = Stroke::new(1.0, colours.text);
    visuals.hyperlink_color = colours.brand;
    // A blinking caret would keep the window drawing while it sits next to a game.
    visuals.text_cursor.blink = false;
    for state in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        state.corner_radius = pill;
        state.fg_stroke = Stroke::new(1.0, colours.text);
    }
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, colours.line);
    visuals.widgets.inactive.bg_fill = colours.surface;
    visuals.widgets.inactive.weak_bg_fill = colours.surface;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, colours.line);
    visuals.widgets.hovered.bg_fill = colours.raised;
    visuals.widgets.hovered.weak_bg_fill = colours.raised;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, colours.strong_line);
    visuals.widgets.active.bg_fill = colours.raised;
    visuals.widgets.active.weak_bg_fill = colours.raised;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, colours.strong_line);
    visuals.widgets.open.bg_fill = colours.raised;
    visuals.widgets.open.weak_bg_fill = colours.raised;
    visuals
}

/// Reads a font from the Windows Fonts folder, if Windows is where it usually is and the file is
/// there. A missing font only costs a fallback, never a failure.
fn windows_font(file: &str) -> Option<FontData> {
    let folder = std::env::var_os("WINDIR")?;
    let path = Path::new(&folder).join("Fonts").join(file);
    Some(FontData::from_owned(std::fs::read(path).ok()?))
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    // Start empty, so egui's 1.4 MB of default fonts don't ship alongside ours.
    fonts.font_data.clear();
    fonts.families.clear();

    let mut add = |name: &str, data: FontData| {
        fonts.font_data.insert(name.to_string(), Arc::new(data));
    };
    add(
        "figtree",
        FontData::from_static(include_bytes!("../../assets/fonts/Figtree-Regular.ttf")),
    );
    add(
        "figtree-semibold",
        FontData::from_static(include_bytes!("../../assets/fonts/Figtree-SemiBold.ttf")),
    );
    add(
        "figtree-bold",
        FontData::from_static(include_bytes!("../../assets/fonts/Figtree-Bold.ttf")),
    );
    add(
        "bricolage",
        FontData::from_static(include_bytes!(
            "../../assets/fonts/BricolageGrotesque-SemiBold.ttf"
        )),
    );
    add(
        "bricolage-bold",
        FontData::from_static(include_bytes!(
            "../../assets/fonts/BricolageGrotesque-Bold.ttf"
        )),
    );
    add(
        "barlow",
        FontData::from_static(include_bytes!(
            "../../assets/fonts/BarlowCondensed-SemiBold.ttf"
        )),
    );
    if let Some(data) = windows_font("segoeui.ttf") {
        add("segoe", data);
    }
    if let Some(data) = windows_font("consola.ttf") {
        add("consolas", data);
    }

    let chain = |names: &[&str]| -> Vec<String> {
        names
            .iter()
            .filter(|name| fonts.font_data.contains_key(**name))
            .map(|name| (*name).to_string())
            .collect()
    };
    fonts.families.insert(
        FontFamily::Proportional,
        chain(&["figtree", "segoe", "figtree-semibold"]),
    );
    fonts
        .families
        .insert(FontFamily::Monospace, chain(&["consolas", "figtree"]));
    fonts.families.insert(
        FontFamily::Name(HEADING.into()),
        chain(&["bricolage", "segoe", "figtree-semibold"]),
    );
    fonts.families.insert(
        FontFamily::Name(STRONG.into()),
        chain(&["figtree-semibold", "figtree-bold", "figtree", "segoe"]),
    );
    fonts.families.insert(
        FontFamily::Name(LOGO.into()),
        chain(&["barlow", "segoe", "figtree-semibold"]),
    );
    fonts
}

/// Sets the fonts, colours for both modes, and text sizes and spacing for everything.
pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_visuals_of(Theme::Dark, visuals(Theme::Dark));
    ctx.set_visuals_of(Theme::Light, visuals(Theme::Light));
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(14.0, 7.0);
        style.spacing.interact_size.y = 32.0;
        style.text_styles = [
            (
                TextStyle::Small,
                FontId::new(12.5, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Heading,
                FontId::new(30.0, FontFamily::Name(HEADING.into())),
            ),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();
    });
}

/// A page heading in Bricolage.
pub fn heading(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .family(FontFamily::Name(HEADING.into()))
        .size(30.0)
}

/// A section heading, for a group of settings or a card.
pub fn section(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .family(FontFamily::Name(HEADING.into()))
        .size(20.0)
}

/// Body text in Figtree semibold, for a title or a value that needs emphasis.
pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).family(FontFamily::Name(STRONG.into()))
}

/// The wordmark face.
pub fn logo_text(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .family(FontFamily::Name(LOGO.into()))
        .size(23.0)
}

/// A panel: a surface, a one pixel line and rounded corners. Never a card inside a card.
pub fn card(colours: Palette) -> Frame {
    Frame::new()
        .fill(colours.surface)
        .stroke(Stroke::new(1.0, colours.line))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(18))
}

/// The one primary button a screen gets: cream on dark, ink on light.
pub fn primary_button(ui: &mut Ui, label: impl Into<String>) -> Response {
    let colours = of(ui);
    let text = RichText::new(label).color(colours.on_primary);
    let button = egui::Button::new(text)
        .fill(colours.primary)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(14))
        .min_size(egui::vec2(0.0, 34.0));
    ui.add(button)
}

/// A quiet pill button, with a line instead of a fill.
pub fn pill_button(ui: &mut Ui, label: impl Into<WidgetText>) -> Response {
    let colours = of(ui);
    let button = egui::Button::new(label)
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, colours.line))
        .corner_radius(CornerRadius::same(14))
        .min_size(egui::vec2(0.0, 32.0));
    ui.add(button)
}

/// A navigation tab. The active one is filled, the rest are quiet.
pub fn tab(ui: &mut Ui, active: bool, label: impl Into<String>) -> Response {
    let colours = of(ui);
    let text = if active {
        RichText::new(label).color(colours.text)
    } else {
        RichText::new(label).color(colours.muted)
    };
    let fill = if active {
        colours.raised
    } else {
        Color32::TRANSPARENT
    };
    let button = egui::Button::new(text)
        .fill(fill)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(14))
        .min_size(egui::vec2(0.0, 32.0));
    ui.add(button)
}

/// What the `theme` setting means to egui and to the title bar. Anything unknown follows Windows.
pub fn preference(value: &str) -> (ThemePreference, SystemTheme) {
    match value {
        "light" => (ThemePreference::Light, SystemTheme::Light),
        "dark" => (ThemePreference::Dark, SystemTheme::Dark),
        _ => (ThemePreference::System, SystemTheme::SystemDefault),
    }
}

/// Applies the `theme` setting, including the window's title bar.
pub fn apply(ctx: &Context, value: &str) {
    let (preference, title_bar) = preference(value);
    ctx.set_theme(preference);
    ctx.send_viewport_cmd(ViewportCommand::SetTheme(title_bar));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance, for checking text stays readable.
    fn luminance(colour: Color32) -> f32 {
        let channel = |value: u8| {
            let value = f32::from(value) / 255.0;
            if value <= 0.03928 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(colour.r()) + 0.7152 * channel(colour.g()) + 0.0722 * channel(colour.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_is_readable_in_both_modes() {
        for colours in [palette(true), palette(false)] {
            for text in [colours.text, colours.muted] {
                for background in [colours.ground, colours.surface] {
                    let ratio = contrast(text, background);
                    assert!(ratio >= 4.5, "{text:?} on {background:?} is only {ratio}");
                }
            }
            // Red is for failures, and light-mode red only clears 4.5 on white.
            assert!(contrast(colours.danger, colours.surface) >= 4.5);
            assert!(contrast(colours.on_primary, colours.primary) >= 4.5);
            assert!(contrast(colours.on_brand, colours.brand) >= 4.5);
        }
    }

    #[test]
    fn the_setting_maps_to_a_theme() {
        assert_eq!(preference("dark").0, ThemePreference::Dark);
        assert_eq!(preference("light").0, ThemePreference::Light);
        assert_eq!(preference("system").0, ThemePreference::System);
        assert_eq!(preference("anything").0, ThemePreference::System);
    }

    #[test]
    fn the_embedded_fonts_are_real_and_replace_the_defaults() {
        for bytes in [
            include_bytes!("../../assets/fonts/Figtree-Regular.ttf").as_slice(),
            include_bytes!("../../assets/fonts/BricolageGrotesque-SemiBold.ttf").as_slice(),
            include_bytes!("../../assets/fonts/BarlowCondensed-SemiBold.ttf").as_slice(),
        ] {
            assert!(bytes.len() > 10_000);
            assert_eq!(
                &bytes[..4],
                &[0, 1, 0, 0],
                "a TrueType file starts with 0x00010000"
            );
        }
        let definitions = fonts();
        assert!(!definitions.families.is_empty());
        assert!(
            definitions
                .families
                .get(&FontFamily::Proportional)
                .is_some_and(|names| names[0] == "figtree"),
            "Figtree replaces egui's default body font"
        );
    }
}
