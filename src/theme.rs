//! Curated Apple-editorial themes (Obsidian default, Watch Ultra, Desert Titanium,
//! VisionOS, Midnight, and high-contrast macOS Light) + infographic layout modes.

use egui::Color32;

use crate::i18n::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Wide16x9,
    Square1x1,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 2] = [ExportFormat::Wide16x9, ExportFormat::Square1x1];

    pub fn dimensions(self) -> (u32, u32) {
        match self {
            ExportFormat::Wide16x9 => (1920, 1080),
            ExportFormat::Square1x1 => (1080, 1080),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Wide16x9 => "16:9 (1920×1080)",
            ExportFormat::Square1x1 => "1:1 (1080×1080)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartLayout {
    /// Fusion of Apple Fitness Rings + Keynote Giant Typography
    UltraRings,
    /// Pure Editorial Apple Keynote Poster
    KeynotePoster,
    /// Classic Apple Bento Grid (with full daily schedule grid when deadline is active)
    BentoGrid,
}

impl ChartLayout {
    pub const ALL: [ChartLayout; 3] = [
        ChartLayout::UltraRings,
        ChartLayout::KeynotePoster,
        ChartLayout::BentoGrid,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ChartLayout::UltraRings, Lang::Pt) => "Ultra + Anéis",
            (ChartLayout::UltraRings, Lang::En) => "Ultra Rings",
            (ChartLayout::UltraRings, Lang::Es) => "Ultra Anillos",
            (ChartLayout::KeynotePoster, _) => "Keynote",
            (ChartLayout::BentoGrid, _) => "Bento Grid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTheme {
    Obsidian,
    WatchUltra,
    DesertTitanium,
    VisionOs,
    Midnight,
    Light,
}

impl AppTheme {
    pub const ALL: [AppTheme; 6] = [
        AppTheme::Obsidian,
        AppTheme::WatchUltra,
        AppTheme::DesertTitanium,
        AppTheme::VisionOs,
        AppTheme::Midnight,
        AppTheme::Light,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (AppTheme::Obsidian, _) => "Obsidian",
            (AppTheme::WatchUltra, _) => "Watch Ultra",
            (AppTheme::DesertTitanium, _) => "Desert Titanium",
            (AppTheme::VisionOs, _) => "VisionOS",
            (AppTheme::Midnight, _) => "Midnight",
            (AppTheme::Light, Lang::Pt) => "Claro",
            (AppTheme::Light, Lang::En) => "Light",
            (AppTheme::Light, Lang::Es) => "Claro",
        }
    }

    pub fn swatch(self) -> Color32 {
        match self {
            AppTheme::Obsidian => Color32::from_rgb(10, 132, 255),
            AppTheme::WatchUltra => Color32::from_rgb(255, 90, 31),
            AppTheme::DesertTitanium => Color32::from_rgb(212, 176, 140),
            AppTheme::VisionOs => Color32::from_rgb(100, 210, 255),
            AppTheme::Midnight => Color32::from_rgb(56, 152, 255),
            AppTheme::Light => Color32::from_rgb(185, 188, 198),
        }
    }

    pub fn matching_chart_theme(self) -> ChartTheme {
        match self {
            AppTheme::Obsidian => ChartTheme::Obsidian,
            AppTheme::WatchUltra => ChartTheme::WatchUltra,
            AppTheme::DesertTitanium => ChartTheme::DesertTitanium,
            AppTheme::VisionOs => ChartTheme::VisionOs,
            AppTheme::Midnight => ChartTheme::Midnight,
            AppTheme::Light => ChartTheme::Light,
        }
    }

    pub fn is_light(self) -> bool {
        matches!(self, AppTheme::Light)
    }

    pub fn palette(self) -> AppPalette {
        match self {
            AppTheme::Obsidian => AppPalette {
                studio: Color32::from_rgb(7, 7, 9),
                sidebar: Color32::from_rgb(14, 14, 17),
                status_bar: Color32::from_rgb(11, 11, 13),
                preview_frame: Color32::from_rgb(13, 13, 16),
                card: Color32::from_rgb(22, 22, 26),
                input: Color32::from_rgb(30, 30, 36),
                input_hover: Color32::from_rgb(42, 42, 50),
                pill: Color32::from_rgb(34, 34, 40),
                track: Color32::from_rgb(38, 38, 44),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                border_strong: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                text_primary: Color32::from_rgb(245, 245, 247),
                text_secondary: Color32::from_rgb(152, 152, 157),
                text_muted: Color32::from_rgb(108, 108, 114),
                accent: Color32::from_rgb(10, 132, 255),
                red: Color32::from_rgb(255, 69, 58),
                green: Color32::from_rgb(48, 209, 88),
            },
            AppTheme::WatchUltra => AppPalette {
                studio: Color32::from_rgb(5, 6, 7),
                sidebar: Color32::from_rgb(13, 15, 18),
                status_bar: Color32::from_rgb(10, 11, 14),
                preview_frame: Color32::from_rgb(14, 16, 19),
                card: Color32::from_rgb(20, 23, 27),
                input: Color32::from_rgb(28, 31, 37),
                input_hover: Color32::from_rgb(38, 42, 50),
                pill: Color32::from_rgb(30, 34, 40),
                track: Color32::from_rgb(40, 44, 52),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                border_strong: Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                text_primary: Color32::from_rgb(248, 249, 250),
                text_secondary: Color32::from_rgb(154, 160, 170),
                text_muted: Color32::from_rgb(108, 114, 124),
                accent: Color32::from_rgb(255, 90, 31),
                red: Color32::from_rgb(255, 69, 58),
                green: Color32::from_rgb(50, 215, 75),
            },
            AppTheme::DesertTitanium => AppPalette {
                studio: Color32::from_rgb(10, 9, 8),
                sidebar: Color32::from_rgb(18, 16, 14),
                status_bar: Color32::from_rgb(14, 13, 11),
                preview_frame: Color32::from_rgb(19, 17, 15),
                card: Color32::from_rgb(27, 24, 21),
                input: Color32::from_rgb(36, 32, 28),
                input_hover: Color32::from_rgb(48, 43, 38),
                pill: Color32::from_rgb(38, 34, 30),
                track: Color32::from_rgb(48, 43, 37),
                border: Color32::from_rgba_unmultiplied(212, 185, 150, 28),
                border_strong: Color32::from_rgba_unmultiplied(212, 185, 150, 52),
                text_primary: Color32::from_rgb(250, 247, 242),
                text_secondary: Color32::from_rgb(168, 158, 145),
                text_muted: Color32::from_rgb(122, 113, 102),
                accent: Color32::from_rgb(206, 168, 128),
                red: Color32::from_rgb(228, 98, 88),
                green: Color32::from_rgb(96, 200, 130),
            },
            AppTheme::VisionOs => AppPalette {
                studio: Color32::from_rgb(6, 7, 11),
                sidebar: Color32::from_rgb(13, 15, 22),
                status_bar: Color32::from_rgb(10, 12, 18),
                preview_frame: Color32::from_rgb(15, 18, 27),
                card: Color32::from_rgb(21, 25, 37),
                input: Color32::from_rgb(29, 34, 50),
                input_hover: Color32::from_rgb(39, 46, 66),
                pill: Color32::from_rgb(31, 37, 54),
                track: Color32::from_rgb(40, 47, 68),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 28),
                border_strong: Color32::from_rgba_unmultiplied(255, 255, 255, 52),
                text_primary: Color32::from_rgb(248, 250, 255),
                text_secondary: Color32::from_rgb(156, 166, 188),
                text_muted: Color32::from_rgb(112, 122, 146),
                accent: Color32::from_rgb(80, 196, 250),
                red: Color32::from_rgb(255, 69, 58),
                green: Color32::from_rgb(48, 209, 88),
            },
            AppTheme::Midnight => AppPalette {
                studio: Color32::from_rgb(5, 8, 18),
                sidebar: Color32::from_rgb(10, 15, 30),
                status_bar: Color32::from_rgb(8, 12, 24),
                preview_frame: Color32::from_rgb(11, 17, 34),
                card: Color32::from_rgb(16, 24, 44),
                input: Color32::from_rgb(23, 34, 60),
                input_hover: Color32::from_rgb(31, 46, 78),
                pill: Color32::from_rgb(24, 36, 62),
                track: Color32::from_rgb(30, 44, 74),
                border: Color32::from_rgba_unmultiplied(148, 185, 255, 24),
                border_strong: Color32::from_rgba_unmultiplied(148, 185, 255, 44),
                text_primary: Color32::from_rgb(242, 246, 255),
                text_secondary: Color32::from_rgb(148, 163, 194),
                text_muted: Color32::from_rgb(102, 118, 148),
                accent: Color32::from_rgb(56, 152, 255),
                red: Color32::from_rgb(255, 79, 68),
                green: Color32::from_rgb(48, 209, 88),
            },
            // High-contrast comfortable macOS Silver/Paper Light theme (zero glare, crisp dark ink)
            AppTheme::Light => AppPalette {
                studio: Color32::from_rgb(198, 203, 214),
                sidebar: Color32::from_rgb(214, 218, 228),
                status_bar: Color32::from_rgb(206, 210, 220),
                preview_frame: Color32::from_rgb(226, 230, 238),
                card: Color32::from_rgb(236, 239, 245),
                input: Color32::from_rgb(222, 226, 236),
                input_hover: Color32::from_rgb(208, 214, 226),
                pill: Color32::from_rgb(212, 217, 228),
                track: Color32::from_rgb(192, 198, 212),
                border: Color32::from_rgba_unmultiplied(15, 20, 32, 66),
                border_strong: Color32::from_rgba_unmultiplied(15, 20, 32, 105),
                text_primary: Color32::from_rgb(15, 18, 24),
                text_secondary: Color32::from_rgb(44, 50, 64),
                text_muted: Color32::from_rgb(72, 80, 98),
                accent: Color32::from_rgb(0, 94, 194),
                red: Color32::from_rgb(200, 35, 28),
                green: Color32::from_rgb(21, 127, 53),
            },
        }
    }
}

