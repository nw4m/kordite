// Layout reference: Serein (https://github.com/ViceVerse-cz/Serein)
// RAIL_WIDTH=64, RAIL_TILE=40, channel rows, message rows - all match Serein's exact values

use egui::*;
use super::theme::DiscordTheme;

/// Serein's exact rail constants
pub const RAIL_WIDTH: f32 = 64.0;
pub const RAIL_TILE: f32 = 40.0;

/// Simple text-label server button (for home/@)
pub fn server_button_text(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let (outer, response) = ui.allocate_exact_size(vec2(RAIL_WIDTH, 48.0), Sense::click());
    if !ui.is_rect_visible(outer) { return response; }

    let painter = ui.painter();
    let hovered = response.hovered();

    let pill_h: f32 = if selected { 40.0 } else if hovered { 20.0 } else { 0.0 };
    if pill_h > 0.0 {
        let pr = Rect::from_min_size(
            outer.left_top() + vec2(0.0, (48.0 - pill_h) / 2.0),
            vec2(4.0, pill_h),
        );
        painter.rect_filled(pr, CornerRadius::same(2), DiscordTheme::TEXT_PRIMARY);
    }

    let tile = Rect::from_center_size(outer.center() + vec2(2.0, 0.0), vec2(RAIL_TILE, RAIL_TILE));
    let rounding: u8 = if selected || hovered { 14 } else { 20 };
    let bg = if selected { DiscordTheme::BLURPLE }
             else if hovered { DiscordTheme::BG_HOVER }
             else { DiscordTheme::BG_DARK };

    painter.rect_filled(tile, CornerRadius::same(rounding), bg);
    painter.text(tile.center(), Align2::CENTER_CENTER, label,
        FontId::proportional(16.0),
        if selected { Color32::WHITE } else { DiscordTheme::TEXT_MUTED });

    response
}

/// Letter avatar allocated inside a ui (for sidebar/messages fallback)
pub fn avatar_rect(ui: &mut Ui, letter: &str, size: f32, selected: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if !ui.is_rect_visible(rect) { return; }
    let rounding = if selected { 14u8 } else { (size / 2.0) as u8 };
    let color = avatar_color(letter);
    ui.painter().rect_filled(rect, CornerRadius::same(rounding), color);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER,
        letter.chars().next().unwrap_or('?').to_uppercase().to_string(),
        FontId::proportional(size * 0.42), Color32::WHITE);
}

// ── server rail button ─────────────────────────────────────────────────────────
// Exact squircle + pill indicator from Serein's guild_folders.rs / notifications.rs
pub fn server_button(ui: &mut Ui, letter: &str, selected: bool, has_notif: bool) -> Response {
    let (outer_rect, response) =
        ui.allocate_exact_size(vec2(RAIL_WIDTH, 48.0), Sense::click());

    if !ui.is_rect_visible(outer_rect) {
        return response;
    }

    let painter = ui.painter();
    let hovered = response.hovered();

    // ── pill indicator on the left ─────────────────────────────────────
    let pill_h: f32 = if selected {
        40.0
    } else if hovered {
        20.0
    } else {
        0.0
    };
    if pill_h > 0.0 {
        let pill_rect = Rect::from_min_size(
            outer_rect.left_top() + vec2(0.0, (48.0 - pill_h) / 2.0),
            vec2(4.0, pill_h),
        );
        painter.rect_filled(pill_rect, CornerRadius::same(2), DiscordTheme::TEXT_PRIMARY);
    }

    // ── tile ───────────────────────────────────────────────────────────
    // Centred in the 64px column, offset by 4px for the pill gap like Serein
    let tile_rect = Rect::from_center_size(
        outer_rect.center() + vec2(2.0, 0.0),
        vec2(RAIL_TILE, RAIL_TILE),
    );

    // Squircle: selected/hovered → r14, idle → r20 (full circle)
    let rounding: u8 = if selected || hovered { 14 } else { 20 };
    let bg = if selected {
        DiscordTheme::BLURPLE
    } else if hovered {
        DiscordTheme::BG_HOVER
    } else {
        DiscordTheme::BG_DARK
    };

    painter.rect_filled(tile_rect, CornerRadius::same(rounding), bg);

    // Letter / icon
    let first = letter.chars().next().unwrap_or('?').to_uppercase().to_string();
    painter.text(
        tile_rect.center(),
        Align2::CENTER_CENTER,
        first,
        FontId::proportional(15.0),
        if selected { Color32::WHITE } else { DiscordTheme::TEXT_MUTED },
    );

    // Notification dot (bottom-right corner)
    if has_notif {
        let dot = tile_rect.right_bottom() + vec2(-2.0, -2.0);
        painter.circle_filled(dot, 7.0, DiscordTheme::BG_DARKEST);
        painter.circle_filled(dot, 5.0, DiscordTheme::RED);
    }

    response
}

