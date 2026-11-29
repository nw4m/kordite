// RTL text helper for Arabic/Hebrew in egui
// egui doesn't support BiDi natively, so we reorder runs ourselves using unicode-bidi

use unicode_bidi::{BidiInfo, Level};

/// Returns true if the string contains any RTL characters (Arabic, Hebrew, etc.)
pub fn has_rtl(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32,
            // Arabic
            0x0600..=0x06FF |
            0x0750..=0x077F |
            0xFB50..=0xFDFF |
            0xFE70..=0xFEFF |
            // Hebrew
            0x0590..=0x05FF |
            0xFB1D..=0xFB4F
        )
    })
}

/// Reorder a string for display in a LTR-only renderer (like egui).
/// For pure Arabic text this reverses the logical order to visual order.
/// For mixed content it reorders each paragraph using the unicode-bidi algorithm.
pub fn visual_order(text: &str) -> String {
    if !has_rtl(text) {
        return text.to_string();
    }

    let bidi = BidiInfo::new(text, None);

    // process paragraph by paragraph
    let mut result = String::with_capacity(text.len());

    for para in &bidi.paragraphs {
        let line = para.range.clone();
        let display = bidi.reorder_line(para, line);
        result.push_str(&display);
    }

    result
}

/// Strip channel name decorations (emoji, symbols) for display
/// when the font doesn't support them, replace with nothing rather than □
pub fn clean_channel_name(name: &str) -> String {
    // keep only printable ASCII + Arabic + common Latin extended
    // this avoids boxes for unsupported emoji in channel names
    name.chars().filter(|c| {
        let n = *c as u32;
        // basic latin + latin extended
        n < 0x2000 ||
        // Arabic block
        matches!(n, 0x0600..=0x06FF | 0x0750..=0x077F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF) ||
        // Cyrillic
        matches!(n, 0x0400..=0x04FF) ||
        // Greek
        matches!(n, 0x0370..=0x03FF) ||
        // common punctuation
        matches!(n, 0x2010..=0x2027 | 0x2030..=0x205E)
    }).collect()
}
