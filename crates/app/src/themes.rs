//! The Theme Gallery: the application's own colour schemes, registered
//! with the UI toolkit at startup and offered as card previews in View →
//! Theme Gallery.
//!
//! The schemes are embedded JSON in the toolkit's theme-set format
//! (`assets/themes/notepad-themes.json`), so they load through the same
//! path as user-supplied theme files and the syntax highlighting follows
//! each scheme through its `highlight` section.

use std::collections::HashMap;
use std::sync::OnceLock;

use gpui_kit::component::theme::{Theme as UiTheme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Hsla, rgba};
use npp_settings::Theme;

/// The embedded theme set: the Notepad colour schemes.
const THEME_SET_JSON: &str = include_str!("../../../assets/themes/notepad-themes.json");

/// One gallery entry: the settings value that selects the scheme, its
/// display name, and the handful of colours the card preview paints.
pub struct GalleryTheme {
    /// The persisted preference value that selects this scheme.
    pub settings: Theme,
    /// The scheme's display name, identical to the registered theme's.
    pub name: &'static str,
    /// One-line description under the name.
    pub description: &'static str,
    /// The window background.
    pub background: Hsla,
    /// The title-bar/tab-strip background.
    pub chrome: Hsla,
    /// The active tab's background.
    pub tab: Hsla,
    /// The editor surface.
    pub editor: Hsla,
    /// The accent colour.
    pub accent: Hsla,
    /// Syntax-bar colours: keyword, string, comment.
    pub syntax: [Hsla; 3],
}

/// The parsed colour strings of one theme in the embedded set.
#[derive(serde::Deserialize)]
struct RawTheme {
    name: String,
    #[serde(default)]
    colors: HashMap<String, String>,
    #[serde(default)]
    highlight: RawHighlight,
}

/// The `highlight` section's top-level colours and syntax colours.
#[derive(serde::Deserialize, Default)]
struct RawHighlight {
    #[serde(flatten)]
    editor: HashMap<String, serde_json::Value>,
    #[serde(default)]
    syntax: HashMap<String, RawSyntaxStyle>,
}

/// One syntax style, a colour string and optional emphasis.
#[derive(serde::Deserialize, Default)]
struct RawSyntaxStyle {
    #[serde(default)]
    color: Option<String>,
}

/// The theme set: a list of themes.
#[derive(serde::Deserialize)]
struct RawThemeSet {
    themes: Vec<RawTheme>,
}

/// Parses one `#rrggbb` / `#rrggbbaa` colour string; anything else falls
/// back to the given colour so a renamed token can never blank a card.
fn color_or(raw: Option<&String>, fallback: Hsla) -> Hsla {
    let Some(raw) = raw else {
        return fallback;
    };
    let digits = raw.strip_prefix('#').unwrap_or(raw);
    let value = match u32::from_str_radix(digits, 16) {
        Ok(value) => value,
        Err(_) => return fallback,
    };
    if digits.len() == 8 {
        rgba(value).into()
    } else if digits.len() == 6 {
        rgba(value << 8 | 0xff).into()
    } else {
        fallback
    }
}

/// Parses a syntax colour from the highlight section's style entries.
fn syntax_color(highlight: &RawHighlight, style: &str, fallback: Hsla) -> Hsla {
    let raw = highlight.syntax.get(style).and_then(|s| s.color.as_ref());
    color_or(raw, fallback)
}

/// The gallery entries, parsed once from the embedded set.
pub fn gallery() -> &'static [GalleryTheme] {
    static GALLERY: OnceLock<Vec<GalleryTheme>> = OnceLock::new();
    GALLERY.get_or_init(|| {
        let Ok(set) = serde_json::from_str::<RawThemeSet>(THEME_SET_JSON) else {
            return Vec::new();
        };
        // The editor surface comes from the highlight section (where the
        // syntax colours live); the rest from the UI colour map.
        let editor_color = |theme: &RawTheme, key: &str| -> Option<String> {
            theme
                .highlight
                .editor
                .get(key)
                .and_then(|value| value.as_str())
                .map(str::to_string)
        };
        let for_name = |name: &str, settings: Theme| -> Option<GalleryTheme> {
            let theme = set.themes.iter().find(|theme| theme.name == name)?;
            let colors = &theme.colors;
            let get = |key: &str| colors.get(key);
            Some(GalleryTheme {
                settings,
                name: registry_name_for(settings)?,
                description: description_for(name),
                background: color_or(get("background"), Hsla::default()),
                chrome: color_or(get("title_bar.background"), Hsla::default()),
                tab: color_or(get("tab.active.background"), Hsla::default()),
                editor: color_or(
                    editor_color(theme, "editor.background").as_ref(),
                    Hsla::default(),
                ),
                accent: color_or(get("accent.background"), Hsla::default()),
                syntax: [
                    syntax_color(&theme.highlight, "keyword", Hsla::default()),
                    syntax_color(&theme.highlight, "string", Hsla::default()),
                    syntax_color(&theme.highlight, "comment", Hsla::default()),
                ],
            })
        };
        [
            for_name("OLED Black", Theme::OledBlack),
            for_name("Fluent", Theme::Fluent),
            for_name("Glass", Theme::Glass),
        ]
        .into_iter()
        .flatten()
        .collect()
    })
}