// ── channel row ───────────────────────────────────────────────────────────────
// Serein: 32px height for each channel row, 8px left inset, # prefix, text muted → strong
pub fn channel_row(ui: &mut Ui, name: &str, selected: bool, has_unread: bool) -> Response {
    let desired = vec2(ui.available_width(), 32.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter();

    // Background
    if selected || response.hovered() {
        let bg = if selected {
            DiscordTheme::BG_SELECTED
        } else {
            DiscordTheme::BG_HOVER
        };
        let inner = rect.shrink2(vec2(8.0, 1.0));
        painter.rect_filled(inner, CornerRadius::same(4), bg);
    }

    let text_color = if selected || has_unread {
        DiscordTheme::TEXT_PRIMARY
    } else {
        DiscordTheme::TEXT_DARK
    };

    // # hash symbol
    painter.text(
        rect.left_center() + vec2(16.0, 0.0),
        Align2::LEFT_CENTER,
        "#",
        FontId::proportional(15.0),
        text_color.gamma_multiply(0.5),
    );

    // Channel name - truncated to fit
    let name_x = rect.left() + 32.0;
    let max_w = rect.right() - name_x - 12.0;
    let galley = painter.layout(
        name.to_string(),
        FontId::proportional(14.0),
        text_color,
        max_w,
    );
    painter.galley(pos2(name_x, rect.center().y - galley.rect.height() / 2.0), galley, text_color);

    // Unread dot
    if has_unread && !selected {
        painter.circle_filled(
            rect.right_center() + vec2(-16.0, 0.0),
            4.0,
            DiscordTheme::TEXT_PRIMARY,
        );
    }

    response
}

// ── avatar circle ─────────────────────────────────────────────────────────────
// Serein: 40px avatars in messages, 32px in sidebar user panel
pub fn avatar(ui: &mut Ui, letter: &str, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    // Serein uses rounded squares (CornerRadius ~30%) for avatars
    painter.rect_filled(rect, CornerRadius::same((size * 0.3) as u8), color);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        letter.chars().next().unwrap_or('?').to_uppercase().to_string(),
        FontId::proportional(size * 0.42),
        Color32::WHITE,
    );
}

// ── message row ───────────────────────────────────────────────────────────────
// Serein: 40px avatar, 16px left pad, author bold + timestamp muted, content on next line
pub fn message_row(ui: &mut Ui, author: &str, timestamp: &str, content: &str, is_mention: bool) {
    let available_width = ui.available_width();
    let avatar_size = 40.0;
    let left_pad = 16.0;
    let gap = 12.0;

    ui.scope(|ui| {
        ui.set_max_width(available_width);

        // Mention: left yellow bar + tinted background
        if is_mention {
            let rect = ui.available_rect_before_wrap();
            let bar_rect = Rect::from_min_size(rect.left_top(), vec2(3.0, rect.height()));
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, vec2(available_width, rect.height())),
                CornerRadius::ZERO,
                DiscordTheme::MENTION_BG,
            );
            ui.painter().rect_filled(bar_rect, CornerRadius::ZERO, DiscordTheme::MENTION_BAR);
        }

        ui.horizontal_top(|ui| {
            ui.add_space(left_pad);

            // Avatar
            let letter = author.chars().next().unwrap_or('?').to_uppercase().to_string();
            avatar(ui, &letter, avatar_size, avatar_color(&letter));

            ui.add_space(gap);

            // Text column - constrained so long content wraps
            let text_w = (available_width - left_pad - avatar_size - gap - left_pad).max(80.0);
            ui.vertical(|ui| {
                ui.set_max_width(text_w);

                // Author name + timestamp on same line
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(author)
                            .color(DiscordTheme::TEXT_PRIMARY)
                            .size(15.0)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(timestamp)
                            .color(DiscordTheme::TEXT_DARK)
                            .size(11.0),
                    );
                });

                // Message content
                ui.label(
                    RichText::new(content)
                        .color(DiscordTheme::TEXT_MUTED)
                        .size(15.0),
                );
            });
        });
    });

    ui.add_space(4.0);
}

// ── DM row ────────────────────────────────────────────────────────────────────
// Like channel_row but shows @ prefix and avatar color instead of #
pub fn dm_row(ui: &mut Ui, name: &str, selected: bool) -> Response {
    let desired = vec2(ui.available_width(), 36.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter();

    if selected || response.hovered() {
        let bg = if selected { DiscordTheme::BG_SELECTED } else { DiscordTheme::BG_HOVER };
        painter.rect_filled(rect.shrink2(vec2(8.0, 1.0)), CornerRadius::same(4), bg);
    }

    let text_color = if selected { DiscordTheme::TEXT_PRIMARY } else { DiscordTheme::TEXT_DARK };
    let first = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    let color = avatar_color(&first);

    // small avatar circle
    let av_rect = Rect::from_center_size(
        rect.left_center() + vec2(26.0, 0.0),
        vec2(24.0, 24.0),
    );
    painter.rect_filled(av_rect, CornerRadius::same(12), color);
    painter.text(av_rect.center(), Align2::CENTER_CENTER, &first,
        FontId::proportional(11.0), Color32::WHITE);

    // name
    let name_x = rect.left() + 54.0;
    let max_w = rect.right() - name_x - 8.0;
    let galley = painter.layout(name.to_string(), FontId::proportional(14.0), text_color, max_w);
    painter.galley(pos2(name_x, rect.center().y - galley.rect.height() / 2.0), galley, text_color);

    response
}

// ── helpers ───────────────────────────────────────────────────────────────────

pub fn avatar_color_pub(letter: &str) -> Color32 {
    avatar_color(letter)
}

fn avatar_color(letter: &str) -> Color32 {
    // Same 7-color palette as Serein's role colors
    const COLORS: [Color32; 7] = [
        Color32::from_rgb(0x1a, 0x72, 0xe8), // accent blue
        Color32::from_rgb(0x2f, 0xb8, 0x7a), // green
        Color32::from_rgb(0xef, 0x55, 0x61), // red
        Color32::from_rgb(0xe8, 0xa3, 0x3d), // yellow
        Color32::from_rgb(0x54, 0xab, 0xff), // link blue
        Color32::from_rgb(0xeb, 0x45, 0x9e), // pink
        Color32::from_rgb(0x9c, 0x59, 0xd1), // purple
    ];
    let idx = letter.chars().next().map(|c| c as usize).unwrap_or(0) % COLORS.len();
    COLORS[idx]
}
