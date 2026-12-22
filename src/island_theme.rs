//! Os 8 temas oficiais do Dynamic Island for Windows + estilos de forma,
//! posição, visualizador de espectro e barra de progresso.

use egui::Color32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandTheme {
    Obsidian,
    Graphite,
    Slate,
    Nord,
    Evergreen,
    Espresso,
    Plum,
    Porcelain,
}

#[derive(Debug, Clone, Copy)]
pub struct IslandPalette {
    pub bg: Color32,
    pub card: Color32,
    pub card_alt: Color32,
    pub fg: Color32,
    pub sec: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub green: Color32,
    pub orange: Color32,
    pub red: Color32,
    pub is_light: bool,
}

impl IslandTheme {
    pub const ALL: [IslandTheme; 8] = [
        IslandTheme::Obsidian,
        IslandTheme::Graphite,
        IslandTheme::Slate,
        IslandTheme::Nord,
        IslandTheme::Evergreen,
        IslandTheme::Espresso,
        IslandTheme::Plum,
        IslandTheme::Porcelain,
    ];

    pub fn id(self) -> &'static str {
        match self {
            IslandTheme::Obsidian => "obsidian",
            IslandTheme::Graphite => "graphite",
            IslandTheme::Slate => "slate",
            IslandTheme::Nord => "nord",
            IslandTheme::Evergreen => "evergreen",
            IslandTheme::Espresso => "espresso",
            IslandTheme::Plum => "plum",
            IslandTheme::Porcelain => "porcelain",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "obsidian" => Some(IslandTheme::Obsidian),
            "graphite" => Some(IslandTheme::Graphite),
            "slate" => Some(IslandTheme::Slate),
            "nord" => Some(IslandTheme::Nord),
            "evergreen" => Some(IslandTheme::Evergreen),
            "espresso" => Some(IslandTheme::Espresso),
            "plum" => Some(IslandTheme::Plum),
            "porcelain" => Some(IslandTheme::Porcelain),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            IslandTheme::Obsidian => "Obsidian",
            IslandTheme::Graphite => "Graphite",
            IslandTheme::Slate => "Slate",
            IslandTheme::Nord => "Nord",
            IslandTheme::Evergreen => "Evergreen",
            IslandTheme::Espresso => "Espresso",
            IslandTheme::Plum => "Plum",
            IslandTheme::Porcelain => "Porcelain",
        }
    }

    pub fn palette(self) -> IslandPalette {
        match self {
            // Exatamente os 8 presets de kThemePalettes[] do Dynamic-Island-for-Windows
            IslandTheme::Obsidian => IslandPalette {
                bg: Color32::from_rgb(0x08, 0x08, 0x0A),
                card: Color32::from_rgb(0x14, 0x14, 0x18),
                card_alt: Color32::from_rgb(0x1C, 0x1C, 0x22),
                fg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                sec: Color32::from_rgb(0x9B, 0x9B, 0xA5),
                border: Color32::from_rgb(0x26, 0x26, 0x2C),
                accent: Color32::from_rgb(0x0A, 0x84, 0xFF),
                green: Color32::from_rgb(0x30, 0xD1, 0x58),
                orange: Color32::from_rgb(0xFF, 0x9F, 0x0A),
                red: Color32::from_rgb(0xFF, 0x45, 0x3A),
                is_light: false,
            },
            IslandTheme::Graphite => IslandPalette {
                bg: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                card: Color32::from_rgb(0x26, 0x26, 0x2A),
                card_alt: Color32::from_rgb(0x30, 0x30, 0x36),
                fg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                sec: Color32::from_rgb(0xA8, 0xA8, 0xAE),
                border: Color32::from_rgb(0x38, 0x38, 0x3E),
                accent: Color32::from_rgb(0x38, 0xBD, 0xF8),
                green: Color32::from_rgb(0x30, 0xD1, 0x58),
                orange: Color32::from_rgb(0xFF, 0x9F, 0x0A),
                red: Color32::from_rgb(0xFF, 0x45, 0x3A),
                is_light: false,
            },
            IslandTheme::Slate => IslandPalette {
                bg: Color32::from_rgb(0x11, 0x17, 0x21),
                card: Color32::from_rgb(0x19, 0x22, 0x31),
                card_alt: Color32::from_rgb(0x22, 0x2D, 0x40),
                fg: Color32::from_rgb(0xE9, 0xEE, 0xF6),
                sec: Color32::from_rgb(0x92, 0xA2, 0xB8),
                border: Color32::from_rgb(0x28, 0x35, 0x48),
                accent: Color32::from_rgb(0x4C, 0xC9, 0xF0),
                green: Color32::from_rgb(0x34, 0xD3, 0x99),
                orange: Color32::from_rgb(0xFB, 0xBF, 0x24),
                red: Color32::from_rgb(0xF8, 0x71, 0x71),
                is_light: false,
            },
            IslandTheme::Nord => IslandPalette {
                bg: Color32::from_rgb(0x2E, 0x34, 0x40),
                card: Color32::from_rgb(0x37, 0x3E, 0x4D),
                card_alt: Color32::from_rgb(0x43, 0x4C, 0x5E),
                fg: Color32::from_rgb(0xEC, 0xEF, 0xF4),
                sec: Color32::from_rgb(0xA7, 0xB0, 0xC0),
                border: Color32::from_rgb(0x4C, 0x56, 0x6A),
                accent: Color32::from_rgb(0x88, 0xC0, 0xD0),
                green: Color32::from_rgb(0xA3, 0xBE, 0x8C),
                orange: Color32::from_rgb(0xEB, 0xCB, 0x8B),
                red: Color32::from_rgb(0xBF, 0x61, 0x6A),
                is_light: false,
            },
            IslandTheme::Evergreen => IslandPalette {
                bg: Color32::from_rgb(0x0C, 0x15, 0x12),
                card: Color32::from_rgb(0x13, 0x21, 0x1C),
                card_alt: Color32::from_rgb(0x1B, 0x2E, 0x27),
                fg: Color32::from_rgb(0xE4, 0xF1, 0xEA),
                sec: Color32::from_rgb(0x8C, 0xAE, 0x9D),
                border: Color32::from_rgb(0x21, 0x36, 0x2D),
                accent: Color32::from_rgb(0x30, 0xD1, 0x58),
                green: Color32::from_rgb(0x34, 0xD3, 0x99),
                orange: Color32::from_rgb(0xFB, 0xBF, 0x24),
                red: Color32::from_rgb(0xF8, 0x71, 0x71),
                is_light: false,
            },
            IslandTheme::Espresso => IslandPalette {
                bg: Color32::from_rgb(0x1A, 0x15, 0x12),
                card: Color32::from_rgb(0x25, 0x1E, 0x1A),
                card_alt: Color32::from_rgb(0x31, 0x28, 0x22),
                fg: Color32::from_rgb(0xF6, 0xEE, 0xE7),
                sec: Color32::from_rgb(0xB7, 0xA3, 0x95),
                border: Color32::from_rgb(0x3A, 0x2E, 0x28),
                accent: Color32::from_rgb(0xE0, 0xA9, 0x6D),
                green: Color32::from_rgb(0x4A, 0xDE, 0x80),
                orange: Color32::from_rgb(0xFB, 0x92, 0x3C),
                red: Color32::from_rgb(0xF8, 0x71, 0x71),
                is_light: false,
            },
            IslandTheme::Plum => IslandPalette {
                bg: Color32::from_rgb(0x16, 0x11, 0x1C),
                card: Color32::from_rgb(0x21, 0x19, 0x2B),
                card_alt: Color32::from_rgb(0x2B, 0x21, 0x38),
                fg: Color32::from_rgb(0xF1, 0xEA, 0xF6),
                sec: Color32::from_rgb(0xAC, 0x9B, 0xB9),
                border: Color32::from_rgb(0x36, 0x2A, 0x45),
                accent: Color32::from_rgb(0xC0, 0x84, 0xFC),
                green: Color32::from_rgb(0x34, 0xD3, 0x99),
                orange: Color32::from_rgb(0xFB, 0xBF, 0x24),
                red: Color32::from_rgb(0xFB, 0x71, 0x85),
                is_light: false,
            },
            IslandTheme::Porcelain => IslandPalette {
                bg: Color32::from_rgb(0xF5, 0xF6, 0xF8),
                card: Color32::from_rgb(0xEA, 0xED, 0xF2),
                card_alt: Color32::from_rgb(0xDF, 0xE3, 0xEA),
                fg: Color32::from_rgb(0x14, 0x16, 0x1A),
                sec: Color32::from_rgb(0x52, 0x59, 0x66),
                border: Color32::from_rgb(0xC8, 0xCD, 0xD6),
                accent: Color32::from_rgb(0x00, 0x71, 0xE3),
                green: Color32::from_rgb(0x16, 0xA3, 0x4A),
                orange: Color32::from_rgb(0xD9, 0x77, 0x06),
                red: Color32::from_rgb(0xDC, 0x26, 0x26),
                is_light: true,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandShape {
    Pill,
    Notch,
    Win11,
}

impl IslandShape {
    pub const ALL: [IslandShape; 3] = [IslandShape::Pill, IslandShape::Notch, IslandShape::Win11];

    pub fn id(self) -> &'static str {
        match self {
            IslandShape::Pill => "pill",
            IslandShape::Notch => "notch",
            IslandShape::Win11 => "win11",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pill" => Some(IslandShape::Pill),
            "notch" => Some(IslandShape::Notch),
            "win11" => Some(IslandShape::Win11),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            IslandShape::Pill => "iPhone Pill",
            IslandShape::Notch => "macOS Notch",
            IslandShape::Win11 => "Win 11",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandPosition {
    TopCenter,
    TopLeft,
    TopRight,
    BottomCenter,
}

impl IslandPosition {
    pub const ALL: [IslandPosition; 4] = [
        IslandPosition::TopCenter,
        IslandPosition::TopLeft,
        IslandPosition::TopRight,
        IslandPosition::BottomCenter,
    ];

    pub fn id(self) -> &'static str {
        match self {
            IslandPosition::TopCenter => "top_center",
            IslandPosition::TopLeft => "top_left",
            IslandPosition::TopRight => "top_right",
            IslandPosition::BottomCenter => "bottom_center",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "top_center" => Some(IslandPosition::TopCenter),
            "top_left" => Some(IslandPosition::TopLeft),
            "top_right" => Some(IslandPosition::TopRight),
            "bottom_center" => Some(IslandPosition::BottomCenter),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            IslandPosition::TopCenter => "Top Center",
            IslandPosition::TopLeft => "Top Left",
            IslandPosition::TopRight => "Top Right",
            IslandPosition::BottomCenter => "Bottom Center",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpectrumStyle {
    Bars,
    PulseOrb,
    Plasma,
}

impl SpectrumStyle {
    pub const ALL: [SpectrumStyle; 3] = [
        SpectrumStyle::Bars,
        SpectrumStyle::PulseOrb,
        SpectrumStyle::Plasma,
    ];

    pub fn id(self) -> &'static str {
        match self {
            SpectrumStyle::Bars => "bars",
            SpectrumStyle::PulseOrb => "orb",
            SpectrumStyle::Plasma => "plasma",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bars" => Some(SpectrumStyle::Bars),
            "orb" => Some(SpectrumStyle::PulseOrb),
            "plasma" => Some(SpectrumStyle::Plasma),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SpectrumStyle::Bars => "Bars",
            SpectrumStyle::PulseOrb => "Pulse Orb",
            SpectrumStyle::Plasma => "Plasma",
        }
    }
}
