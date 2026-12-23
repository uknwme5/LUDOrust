//! Colour palette and shared visual constants.

use crate::render::Color;

pub const BG_TOP: Color = Color::hex(0x1B2350);
pub const BG_BOTTOM: Color = Color::hex(0x080C1E);
pub const INK: Color = Color::hex(0x121936);
pub const INK_SOFT: Color = Color::hex(0x39415F);
pub const TEXT: Color = Color::hex(0xF8F6F0);
pub const MUTED: Color = Color::hex(0xA8B1D6);
pub const MUTED_DARK: Color = Color::hex(0x6B759C);

pub const CARD_BG: Color = Color::hex(0x151D42);
pub const CARD_BG_LIGHT: Color = Color::hex(0x1E2958);
pub const CARD_BORDER: Color = Color::hex(0x33407A);
pub const GOLD: Color = Color::hex(0xFFD15C);
pub const GOLD_DUST: Color = Color::hex(0xF3B53F);
pub const ORANGE: Color = Color::hex(0xFF8A4C);
pub const CREAM: Color = Color::hex(0xFFF3DC);

pub const BOARD_BG_TOP: Color = Color::hex(0xFFFCF6);
pub const BOARD_BG_BOTTOM: Color = Color::hex(0xF5EBDD);
pub const CELL_BG: Color = Color::hex(0xFFFFFF);
pub const CELL_BORDER: Color = Color::hex(0xDDD4C6);
pub const YARD_PANEL: Color = Color::hex(0xFFFBF4);

pub const PLAYER_COLORS: [Color; 4] = [
    Color::hex(0xF04B4B), // Red
    Color::hex(0x26B868), // Green
    Color::hex(0xF6BD2F), // Yellow
    Color::hex(0x3B7DF5), // Blue
];

pub const PLAYER_LIGHTS: [Color; 4] = [
    Color::hex(0xFF8A7A),
    Color::hex(0x63E39A),
    Color::hex(0xFFE083),
    Color::hex(0x84B4FF),
];

pub const PLAYER_DARKS: [Color; 4] = [
    Color::hex(0xA82433),
    Color::hex(0x116C3E),
    Color::hex(0xA56C06),
    Color::hex(0x1C4BAE),
];

pub const PLAYER_NAMES: [&str; 4] = ["RED", "GREEN", "YELLOW", "BLUE"];
pub const CPU_NAMES: [&str; 4] = ["YOU", "CPU 1", "CPU 2", "CPU 3"];

/// Text colour that stays readable on top of a player's solid colour.
pub fn on_player_color(player: usize) -> Color {
    if player == 2 {
        Color::hex(0x2A1C00) // dark brown on yellow
    } else {
        Color::hex(0xFFFFFF)
    }
}