#[derive(Clone, Copy)]
pub struct AppPalette {
    pub studio: Color32,
    pub sidebar: Color32,
    pub status_bar: Color32,
    pub preview_frame: Color32,
    pub card: Color32,
    pub input: Color32,
    pub input_hover: Color32,
    pub pill: Color32,
    pub track: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub red: Color32,
    pub green: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartTheme {
    Obsidian,
    WatchUltra,
    DesertTitanium,
    VisionOs,
    Midnight,
    Light,
}

impl ChartTheme {
    pub const ALL: [ChartTheme; 6] = [
        ChartTheme::Obsidian,
        ChartTheme::WatchUltra,
        ChartTheme::DesertTitanium,
        ChartTheme::VisionOs,
        ChartTheme::Midnight,
        ChartTheme::Light,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ChartTheme::Obsidian, _) => "Obsidian",
            (ChartTheme::WatchUltra, _) => "Watch Ultra",
            (ChartTheme::DesertTitanium, _) => "Desert Titanium",
            (ChartTheme::VisionOs, _) => "VisionOS",
            (ChartTheme::Midnight, _) => "Midnight",
            (ChartTheme::Light, Lang::Pt) => "Claro",
            (ChartTheme::Light, Lang::En) => "Light",
            (ChartTheme::Light, Lang::Es) => "Claro",
        }
    }

    pub fn swatch(self) -> Color32 {
        match self {
            ChartTheme::Obsidian => Color32::from_rgb(10, 132, 255),
            ChartTheme::WatchUltra => Color32::from_rgb(255, 90, 31),
            ChartTheme::DesertTitanium => Color32::from_rgb(212, 176, 140),
            ChartTheme::VisionOs => Color32::from_rgb(100, 210, 255),
            ChartTheme::Midnight => Color32::from_rgb(56, 152, 255),
            ChartTheme::Light => Color32::from_rgb(185, 188, 198),
        }
    }

    pub fn palette(self) -> ChartPalette {
        match self {
            ChartTheme::Obsidian => ChartPalette {
                bg: (0, 0, 0, 255),
                card: (17, 17, 17, 255),
                tile: (24, 24, 26, 255),
                tile_today: (28, 28, 31, 255),
                track: (36, 36, 38, 255),
                avatar_bg: (28, 28, 30, 255),
                hairline: (255, 255, 255, 20),
                hairline_strong: (255, 255, 255, 38),
                text_primary: (255, 255, 255, 255),
                text_soft: (229, 229, 234, 255),
                text_secondary: (142, 142, 147, 255),
                text_muted: (99, 99, 102, 255),
                primary_accent: (10, 132, 255, 255),
                secondary_accent: (48, 209, 88, 255),
                tertiary_accent: (100, 210, 255, 255),
                red: (255, 69, 58, 255),
                green: (48, 209, 88, 255),
                orange: (255, 159, 10, 255),
                pill_alpha: 36,
            },
            ChartTheme::WatchUltra => ChartPalette {
                bg: (0, 0, 0, 255),
                card: (18, 20, 23, 255),
                tile: (26, 29, 34, 255),
                tile_today: (34, 38, 44, 255),
                track: (40, 44, 50, 255),
                avatar_bg: (28, 31, 36, 255),
                hairline: (255, 255, 255, 22),
                hairline_strong: (255, 255, 255, 42),
                text_primary: (255, 255, 255, 255),
                text_soft: (230, 234, 240, 255),
                text_secondary: (146, 152, 162, 255),
                text_muted: (102, 108, 118, 255),
                primary_accent: (255, 90, 31, 255),
                secondary_accent: (50, 215, 75, 255),
                tertiary_accent: (100, 210, 255, 255),
                red: (255, 69, 58, 255),
                green: (50, 215, 75, 255),
                orange: (255, 179, 64, 255),
                pill_alpha: 38,
            },
            ChartTheme::DesertTitanium => ChartPalette {
                bg: (11, 10, 9, 255),
                card: (22, 20, 18, 255),
                tile: (31, 28, 25, 255),
                tile_today: (39, 35, 30, 255),
                track: (46, 41, 36, 255),
                avatar_bg: (34, 30, 26, 255),
                hairline: (212, 185, 150, 30),
                hairline_strong: (212, 185, 150, 58),
                text_primary: (250, 247, 242, 255),
                text_soft: (230, 222, 212, 255),
                text_secondary: (162, 152, 140, 255),
                text_muted: (116, 108, 98, 255),
                primary_accent: (212, 176, 140, 255),
                secondary_accent: (116, 206, 146, 255),
                tertiary_accent: (228, 198, 166, 255),
                red: (228, 98, 88, 255),
                green: (102, 200, 134, 255),
                orange: (230, 146, 86, 255),
                pill_alpha: 38,
            },
            ChartTheme::VisionOs => ChartPalette {
                bg: (6, 7, 11, 255),
                card: (20, 23, 34, 255),
                tile: (28, 33, 48, 255),
                tile_today: (35, 42, 62, 255),
                track: (40, 46, 66, 255),
                avatar_bg: (28, 33, 48, 255),
                hairline: (255, 255, 255, 30),
                hairline_strong: (255, 255, 255, 58),
                text_primary: (255, 255, 255, 255),
                text_soft: (228, 235, 248, 255),
                text_secondary: (152, 162, 184, 255),
                text_muted: (108, 118, 140, 255),
                primary_accent: (100, 210, 255, 255),
                secondary_accent: (52, 215, 115, 255),
                tertiary_accent: (146, 224, 255, 255),
                red: (255, 69, 58, 255),
                green: (48, 209, 88, 255),
                orange: (255, 159, 10, 255),
                pill_alpha: 38,
            },
            ChartTheme::Midnight => ChartPalette {
                bg: (5, 8, 18, 255),
                card: (13, 20, 38, 255),
                tile: (20, 30, 54, 255),
                tile_today: (25, 38, 68, 255),
                track: (30, 44, 74, 255),
                avatar_bg: (22, 34, 60, 255),
                hairline: (148, 185, 255, 26),
                hairline_strong: (148, 185, 255, 52),
                text_primary: (255, 255, 255, 255),
                text_soft: (224, 234, 255, 255),
                text_secondary: (144, 162, 196, 255),
                text_muted: (102, 118, 150, 255),
                primary_accent: (56, 152, 255, 255),
                secondary_accent: (48, 209, 88, 255),
                tertiary_accent: (125, 211, 252, 255),
                red: (255, 79, 68, 255),
                green: (48, 209, 88, 255),
                orange: (255, 159, 10, 255),
                pill_alpha: 38,
            },
            ChartTheme::Light => ChartPalette {
                bg: (212, 216, 226, 255),
                card: (242, 244, 249, 255),
                tile: (226, 230, 240, 255),
                tile_today: (210, 225, 248, 255),
                track: (196, 202, 216, 255),
                avatar_bg: (216, 220, 232, 255),
                hairline: (15, 20, 32, 48),
                hairline_strong: (15, 20, 32, 84),
                text_primary: (15, 18, 24, 255),
                text_soft: (34, 40, 52, 255),
                text_secondary: (64, 72, 90, 255),
                text_muted: (88, 96, 116, 255),
                primary_accent: (0, 94, 194, 255),
                secondary_accent: (21, 127, 53, 255),
                tertiary_accent: (0, 94, 194, 255),
                red: (200, 35, 28, 255),
                green: (21, 127, 53, 255),
                orange: (196, 106, 0, 255),
                pill_alpha: 34,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub struct ChartPalette {
    pub bg: (u8, u8, u8, u8),
    pub card: (u8, u8, u8, u8),
    pub tile: (u8, u8, u8, u8),
    pub tile_today: (u8, u8, u8, u8),
    pub track: (u8, u8, u8, u8),
    pub avatar_bg: (u8, u8, u8, u8),
    pub hairline: (u8, u8, u8, u8),
    pub hairline_strong: (u8, u8, u8, u8),
    pub text_primary: (u8, u8, u8, u8),
    pub text_soft: (u8, u8, u8, u8),
    pub text_secondary: (u8, u8, u8, u8),
    pub text_muted: (u8, u8, u8, u8),
    pub primary_accent: (u8, u8, u8, u8),
    pub secondary_accent: (u8, u8, u8, u8),
    pub tertiary_accent: (u8, u8, u8, u8),
    pub red: (u8, u8, u8, u8),
    pub green: (u8, u8, u8, u8),
    pub orange: (u8, u8, u8, u8),
    pub pill_alpha: u8,
}