/// Registers the embedded colour schemes with the UI toolkit's theme
/// registry. Runs once at startup, before the saved scheme is applied.
pub fn install_builtin_themes(cx: &mut App) {
    if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(THEME_SET_JSON) {
        eprintln!("the embedded theme set failed to load: {error}");
    }
    // The toolkit's own Light and Dark modes fall back to neutral
    // defaults whose accent is a barely-visible grey, so the mode
    // schemes come from the same set as the gallery: the prototype's
    // blue accent, the surfaces its light and dark mock-ups use. Both
    // mode themes and System's mode switch wear them from here on.
    let themes = ThemeRegistry::global(cx).themes().clone();
    UiTheme::update(cx, |ui| {
        if let Some(light) = themes.get("Light") {
            ui.light_theme = light.clone();
        }
        if let Some(dark) = themes.get("Dark") {
            ui.dark_theme = dark.clone();
        }
    });
}

/// Applies the editor's font preferences to the toolkit's global theme:
/// every editor renders with the theme's monospace family and size, so
/// the preference lands there. The logical name `monospace` (and an
/// empty string) keeps the platform's resolved default family untouched.
pub fn apply_editor_font(family: &str, size: f64, cx: &mut App) {
    UiTheme::update(cx, |ui| {
        if !family.is_empty() && family != "monospace" {
            ui.mono_font_family = family.to_string().into();
        }
        ui.mono_font_size = gpui_kit::px(size as f32);
    });
}

/// Applies the persisted colour scheme: the built-in light and dark
/// schemes through the toolkit's mode switch, the named schemes from
/// the registry, and System follows the operating system.
pub fn apply_theme(theme: Theme, cx: &mut App) {
    let name = match theme {
        Theme::System => {
            UiTheme::sync_system_appearance(None, cx);
            return;
        }
        Theme::Light => return UiTheme::change(ThemeMode::Light, None, cx),
        Theme::Dark => return UiTheme::change(ThemeMode::Dark, None, cx),
        Theme::OledBlack => "OLED Black",
        Theme::Fluent => "Fluent",
        // Spatial was retired from the gallery (the reference dropped
        // it); a preference that still names it wears OLED Black, its
        // closest dark cousin, rather than nothing.
        Theme::Spatial => "OLED Black",
        Theme::Glass => "Glass",
    };
    let Some(config) = ThemeRegistry::global(cx).themes().get(name).cloned() else {
        // A missing registration falls back to the mode's default so a
        // hand-edited preference cannot start a colourless window.
        eprintln!("theme {name:?} is not registered; the default applies");
        let mode = if matches!(theme, Theme::OledBlack) {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        return UiTheme::change(mode, None, cx);
    };
    UiTheme::update(cx, |ui| ui.apply_config(&config));
}

/// The registered theme's name for a persisted preference value, `None`
/// for System, Light, and Dark, which the toolkit's own modes cover.
pub fn registry_name_for(theme: Theme) -> Option<&'static str> {
    match theme {
        Theme::OledBlack => Some("OLED Black"),
        Theme::Fluent => Some("Fluent"),
        // The retired scheme maps onto its closest dark cousin.
        Theme::Spatial => Some("OLED Black"),
        Theme::Glass => Some("Glass"),
        _ => None,
    }
}

/// A one-line description for a scheme, shown on its gallery card.
fn description_for(name: &str) -> &'static str {
    match name {
        "OLED Black" => "Pure black surfaces; easy on OLED screens",
        "Fluent" => "The light Windows desktop look",
        "Glass" => "Airy light surfaces with soft indigo",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_theme_set_parses() {
        let set = serde_json::from_str::<RawThemeSet>(THEME_SET_JSON)
            .expect("the embedded theme set is valid");
        let names: Vec<&str> = set.themes.iter().map(|t| t.name.as_str()).collect();
        // The gallery schemes in v2.2 prototype order, then the Light and
        // Dark mode schemes the toolkit's mode switch wears.
        assert_eq!(names, ["OLED Black", "Fluent", "Glass", "Light", "Dark"]);
        // Every scheme defines the surfaces the gallery preview paints.
        for theme in &set.themes {
            for key in [
                "background",
                "foreground",
                "title_bar.background",
                "tab.active.background",
                "accent.background",
            ] {
                assert!(theme.colors.contains_key(key), "{} lacks {key}", theme.name);
            }
        }
    }

    #[test]
    fn the_gallery_covers_every_named_scheme() {
        let gallery = gallery();
        let names: Vec<&str> = gallery.iter().map(|t| t.name).collect();
        assert_eq!(names, ["OLED Black", "Fluent", "Glass"]);
        for theme in gallery {
            assert!(registry_name_for(theme.settings).is_some());
        }
    }

    #[test]
    fn the_retired_spatial_preference_maps_onto_oled_black() {
        assert_eq!(registry_name_for(Theme::Spatial), Some("OLED Black"));
    }

    #[test]
    fn hex_colors_parse_with_and_without_alpha() {
        let opaque = color_or(Some(&"ff0000".to_string()), Hsla::default());
        assert_eq!(opaque, rgba(0xff0000ff).into());
        let translucent = color_or(Some(&"ff000080".to_string()), Hsla::default());
        assert_eq!(translucent, rgba(0xff000080).into());
        // Anything unparsable keeps the fallback.
        let fallback = rgba(0x123456ff).into();
        assert_eq!(
            color_or(Some(&"neutral-950".to_string()), fallback),
            fallback
        );
        assert_eq!(color_or(None, fallback), fallback);
    }
}
