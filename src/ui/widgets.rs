// reusable UI widgets - avatar, server button, channel row, message row
// layout reference: Serein (https://github.com/ViceVerse-cz/Serein)
// discord color tokens from their web CSS

use egui::*;
use super::theme::DiscordTheme;

// colored circle with a letter - used for avatars and server icons
pub fn avatar(ui: &mut Ui, letter: &str, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.circle_filled(rect.center(), size / 2.0, color);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            letter.chars().next().unwrap_or('?').to_uppercase().to_string(),
            FontId::proportional(size * 0.42),
            DiscordTheme::TEXT_PRIMARY,
        );
    }
}

// server icon button in the left bar - squircle shape like discord
pub fn server_button(ui: &mut Ui, letter: &str, selected: bool, has_notif: bool) -> Response {
    let size = 48.0;
    let icon_size = 40.0;
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let hovered = response.hovered();

        // the pill indicator on the left
        let pill_h = if selected { 40.0 } else if hovered { 20.0 } else { 0.0 };
        if pill_h > 0.0 {
            let pill_rect = Rect::from_min_size(
                rect.left_top() + vec2(0.0, (size - pill_h) / 2.0),
                vec2(4.0, pill_h),
            );
            painter.rect_filled(pill_rect, egui::CornerRadius::same(2), DiscordTheme::TEXT_PRIMARY);
        }

        // the icon itself
        let icon_rect = Rect::from_center_size(
            rect.center() + vec2(2.0, 0.0),
            vec2(icon_size, icon_size),
        );

        let rounding = if selected || hovered { 14u8 } else { 20u8 };
        let bg = if selected {
            DiscordTheme::BLURPLE
        } else if hovered {
            DiscordTheme::BG_HOVER
        } else {
            DiscordTheme::BG_DARK
        };

        painter.rect_filled(icon_rect, egui::CornerRadius::same(rounding), bg);
        painter.text(
            icon_rect.center(),
            Align2::CENTER_CENTER,
            letter.chars().next().unwrap_or('?').to_uppercase().to_string(),
            FontId::proportional(16.0),
            DiscordTheme::TEXT_PRIMARY,
        );

        // notification dot
        if has_notif {
            let dot_center = icon_rect.right_bottom() + vec2(-2.0, -2.0);
            painter.circle_filled(dot_center, 7.0, DiscordTheme::BG_DARKEST);
            painter.circle_filled(dot_center, 5.0, DiscordTheme::RED);
        }
    }

    response
}

// channel row in the sidebar
pub fn channel_row(ui: &mut Ui, name: &str, selected: bool, has_unread: bool) -> Response {
    let desired = vec2(ui.available_width(), 32.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();

        if selected || response.hovered() {
            let bg = if selected { DiscordTheme::BG_SELECTED } else { DiscordTheme::BG_HOVER };
            let inner = rect.shrink2(vec2(8.0, 1.0));
            painter.rect_filled(inner, egui::CornerRadius::same(4), bg);
        }

        let text_color = if selected {
            DiscordTheme::TEXT_PRIMARY
        } else if has_unread {
            DiscordTheme::TEXT_PRIMARY
        } else {
            DiscordTheme::TEXT_DARK
        };

        let font = FontId::proportional(14.0);

        // # symbol
        painter.text(
            rect.left_center() + vec2(16.0, 0.0),
            Align2::LEFT_CENTER,
            "#",
            FontId::proportional(16.0),
            text_color.linear_multiply(0.6),
        );

        // channel name
        let name_pos = rect.left_center() + vec2(32.0, 0.0);
        let galley = painter.layout_no_wrap(name.to_string(), font, text_color);
        let max_w = rect.width() - 40.0;
        if galley.rect.width() > max_w {
            // truncate with ellipsis
            let short = painter.layout(
                name.to_string(),
                FontId::proportional(14.0),
                text_color,
                max_w,
            );
            painter.galley(name_pos, short, text_color);
        } else {
            painter.galley(name_pos, galley, text_color);
        }

        // unread dot
        if has_unread && !selected {
            let dot = rect.right_center() + vec2(-16.0, 0.0);
            painter.circle_filled(dot, 4.0, DiscordTheme::TEXT_PRIMARY);
        }
    }

    response
}

// single message row - author + timestamp on top, content below
pub fn message_row(ui: &mut Ui, author: &str, timestamp: &str, content: &str, is_mention: bool) {
    let mention_bar_w = 3.0;
    let avatar_size = 36.0;
    let pad = 16.0;

    let available_width = ui.available_width();

    // allocate a vertical region so the scroll area knows the full height
    ui.scope(|ui| {
        ui.set_max_width(available_width);

        // mention: yellow left bar + tinted background
        if is_mention {
            let rect = ui.available_rect_before_wrap();
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, vec2(available_width, rect.height())),
                egui::CornerRadius::ZERO,
                DiscordTheme::MENTION_BG,
            );
            ui.painter().rect_filled(
                Rect::from_min_size(rect.left_top(), vec2(mention_bar_w, rect.height())),
                egui::CornerRadius::ZERO,
                DiscordTheme::MENTION_BAR,
            );
        }

        ui.horizontal_top(|ui| {
            ui.add_space(pad);

            // avatar
            let letter = author.chars().next().unwrap_or('?').to_uppercase().to_string();
            let color = avatar_color(&letter);
            avatar(ui, &letter, avatar_size, color);

            ui.add_space(8.0);

            // text side - constrain width so content wraps instead of going infinite
            let text_width = (available_width - pad - avatar_size - 8.0 - pad).max(100.0);
            ui.vertical(|ui| {
                ui.set_max_width(text_width);

                // author + timestamp
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(author)
                        .color(DiscordTheme::TEXT_PRIMARY)
                        .size(15.0)
                        .strong());
                    ui.add_space(4.0);
                    ui.label(RichText::new(timestamp)
                        .color(DiscordTheme::TEXT_DARK)
                        .size(12.0));
                });

                // message content - wrapped so it never blows out the layout
                ui.label(RichText::new(content)
                    .color(DiscordTheme::TEXT_MUTED)
                    .size(15.0));
            });

            ui.add_space(pad);
        });
    });

    ui.add_space(2.0);
}

// consistent color per user based on their name
pub fn avatar_color_pub(letter: &str) -> Color32 {
    avatar_color(letter)
}

fn avatar_color(letter: &str) -> Color32 {
    let colors = [
        Color32::from_rgb(0x58, 0x65, 0xf2),
        Color32::from_rgb(0x3b, 0xa5, 0x5c),
        Color32::from_rgb(0xed, 0x42, 0x45),
        Color32::from_rgb(0xf0, 0xb1, 0x32),
        Color32::from_rgb(0x00, 0xa8, 0xfc),
        Color32::from_rgb(0xeb, 0x45, 0x9e),
        Color32::from_rgb(0x9c, 0x59, 0xd1),
    ];
    let idx = letter.chars().next().map(|c| c as usize).unwrap_or(0) % colors.len();
    colors[idx]
}
