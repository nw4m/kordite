use egui::{Color32, Context, CornerRadius, Visuals, Margin, FontData, FontDefinitions, FontFamily};

pub struct DiscordTheme;

impl DiscordTheme {
    pub const BG_DARKEST:  Color32 = Color32::from_rgb(0x1e, 0x1f, 0x22);
    pub const BG_DARK:     Color32 = Color32::from_rgb(0x2b, 0x2d, 0x31);
    pub const BG_MID:      Color32 = Color32::from_rgb(0x31, 0x33, 0x38);
    pub const BG_INPUT:    Color32 = Color32::from_rgb(0x38, 0x3a, 0x40);
    pub const BG_HOVER:    Color32 = Color32::from_rgb(0x40, 0x42, 0x49);
    pub const BG_SELECTED: Color32 = Color32::from_rgb(0x40, 0x42, 0x49);

    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xf2, 0xf3, 0xf5);
    pub const TEXT_MUTED:   Color32 = Color32::from_rgb(0xb5, 0xba, 0xc1);
    pub const TEXT_DARK:    Color32 = Color32::from_rgb(0x80, 0x84, 0x8e);

    pub const BLURPLE:     Color32 = Color32::from_rgb(0x58, 0x65, 0xf2);
    pub const GREEN:       Color32 = Color32::from_rgb(0x23, 0xa5, 0x59);
    pub const RED:         Color32 = Color32::from_rgb(0xed, 0x42, 0x45);
    pub const YELLOW:      Color32 = Color32::from_rgb(0xf0, 0xb1, 0x32);

    pub const MENTION_BG:  Color32 = Color32::from_rgba_premultiplied(0x3c, 0x34, 0x16, 0xcc);
    pub const MENTION_BAR: Color32 = Color32::from_rgb(0xf0, 0xb1, 0x32);
}

pub fn apply(ctx: &Context) {
    // ── fonts ──────────────────────────────────────────────────────────
    // embed Noto Sans (Latin/Cyrillic/Greek) + Noto Sans Arabic
    // so channel names, usernames, and messages in any script render correctly
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "NotoSans".to_owned(),
        FontData::from_static(include_bytes!("../../assets/NotoSans.ttf")).into(),
    );
    fonts.font_data.insert(
        "NotoSansArabic".to_owned(),
        FontData::from_static(include_bytes!("../../assets/NotoSansArabic.ttf")).into(),
    );

    // push both fonts as fallbacks for Proportional and Monospace families
    // NotoSans first (covers most Latin), then Arabic as fallback
    if let Some(proportional) = fonts.families.get_mut(&FontFamily::Proportional) {
        proportional.insert(0, "NotoSans".to_owned());
        proportional.push("NotoSansArabic".to_owned());
    }
    if let Some(monospace) = fonts.families.get_mut(&FontFamily::Monospace) {
        monospace.push("NotoSans".to_owned());
        monospace.push("NotoSansArabic".to_owned());
    }

    ctx.set_fonts(fonts);
    let mut visuals = Visuals::dark();

    visuals.window_fill = DiscordTheme::BG_MID;
    visuals.panel_fill  = DiscordTheme::BG_MID;
    visuals.faint_bg_color   = DiscordTheme::BG_DARK;
    visuals.extreme_bg_color = DiscordTheme::BG_INPUT;

    let r4 = CornerRadius::same(4);

    visuals.widgets.noninteractive.bg_fill = DiscordTheme::BG_DARK;
    visuals.widgets.noninteractive.fg_stroke.color = DiscordTheme::TEXT_MUTED;
    visuals.widgets.noninteractive.corner_radius = r4;

    visuals.widgets.inactive.bg_fill = DiscordTheme::BG_INPUT;
    visuals.widgets.inactive.fg_stroke.color = DiscordTheme::TEXT_MUTED;
    visuals.widgets.inactive.corner_radius = r4;

    visuals.widgets.hovered.bg_fill = DiscordTheme::BG_HOVER;
    visuals.widgets.hovered.fg_stroke.color = DiscordTheme::TEXT_PRIMARY;
    visuals.widgets.hovered.corner_radius = r4;

    visuals.widgets.active.bg_fill = DiscordTheme::BLURPLE;
    visuals.widgets.active.fg_stroke.color = DiscordTheme::TEXT_PRIMARY;
    visuals.widgets.active.corner_radius = r4;

    visuals.selection.bg_fill = DiscordTheme::BLURPLE;
    visuals.selection.stroke.color = DiscordTheme::TEXT_PRIMARY;
    visuals.override_text_color = Some(DiscordTheme::TEXT_PRIMARY);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing  = egui::vec2(8.0, 4.0);
    style.spacing.window_margin = Margin::same(0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    ctx.set_style(style);
}
