// Dark theme colors, in RGB.
pub const BG: (u8, u8, u8) = (24, 27, 33);
pub const BG_LIGHT: (u8, u8, u8) = (32, 37, 46);
pub const TEXT: (u8, u8, u8) = (224, 228, 236);
pub const TEXT_DIM: (u8, u8, u8) = (154, 163, 178);
pub const GRID: (u8, u8, u8) = (48, 54, 66);
pub const OK_COLOR: (u8, u8, u8) = (74, 222, 128);
pub const BAD_COLOR: (u8, u8, u8) = (248, 113, 113);
pub const MISSING_COLOR: (u8, u8, u8) = (251, 191, 36);
pub const ACCENT: (u8, u8, u8) = (86, 156, 214);

/// Pack RGB into a Win32 COLORREF (0x00BBGGRR).
pub const fn colorref(color: (u8, u8, u8)) -> u32 {
    (color.0 as u32) | ((color.1 as u32) << 8) | ((color.2 as u32) << 16)
}
