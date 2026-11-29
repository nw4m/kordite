// Colors copied directly from Serein's design.rs (Standard Dark variant)
// https://github.com/ViceVerse-cz/Serein/blob/main/crates/ui/src/design.rs
use egui::{Color32, Context, CornerRadius, Visuals, Margin, FontData, FontDefinitions, FontFamily};

pub struct DiscordTheme;

impl DiscordTheme {
    pub const BG_DARKEST:  Color32 = Color32::from_rgb(0x0e, 0x0e, 0x10);
    pub const BG_DARK:     Color32 = Color32::from_rgb(0x14, 0x14, 0x16);
    pub const BG_MID:      Color32 = Color32::from_rgb(0x18, 0x18, 0x1b);
    pub const BG_INPUT:    Color32 = Color32::from_rgb(0x20, 0x20, 0x23);
    pub const BG_HOVER:    Color32 = Color32::from_rgb(0x24, 0x24, 0x27);
    pub const BG_SELECTED: Color32 = Color32::from_rgb(0x2e, 0x2e, 0x32);
    pub const BORDER:      Color32 = Color32::from_rgb(0x27, 0x27, 0x2a);
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xed, 0xed, 0xef);
    pub const TEXT_MUTED:   Color32 = Color32::from_rgb(0xcf, 0xcf, 0xd4);
    pub const TEXT_DARK:    Color32 = Color32::from_rgb(0x94, 0x94, 0x9c);
    pub const BLURPLE:     Color32 = Color32::from_rgb(0x1a, 0x72, 0xe8);
    pub const GREEN:       Color32 = Color32::from_rgb(0x2f, 0xb8, 0x7a);
    pub const RED:         Color32 = Color32::from_rgb(0xef, 0x55, 0x61);
    pub const YELLOW:      Color32 = Color32::from_rgb(0xe8, 0xa3, 0x3d);
    pub const LINK:        Color32 = Color32::from_rgb(0x54, 0xab, 0xff);
    pub const MENTION_BG:  Color32 = Color32::from_rgba_premultiplied(0x07, 0x22, 0x46, 0x4c);
    pub const MENTION_BAR: Color32 = Color32::from_rgb(0xbc, 0xd9, 0xff);
}

pub fn apply(ctx: &Context) {
    // ── fonts ──────────────────────────────────────────────────────────
    let mut fonts = FontDefinitions::default();

    // embed NotoSans (Latin/Cyrillic) + NotoSansArabic
    fonts.font_data.insert(
        "NotoSans".to_owned(),
        FontData::from_static(include_bytes!("../../assets/NotoSans.ttf")).into(),
    );
    fonts.font_data.insert(
        "NotoSansArabic".to_owned(),
        FontData::from_static(include_bytes!("../../assets/NotoSansArabic.ttf")).into(),
    );

    // try to load emoji font from system (NotoColorEmoji or any available)
    let emoji_paths = [
        "/usr/share/fonts/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
        "/System/Library/Fonts/Apple Color Emoji.ttc",
        "C:/Windows/Fonts/seguiemj.ttf",
    ];
    for path in &emoji_paths {
        if let Ok(data) = std::fs::read(path) {
            fonts.font_data.insert(
                "Emoji".to_owned(),
                FontData::from_owned(data).into(),
            );
            break;
        }
    }

    // font priority: NotoSans → NotoSansArabic → Emoji → egui default
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let list = fonts.families.entry(family).or_default();
        // insert our fonts at the front, before egui's built-in Ubuntu/Hack
        list.insert(0, "NotoSansArabic".to_owned());
        list.insert(0, "NotoSans".to_owned());
        // emoji at the end as fallback
        if fonts.font_data.contains_key("Emoji") {
            list.push("Emoji".to_owned());
        }
    }

    ctx.set_fonts(fonts);

    // ── visuals ────────────────────────────────────────────────────────
    let mut visuals = Visuals::dark();
    visuals.window_fill       = DiscordTheme::BG_MID;
    visuals.panel_fill        = DiscordTheme::BG_MID;
    visuals.faint_bg_color    = DiscordTheme::BG_DARK;
    visuals.extreme_bg_color  = DiscordTheme::BG_INPUT;

    let r4 = CornerRadius::same(4);
    let r8 = CornerRadius::same(8);

    visuals.widgets.noninteractive.bg_fill         = DiscordTheme::BG_DARK;
    visuals.widgets.noninteractive.fg_stroke.color = DiscordTheme::TEXT_MUTED;
    visuals.widgets.noninteractive.corner_radius   = r4;
    visuals.widgets.noninteractive.bg_stroke.color = DiscordTheme::BORDER;
    visuals.widgets.noninteractive.bg_stroke.width = 1.0;

    visuals.widgets.inactive.bg_fill         = DiscordTheme::BG_INPUT;
    visuals.widgets.inactive.fg_stroke.color = DiscordTheme::TEXT_MUTED;
    visuals.widgets.inactive.corner_radius   = r8;

    visuals.widgets.hovered.bg_fill         = DiscordTheme::BG_HOVER;
    visuals.widgets.hovered.fg_stroke.color = DiscordTheme::TEXT_PRIMARY;
    visuals.widgets.hovered.corner_radius   = r8;

    visuals.widgets.active.bg_fill         = DiscordTheme::BLURPLE;
    visuals.widgets.active.fg_stroke.color = DiscordTheme::TEXT_PRIMARY;
    visuals.widgets.active.corner_radius   = r8;

    visuals.selection.bg_fill      = DiscordTheme::BLURPLE;
    visuals.selection.stroke.color = DiscordTheme::TEXT_PRIMARY;
    visuals.override_text_color    = Some(DiscordTheme::TEXT_PRIMARY);
    visuals.window_stroke.color    = DiscordTheme::BORDER;
    visuals.window_stroke.width    = 1.0;
    visuals.window_corner_radius   = r8;

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing   = egui::vec2(8.0, 4.0);
    style.spacing.window_margin  = Margin::same(0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    ctx.set_style(style);
}
