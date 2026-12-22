//! Pure-Rust 1920x1080 Apple-editorial PNG renderer (Ultra Rings + Keynote Poster + Bento Grid)
//! powered by tiny-skia + ab_glyph.

use std::f32::consts::PI;
use std::sync::OnceLock;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use image::{imageops::FilterType, RgbaImage};
use tiny_skia::{
    Color, FillRule, IntSize, LineCap, Paint, PathBuilder, Pixmap, PixmapPaint,
    PremultipliedColorU8, Stroke, Transform,
};

use crate::i18n::Lang;
use crate::math::{PlanMode, ScenarioResult, XPPlan};
use crate::theme::{ChartLayout, ChartPalette, ChartTheme, ExportFormat};

pub const CANVAS_W: u32 = 1920;
pub const CANVAS_H: u32 = 1080;
pub const SQUARE_SZ: u32 = 1080;

pub struct FontPack {
    pub regular: FontArc,
    pub semibold: FontArc,
    pub bold: FontArc,
}

impl FontPack {
    pub fn load() -> Result<Self, String> {
        let regular = load_first_font(&[
            "Inter-Regular.ttf",
            "assets/Inter-Regular.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
        ])?;
        let semibold = load_first_font(&[
            "Inter-SemiBold.ttf",
            "assets/Inter-SemiBold.ttf",
            r"C:\Windows\Fonts\seguisb.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
        ])
        .unwrap_or_else(|_| regular.clone());
        let bold = load_first_font(&[
            "Inter-Bold.ttf",
            "assets/Inter-Bold.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
        ])
        .unwrap_or_else(|_| semibold.clone());

        Ok(Self {
            regular,
            semibold,
            bold,
        })
    }
}

fn load_first_font(candidates: &[&str]) -> Result<FontArc, String> {
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(font) = FontArc::try_from_vec(bytes) {
                return Ok(font);
            }
        }
    }
    Err("Nenhuma fonte TrueType encontrada (verifique C:\\Windows\\Fonts\\segoeui.ttf).".into())
}

#[derive(Clone, Copy)]
struct RgbaColor(u8, u8, u8, u8);

impl RgbaColor {
    fn from_tuple(t: (u8, u8, u8, u8)) -> Self {
        Self(t.0, t.1, t.2, t.3)
    }

    fn with_alpha(self, a: u8) -> Self {
        Self(self.0, self.1, self.2, a)
    }

    fn to_skia(self) -> Color {
        Color::from_rgba8(self.0, self.1, self.2, self.3)
    }
}

struct RenderColors {
    card_bg: RgbaColor,
    tile_bg: RgbaColor,
    tile_today_bg: RgbaColor,
    track_bg: RgbaColor,
    avatar_bg: RgbaColor,
    hairline: RgbaColor,
    hairline_strong: RgbaColor,
    white: RgbaColor,
    text_soft: RgbaColor,
    silver: RgbaColor,
    muted: RgbaColor,
    accent: RgbaColor,
    secondary_accent: RgbaColor,
    tertiary_accent: RgbaColor,
    green: RgbaColor,
    orange: RgbaColor,
    pill_alpha: u8,
}

/// Render the full Apple-editorial infographic (1920x1080 16:9 or 1080x1080 1:1).
pub fn render_infographic(
    plan: &XPPlan,
    avatar: Option<&RgbaImage>,
    fonts: &FontPack,
    lang: Lang,
    theme: ChartTheme,
    layout: ChartLayout,
    format: ExportFormat,
) -> Pixmap {
    let pal: ChartPalette = theme.palette();
    let bg_color = RgbaColor::from_tuple(pal.bg);
    let primary_accent = RgbaColor::from_tuple(pal.primary_accent);
    let red = RgbaColor::from_tuple(pal.red);
    let green = RgbaColor::from_tuple(pal.green);

    let is_regression = plan.mode == PlanMode::Regression;
    let is_reached = plan.mode == PlanMode::Reached;
    let accent = if is_regression {
        red
    } else if is_reached {
        green
    } else {
        primary_accent
    };

    let colors = RenderColors {
        card_bg: RgbaColor::from_tuple(pal.card),
        tile_bg: RgbaColor::from_tuple(pal.tile),
        tile_today_bg: RgbaColor::from_tuple(pal.tile_today),
        track_bg: RgbaColor::from_tuple(pal.track),
        avatar_bg: RgbaColor::from_tuple(pal.avatar_bg),
        hairline: RgbaColor::from_tuple(pal.hairline),
        hairline_strong: RgbaColor::from_tuple(pal.hairline_strong),
        white: RgbaColor::from_tuple(pal.text_primary),
        text_soft: RgbaColor::from_tuple(pal.text_soft),
        silver: RgbaColor::from_tuple(pal.text_secondary),
        muted: RgbaColor::from_tuple(pal.text_muted),
        accent,
        secondary_accent: RgbaColor::from_tuple(pal.secondary_accent),
        tertiary_accent: RgbaColor::from_tuple(pal.tertiary_accent),
        green,
        orange: RgbaColor::from_tuple(pal.orange),
        pill_alpha: pal.pill_alpha,
    };

    if format == ExportFormat::Square1x1 {
        return render_square_infographic(
            plan,
            avatar,
            fonts,
            lang,
            bg_color,
            &colors,
            is_regression,
            is_reached,
        );
    }

    let mut pm = Pixmap::new(CANVAS_W, CANVAS_H).expect("1920x1080 pixmap allocation");
    pm.fill(bg_color.to_skia());

    // Shared Header
    let (eyebrow, title, diff_label, diff_val, verb_msgs) = if is_regression {
        (
            lang.eyebrow_regression(),
            lang.title_regression(plan.target_level),
            lang.diff_label_regression(),
            format!("-{} XP", lang.format_number(plan.abs_xp_difference)),
            lang.verb_msgs_regression(),
        )
    } else if is_reached {
        (
            lang.eyebrow_reached(),
            lang.title_reached(plan.target_level),
            lang.diff_label_reached(),
            "0 XP".to_string(),
            lang.verb_msgs_progression(),
        )
    } else {
        (
            lang.eyebrow_progression(),
            lang.title_progression(plan.target_level),
            lang.diff_label_progression(),
            format!("+{} XP", lang.format_number(plan.abs_xp_difference)),
            lang.verb_msgs_progression(),
        )
    };

    draw_text(
        &mut pm,
        &fonts.bold,
        15.0,
        68.0,
        68.0,
        eyebrow,
        colors.accent,
        1.4,
    );
    draw_text(
        &mut pm,
        &fonts.bold,
        54.0,
        66.0,
        128.0,
        &title,
        colors.white,
        -0.8,
    );
    let sub_w = draw_text(
        &mut pm,
        &fonts.regular,
        20.0,
        68.0,
        162.0,
        &plan.subtitle_text,
        colors.silver,
        0.0,
    );

    // Optional Next Milestone Pill in Header
    if let Some(ms) = &plan.next_milestone {
        let ms_txt =
            lang.ui_next_milestone_label(&ms.name, ms.level, &lang.format_number(ms.xp_remaining));
        let mx = 68.0 + sub_w + 18.0;
        if mx + 360.0 < 1520.0 {
            let mw = measure_text(&fonts.semibold, 13.5, &ms_txt, 0.0) + 28.0;
            fill_rounded_rect(
                &mut pm,
                mx,
                139.0,
                mw,
                30.0,
                15.0,
                colors.accent.with_alpha(colors.pill_alpha),
            );
            draw_text(
                &mut pm,
                &fonts.semibold,
                13.5,
                mx + 14.0,
                159.0,
                &ms_txt,
                colors.accent,
                0.0,
            );
        }
    }

    // Top-right Brand Pill with embedded logo
    let badge_text = "MEE6 Dynamic Insland by hansuke";
    let logo_sz: u32 = 24;
    let text_w = measure_text(&fonts.semibold, 13.5, badge_text, 0.0);
    let badge_w = 14.0 + logo_sz as f32 + 10.0 + text_w + 18.0;
    let badge_h = 40.0;
    let badge_x = 1856.0 - badge_w;
    let badge_y = 124.0;
    fill_rounded_rect(
        &mut pm,
        badge_x,
        badge_y,
        badge_w,
        badge_h,
        20.0,
        colors.card_bg,
    );
    stroke_rounded_rect(
        &mut pm,
        badge_x,
        badge_y,
        badge_w,
        badge_h,
        20.0,
        colors.hairline,
        1.0,
    );
    draw_embedded_logo(&mut pm, badge_x + 12.0, badge_y + 8.0, logo_sz);
    draw_text(
        &mut pm,
        &fonts.semibold,
        13.5,
        badge_x + 12.0 + logo_sz as f32 + 10.0,
        badge_y + 25.0,
        badge_text,
        colors.silver,
        0.0,
    );

    match layout {
        ChartLayout::UltraRings => {
            render_ultra_rings_body(
                &mut pm, plan, avatar, fonts, lang, &colors, diff_label, &diff_val, verb_msgs,
            );
        }
        ChartLayout::KeynotePoster => {
            render_keynote_body(
                &mut pm, plan, avatar, fonts, lang, &colors, diff_label, &diff_val, verb_msgs,
            );
        }
        ChartLayout::BentoGrid => {
            render_bento_body(
                &mut pm, plan, avatar, fonts, lang, &colors, diff_label, &diff_val, verb_msgs,
            );
        }
    }

    // Shared Bottom Scenarios Card
    render_scenarios_footer(&mut pm, plan, fonts, lang, &colors, is_regression);
    pm
}

/// Dedicated 1080x1080 (1:1 Square) Apple Card — ideal for Discord mobile & social sharing.
#[allow(clippy::too_many_arguments)]
fn render_square_infographic(
    plan: &XPPlan,
    avatar: Option<&RgbaImage>,
    fonts: &FontPack,
    lang: Lang,
    bg_color: RgbaColor,
    c: &RenderColors,
    is_regression: bool,
    is_reached: bool,
) -> Pixmap {
    let mut pm = Pixmap::new(SQUARE_SZ, SQUARE_SZ).expect("1080x1080 pixmap allocation");
    pm.fill(bg_color.to_skia());

    let (eyebrow, title, diff_label, diff_val, verb_msgs) = if is_regression {
        (
            lang.eyebrow_regression(),
            lang.title_regression(plan.target_level),
            lang.diff_label_regression(),
            format!("-{} XP", lang.format_number(plan.abs_xp_difference)),
            lang.verb_msgs_regression(),
        )
    } else if is_reached {
        (
            lang.eyebrow_reached(),
            lang.title_reached(plan.target_level),
            lang.diff_label_reached(),
            "0 XP".to_string(),
            lang.verb_msgs_progression(),
        )
    } else {
        (
            lang.eyebrow_progression(),
            lang.title_progression(plan.target_level),
            lang.diff_label_progression(),
            format!("+{} XP", lang.format_number(plan.abs_xp_difference)),
            lang.verb_msgs_progression(),
        )
    };

    // Header
    draw_text(
        &mut pm,
        &fonts.bold,
        14.0,
        52.0,
        62.0,
        eyebrow,
        c.accent,
        1.3,
    );
    draw_text(
        &mut pm,
        &fonts.bold,
        48.0,
        50.0,
        114.0,
        &title,
        c.white,
        -0.8,
    );
    draw_text(
        &mut pm,
        &fonts.regular,
        18.0,
        52.0,
        148.0,
        &plan.subtitle_text,
        c.silver,
        0.0,
    );

    // Top-right mini logo badge
    draw_embedded_logo(&mut pm, 992.0, 54.0, 36);

    // Card 1: Profile + Dual Fitness Rings
    let pad = 48.0;
    let cw = 1080.0 - pad * 2.0;
    draw_bento_card(&mut pm, pad, 178.0, cw, 310.0, c.card_bg, c.hairline);

    let r_cx = pad + 158.0;
    let r_cy = 178.0 + 155.0;
    let lvl_ratio = if plan.current_level_max_xp > 0 {
        (plan.current_level_xp as f32 / plan.current_level_max_xp as f32).clamp(0.0, 1.0)
    } else {
        1.0
    };
    draw_progress_ring(
        &mut pm,
        r_cx,
        r_cy,
        116.0,
        20.0,
        plan.progress_ratio as f32,
        c.accent.with_alpha(44),
        c.accent,
    );
    draw_progress_ring(
        &mut pm,
        r_cx,
        r_cy,
        86.0,
        20.0,
        lvl_ratio,
        c.secondary_accent.with_alpha(44),
        c.secondary_accent,
    );
    draw_avatar(
        &mut pm,
        avatar,
        &plan.username,
        r_cx - 56.0,
        r_cy - 56.0,
        112,
        fonts,
        c.avatar_bg,
        c.hairline_strong,
        c.white,
    );

    let ix = pad + 314.0;
    let disp_name = truncate_text(&fonts.bold, 34.0, &plan.username, cw - 344.0);
    draw_text(
        &mut pm,
        &fonts.bold,
        34.0,
        ix,
        240.0,
        &disp_name,
        c.white,
        -0.5,
    );
    let flow = format!(
        "{} {} → {} {}",
        lang.level_word(),
        plan.current_level,
        lang.level_word(),
        plan.target_level
    );
    draw_text(
        &mut pm,
        &fonts.semibold,
        20.0,
        ix,
        276.0,
        &flow,
        c.accent,
        0.0,
    );
    let diff_line = format!("{diff_label}: {diff_val}");
    draw_text(
        &mut pm,
        &fonts.bold,
        22.0,
        ix,
        336.0,
        &diff_line,
        c.white,
        -0.2,
    );
    let ratio = format!(
        "{:.1}%  ·  {} / {} XP",
        plan.progress_percent,
        lang.format_number(plan.current_total_xp),
        lang.format_number(plan.target_total_xp)
    );
    draw_text(
        &mut pm,
        &fonts.regular,
        17.0,
        ix,
        370.0,
        &ratio,
        c.silver,
        0.0,
    );

    if let Some(ms) = &plan.next_milestone {
        let ms_txt =
            lang.ui_next_milestone_label(&ms.name, ms.level, &lang.format_number(ms.xp_remaining));
        let ms_trim = truncate_text(&fonts.semibold, 14.0, &ms_txt, cw - 360.0);
        let mw = measure_text(&fonts.semibold, 14.0, &ms_trim, 0.0) + 24.0;
        fill_rounded_rect(
            &mut pm,
            ix,
            404.0,
            mw,
            32.0,
            16.0,
            c.accent.with_alpha(c.pill_alpha),
        );
        draw_text(
            &mut pm,
            &fonts.semibold,
            14.0,
            ix + 12.0,
            425.0,
            &ms_trim,
            c.accent,
            0.0,
        );
    } else {
        let lvl_sub = lang.xp_in_level(
            &lang.format_number(plan.current_level_xp),
            &lang.format_number(plan.current_level_max_xp),
            plan.current_level,
        );
        draw_text(
            &mut pm,
            &fonts.regular,
            15.0,
            ix,
            424.0,
            &lvl_sub,
            c.muted,
            0.0,
        );
    }

    // Card 2: Giant Keynote Hero
    draw_bento_card(&mut pm, pad, 512.0, cw, 260.0, c.card_bg, c.hairline);
    let (hero_eyebrow, hero_value, hero_sub) = hero_metrics(plan, lang, verb_msgs);
    draw_text(
        &mut pm,
        &fonts.bold,
        13.5,
        pad + 34.0,
        554.0,
        hero_eyebrow,
        c.silver,
        1.2,
    );
    let h_sz = if hero_value.len() > 10 { 86.0 } else { 104.0 };
    draw_text(
        &mut pm,
        &fonts.bold,
        h_sz,
        pad + 32.0,
        668.0,
        &hero_value,
        c.white,
        -2.4,
    );
    draw_text(
        &mut pm,
        &fonts.semibold,
        22.0,
        pad + 34.0,
        714.0,
        &hero_sub,
        c.accent,
        0.0,
    );
    draw_text(
        &mut pm,
        &fonts.regular,
        15.0,
        pad + 34.0,
        750.0,
        lang.hero_footnote(),
        c.silver,
        0.0,
    );

    // Card 3: 3-Column Scenarios Footer
    draw_bento_card(&mut pm, pad, 796.0, cw, 232.0, c.card_bg, c.hairline);
    draw_text(
        &mut pm,
        &fonts.bold,
        12.5,
        pad + 30.0,
        832.0,
        lang.scenarios_header(),
        c.silver,
        1.0,
    );

    let col_w = (cw - 60.0) / 3.0;
    let items = [
        (&plan.optimistic, c.green),
        (&plan.medium, c.accent),
        (&plan.conservative, c.orange),
    ];
    for (i, (sc, col)) in items.iter().enumerate() {
        let sx = pad + 30.0 + i as f32 * col_w;
        if i > 0 {
            draw_line(
                &mut pm,
                sx - 14.0,
                856.0,
                sx - 14.0,
                1004.0,
                c.hairline,
                1.0,
            );
        }
        let sign = if is_regression { "-" } else { "" };
        let pl = format!("{} • {}{}", sc.label, sign, sc.xp_per_msg);
        let pw = measure_text(&fonts.semibold, 13.5, &pl, 0.0) + 32.0;
        fill_rounded_rect(
            &mut pm,
            sx,
            856.0,
            pw,
            28.0,
            14.0,
            col.with_alpha(c.pill_alpha),
        );
        fill_circle(&mut pm, sx + 13.0, 870.0, 3.5, *col);
        draw_text(
            &mut pm,
            &fonts.semibold,
            13.5,
            sx + 22.0,
            875.0,
            &pl,
            *col,
            0.0,
        );

        let primary = sc.daily_time_str.as_deref().unwrap_or(&sc.total_time_str);
        let psz = if primary.len() > 10 { 30.0 } else { 36.0 };
        draw_text(&mut pm, &fonts.bold, psz, sx, 938.0, primary, c.white, -0.8);
        let meta = plan.message_summary(sc, lang);
        let track_w = col_w - 34.0;
        fill_rounded_rect(&mut pm, sx, 948.0, track_w, 5.0, 2.5, c.hairline);
        let progress = plan.bar_width(track_w);
        if progress > 0.0 {
            fill_rounded_rect(&mut pm, sx, 948.0, progress, 5.0, 2.5, *col);
        }
        let size = 14.0 * (track_w / measure_text(&fonts.regular, 14.0, &meta, 0.0)).min(1.0);
        draw_text(
            &mut pm,
            &fonts.regular,
            size,
            sx,
            976.0,
            &meta,
            c.silver,
            0.0,
        );
        if plan.has_deadline {
            let tot = format!("Total: {}", sc.total_time_str);
            draw_text(
                &mut pm,
                &fonts.regular,
                14.0,
                sx,
                1000.0,
                &tot,
                c.muted,
                0.0,
            );
        }
    }

    pm
}

/// Layout 1 (Fusion of Option 2 + Option 5): Dual Apple Fitness Rings + Giant Keynote Typography + KPI cards.
#[allow(clippy::too_many_arguments)]
fn render_ultra_rings_body(
    pm: &mut Pixmap,
    plan: &XPPlan,
    avatar: Option<&RgbaImage>,
    fonts: &FontPack,
    lang: Lang,
    c: &RenderColors,
    diff_label: &str,
    diff_val: &str,
    verb_msgs: &str,
) {
    // Left Card: Dual Fitness Rings + Avatar + Legend
    let lx = 64.0;
    let ly = 196.0;
    let lw = 796.0;
    let lh = 598.0;
    draw_bento_card(pm, lx, ly, lw, lh, c.card_bg, c.hairline);
    draw_text(
        pm,
        &fonts.bold,
        13.0,
        lx + 36.0,
        ly + 40.0,
        lang.rings_header(),
        c.silver,
        1.2,
    );

    let r_cx = lx + 244.0;
    let r_cy = ly + 318.0;
    let lvl_ratio = if plan.current_level_max_xp > 0 {
        (plan.current_level_xp as f32 / plan.current_level_max_xp as f32).clamp(0.0, 1.0)
    } else {
        1.0
    };

    // Outer Ring: Total Goal %
    draw_progress_ring(
        pm,
        r_cx,
        r_cy,
        180.0,
        28.0,
        plan.progress_ratio as f32,
        c.accent.with_alpha(44),
        c.accent,
    );
    // Inner Ring: Current Level %
    draw_progress_ring(
        pm,
        r_cx,
        r_cy,
        136.0,
        28.0,
        lvl_ratio,
        c.secondary_accent.with_alpha(44),
        c.secondary_accent,
    );
    // Centered Circular Avatar inside Rings
    let av_sz: u32 = 166;
    draw_avatar(
        pm,
        avatar,
        &plan.username,
        r_cx - av_sz as f32 * 0.5,
        r_cy - av_sz as f32 * 0.5,
        av_sz,
        fonts,
        c.avatar_bg,
        c.hairline_strong,
        c.white,
    );

    // Right Legend inside Left Card
    let gx = lx + 474.0;
    let max_name_w = (lx + lw - 28.0) - gx;
    let disp_name = truncate_text(&fonts.bold, 34.0, &plan.username, max_name_w);
    draw_text(
        pm,
        &fonts.bold,
        34.0,
        gx,
        ly + 178.0,
        &disp_name,
        c.white,
        -0.5,
    );

    let flow_txt = format!(
        "{} {} → {} {}",
        lang.level_word(),
        plan.current_level,
        lang.level_word(),
        plan.target_level
    );
    draw_text(
        pm,
        &fonts.semibold,
        19.0,
        gx,
        ly + 216.0,
        &flow_txt,
        c.silver,
        0.0,
    );

    // Outer Ring Legend
    fill_circle(pm, gx + 7.0, ly + 286.0, 6.5, c.accent);
    draw_text(
        pm,
        &fonts.semibold,
        16.0,
        gx + 22.0,
        ly + 292.0,
        lang.rings_goal_label(),
        c.silver,
        0.0,
    );
    let goal_pct = format!("{:.1}%", plan.progress_percent);
    draw_text(
        pm,
        &fonts.bold,
        40.0,
        gx + 22.0,
        ly + 338.0,
        &goal_pct,
        c.accent,
        -0.8,
    );

    // Inner Ring Legend
    fill_circle(pm, gx + 7.0, ly + 394.0, 6.5, c.secondary_accent);
    let cur_lbl = lang.rings_current_lvl_label(plan.current_level);
    draw_text(
        pm,
        &fonts.semibold,
        16.0,
        gx + 22.0,
        ly + 400.0,
        &cur_lbl,
        c.silver,
        0.0,
    );
    let cur_pct = format!("{:.1}%", lvl_ratio * 100.0);
    draw_text(
        pm,
        &fonts.bold,
        40.0,
        gx + 22.0,
        ly + 446.0,
        &cur_pct,
        c.secondary_accent,
        -0.8,
    );

    let cur_xp_sub = format!(
        "{} / {} XP",
        lang.format_number(plan.current_level_xp),
        lang.format_number(plan.current_level_max_xp)
    );
    draw_text(
        pm,
        &fonts.semibold,
        16.0,
        gx,
        ly + 506.0,
        &cur_xp_sub,
        c.text_soft,
        0.0,
    );

    // Right Top: Giant Keynote Hero Card
    let rx = lx + lw + 24.0;
    let rw = 1856.0 - rx;
    let hero_h = 334.0;
    draw_bento_card(pm, rx, ly, rw, hero_h, c.card_bg, c.hairline);

    let (hero_eyebrow, hero_value, hero_sub) = hero_metrics(plan, lang, verb_msgs);
    draw_text(
        pm,
        &fonts.bold,
        13.5,
        rx + 38.0,
        ly + 44.0,
        hero_eyebrow,
        c.silver,
        1.2,
    );
    let hero_sz = if hero_value.len() > 10 { 90.0 } else { 112.0 };
    draw_text(
        pm,
        &fonts.bold,
        hero_sz,
        rx + 36.0,
        ly + 178.0,
        &hero_value,
        c.white,
        -2.5,
    );
    draw_text(
        pm,
        &fonts.semibold,
        22.0,
        rx + 38.0,
        ly + 230.0,
        &hero_sub,
        c.accent,
        0.0,
    );
    draw_line(
        pm,
        rx + 38.0,
        ly + hero_h - 58.0,
        rx + rw - 38.0,
        ly + hero_h - 58.0,
        c.hairline,
        1.0,
    );
    draw_text(
        pm,
        &fonts.regular,
        15.0,
        rx + 38.0,
        ly + hero_h - 28.0,
        lang.hero_footnote(),
        c.silver,
        0.0,
    );

    // Right Bottom: 2 Crisp KPI Tiles
    let ky = ly + hero_h + 24.0;
    let kh = lh - hero_h - 24.0;
    let kw = (rw - 24.0) * 0.5;

    // KPI 1: XP Difference
    draw_bento_card(pm, rx, ky, kw, kh, c.card_bg, c.hairline);
    draw_text(
        pm,
        &fonts.bold,
        13.0,
        rx + 34.0,
        ky + 40.0,
        &diff_label.to_uppercase(),
        c.silver,
        1.2,
    );
    let diff_short = diff_val.trim_end_matches(" XP");
    draw_text(
        pm,
        &fonts.bold,
        52.0,
        rx + 32.0,
        ky + 126.0,
        diff_short,
        c.white,
        -1.2,
    );
    let xp_ratio = format!(
        "{} / {} XP",
        lang.format_number(plan.current_total_xp),
        lang.format_number(plan.target_total_xp)
    );
    draw_text(
        pm,
        &fonts.regular,
        16.0,
        rx + 34.0,
        ky + kh - 34.0,
        &xp_ratio,
        c.silver,
        0.0,
    );

    // KPI 2: Total Time / Deadline Days
    let k2x = rx + kw + 24.0;
    draw_bento_card(pm, k2x, ky, kw, kh, c.card_bg, c.hairline);
    draw_text(
        pm,
        &fonts.bold,
        13.0,
        k2x + 34.0,
        ky + 40.0,
        lang.hero_total_eyebrow(),
        c.silver,
        1.2,
    );
    draw_text(
        pm,
        &fonts.bold,
        52.0,
        k2x + 32.0,
        ky + 126.0,
        &plan.medium.total_time_str,
        c.tertiary_accent,
        -1.2,
    );
    let k2_sub = if plan.has_deadline {
        lang.days_remaining_label(plan.days_remaining)
    } else {
        format!(
            "{} {}",
            lang.format_number(plan.medium.total_messages),
            verb_msgs
        )
    };
    draw_text(
        pm,
        &fonts.regular,
        16.0,
        k2x + 34.0,
        ky + kh - 34.0,
        &k2_sub,
        c.silver,
        0.0,
    );
}

/// Layout 2 (Pure Option 5): Apple Keynote Poster with giant editorial typography.
#[allow(clippy::too_many_arguments)]
fn render_keynote_body(
    pm: &mut Pixmap,
    plan: &XPPlan,
    avatar: Option<&RgbaImage>,
    fonts: &FontPack,
    lang: Lang,
    c: &RenderColors,
    diff_label: &str,
    diff_val: &str,
    verb_msgs: &str,
) {
    let top_y = 198.0;
    let h = 594.0;
    let lx = 64.0;
    let lw = 680.0;
    let rx = lx + lw + 26.0;
    let rw = 1856.0 - rx;

    draw_bento_card(pm, lx, top_y, lw, h, c.card_bg, c.hairline);
    draw_bento_card(pm, rx, top_y, rw, h, c.card_bg, c.hairline);

    // Left centered editorial profile card
    let av_sz: u32 = 160;
    let center_x = lx + lw * 0.5;
    draw_avatar(
        pm,
        avatar,
        &plan.username,
        center_x - av_sz as f32 * 0.5,
        top_y + 52.0,
        av_sz,
        fonts,
        c.avatar_bg,
        c.hairline_strong,
        c.white,
    );
    let disp_name = truncate_text(&fonts.bold, 42.0, &plan.username, lw - 80.0);
    draw_text_centered(
        pm,
        &fonts.bold,
        42.0,
        center_x,
        top_y + 268.0,
        &disp_name,
        c.white,
    );
    let flow = format!(
        "{} {}  →  {} {}",
        lang.level_word(),
        plan.current_level,
        lang.level_word(),
        plan.target_level
    );
    draw_text_centered(
        pm,
        &fonts.semibold,
        23.0,
        center_x,
        top_y + 312.0,
        &flow,
        c.secondary_accent,
    );

    // Progress bar + XP summary
    let bx = lx + 54.0;
    let bw = lw - 108.0;
    let by = top_y + 392.0;
    fill_rounded_rect(pm, bx, by, bw, 13.0, 6.5, c.track_bg);
    let fw = (bw * (plan.progress_ratio as f32)).clamp(0.0, bw);
    if fw >= 4.0 {
        fill_rounded_rect(pm, bx, by, fw, 13.0, 6.5, c.accent);
    }
    let diff_line = format!("{diff_val} ({diff_label})");
    draw_text(
        pm,
        &fonts.bold,
        24.0,
        bx,
        by + 56.0,
        &diff_line,
        c.white,
        -0.3,
    );
    let ratio_line = format!(
        "{} / {} XP • {:.1}%",
        lang.format_number(plan.current_total_xp),
        lang.format_number(plan.target_total_xp),
        plan.progress_percent
    );
    draw_text(
        pm,
        &fonts.regular,
        17.0,
        bx,
        by + 92.0,
        &ratio_line,
        c.silver,
        0.0,
    );

    // Right Giant Keynote Typography card
    let (hero_eyebrow, hero_value, hero_sub) = hero_metrics(plan, lang, verb_msgs);
    let tx = rx + 56.0;
    draw_text(
        pm,
        &fonts.bold,
        15.0,
        tx,
        top_y + 58.0,
        hero_eyebrow,
        c.silver,
        1.4,
    );
    let giant_sz = if hero_value.len() > 10 { 116.0 } else { 148.0 };
    draw_text(
        pm,
        &fonts.bold,
        giant_sz,
        tx - 4.0,
        top_y + 268.0,
        &hero_value,
        c.white,
        -3.2,
    );
    draw_text(
        pm,
        &fonts.semibold,
        30.0,
        tx,
        top_y + 340.0,
        &hero_sub,
        c.accent,
        -0.3,
    );

    draw_line(
        pm,
        tx,
        top_y + 422.0,
        rx + rw - 56.0,
        top_y + 422.0,
        c.hairline,
        1.0,
    );
    draw_text(
        pm,
        &fonts.regular,
        19.0,
        tx,
        top_y + 474.0,
        lang.hero_footnote(),
        c.silver,
        0.0,
    );

    let (fast_val, slow_val) = if plan.has_deadline {
        (
            plan.optimistic
                .daily_time_str
                .as_deref()
                .unwrap_or(&plan.optimistic.total_time_str),
            plan.conservative
                .daily_time_str
                .as_deref()
                .unwrap_or(&plan.conservative.total_time_str),
        )
    } else {
        (
            plan.optimistic.total_time_str.as_str(),
            plan.conservative.total_time_str.as_str(),
        )
    };
    let range_txt = lang.keynote_range_line(fast_val, slow_val);
    draw_text(
        pm,
        &fonts.semibold,
        19.0,
        tx,
        top_y + 516.0,
        &range_txt,
        c.secondary_accent,
        0.0,
    );
}

/// Layout 3: Classic Apple Bento Grid (includes full Daily Schedule tile grid when deadline is set).
#[allow(clippy::too_many_arguments)]
fn render_bento_body(
    pm: &mut Pixmap,
    plan: &XPPlan,
    avatar: Option<&RgbaImage>,
    fonts: &FontPack,
    lang: Lang,
    c: &RenderColors,
    diff_label: &str,
    diff_val: &str,
    verb_msgs: &str,
) {
    let top_y = 196.0;
    let top_h = if plan.has_deadline { 340.0 } else { 596.0 };
    let left_x = 64.0;
    let left_w = 956.0;
    let right_x = left_x + left_w + 24.0;
    let right_w = 1856.0 - right_x;

    draw_bento_card(pm, left_x, top_y, left_w, top_h, c.card_bg, c.hairline);
    draw_bento_card(pm, right_x, top_y, right_w, top_h, c.card_bg, c.hairline);

    let avatar_size: u32 = if plan.has_deadline { 88 } else { 108 };
    let av_x = left_x + 36.0;
    let av_y = top_y + 34.0;
    draw_avatar(
        pm,
        avatar,
        &plan.username,
        av_x,
        av_y,
        avatar_size,
        fonts,
        c.avatar_bg,
        c.hairline_strong,
        c.white,
    );

    let id_x = av_x + avatar_size as f32 + 24.0;
    let id_max_w = (left_x + left_w - 36.0) - id_x;
    let display_name = truncate_text(&fonts.bold, 36.0, &plan.username, id_max_w);
    draw_text(
        pm,
        &fonts.bold,
        36.0,
        id_x,
        av_y + 36.0,
        &display_name,
        c.white,
        -0.5,
    );

    let flow_y = av_y + 68.0;
    let lvl_a = format!("{} {}", lang.level_word(), plan.current_level);
    let lvl_b = format!("{} {}", lang.level_word(), plan.target_level);
    let w_a = draw_text(
        pm,
        &fonts.semibold,
        21.0,
        id_x,
        flow_y,
        &lvl_a,
        c.white,
        0.0,
    );
    let w_arr = draw_text(
        pm,
        &fonts.bold,
        21.0,
        id_x + w_a + 12.0,
        flow_y,
        "→",
        c.accent,
        0.0,
    );
    draw_text(
        pm,
        &fonts.semibold,
        21.0,
        id_x + w_a + 12.0 + w_arr + 12.0,
        flow_y,
        &lvl_b,
        c.white,
        0.0,
    );

    let lvl_sub = lang.xp_in_level(
        &lang.format_number(plan.current_level_xp),
        &lang.format_number(plan.current_level_max_xp),
        plan.current_level,
    );
    draw_text(
        pm,
        &fonts.regular,
        15.0,
        id_x,
        flow_y + 26.0,
        &lvl_sub,
        c.muted,
        0.0,
    );

    let prog_bottom = top_y + top_h - 34.0;
    let bar_x = left_x + 36.0;
    let bar_w = left_w - 72.0;
    let bar_y = prog_bottom - 42.0;

    let lbl_w = draw_text(
        pm,
        &fonts.regular,
        16.0,
        bar_x,
        bar_y - 16.0,
        diff_label,
        c.silver,
        0.0,
    );
    draw_text(
        pm,
        &fonts.bold,
        28.0,
        bar_x + lbl_w + 12.0,
        bar_y - 15.0,
        diff_val,
        c.white,
        -0.3,
    );
    let pct_text = format!("{:.1}%", plan.progress_percent);
    draw_text_right(
        pm,
        &fonts.semibold,
        18.0,
        bar_x + bar_w,
        bar_y - 16.0,
        &pct_text,
        c.accent,
    );

    fill_rounded_rect(pm, bar_x, bar_y, bar_w, 11.0, 5.5, c.track_bg);
    let fill_w = (bar_w * (plan.progress_ratio as f32)).clamp(0.0, bar_w);
    if fill_w >= 4.0 {
        fill_rounded_rect(pm, bar_x, bar_y, fill_w, 11.0, 5.5, c.accent);
    }

    draw_text(
        pm,
        &fonts.regular,
        15.0,
        bar_x,
        prog_bottom,
        lang.current_target_xp(),
        c.silver,
        0.0,
    );
    let xp_ratio = format!(
        "{} / {} XP",
        lang.format_number(plan.current_total_xp),
        lang.format_number(plan.target_total_xp)
    );
    draw_text_right(
        pm,
        &fonts.semibold,
        15.0,
        bar_x + bar_w,
        prog_bottom,
        &xp_ratio,
        c.text_soft,
    );

    // Hero Card
    let hx = right_x + 36.0;
    let (hero_eyebrow, hero_value, hero_sub) = hero_metrics(plan, lang, verb_msgs);
    draw_text(
        pm,
        &fonts.bold,
        13.5,
        hx,
        top_y + 44.0,
        hero_eyebrow,
        c.silver,
        1.2,
    );

    let hero_font_size = if plan.has_deadline { 82.0 } else { 100.0 };
    let hero_mid_y = top_y + top_h * 0.50;
    draw_text(
        pm,
        &fonts.bold,
        hero_font_size,
        hx,
        hero_mid_y + 8.0,
        &hero_value,
        c.white,
        -2.2,
    );
    draw_text(
        pm,
        &fonts.semibold,
        21.0,
        hx,
        hero_mid_y + 48.0,
        &hero_sub,
        c.text_soft,
        0.0,
    );

    let foot_line_y = top_y + top_h - 62.0;
    draw_line(
        pm,
        hx,
        foot_line_y,
        right_x + right_w - 36.0,
        foot_line_y,
        c.hairline,
        1.0,
    );
    draw_text(
        pm,
        &fonts.regular,
        15.0,
        hx,
        top_y + top_h - 32.0,
        lang.hero_footnote(),
        c.silver,
        0.0,
    );

    // Daily Schedule Card
    if plan.has_deadline && !plan.daily_schedule.is_empty() {
        let sched_y = 560.0;
        let sched_h = 232.0;
        let sched_x = 64.0;
        let sched_w = 1792.0;
        draw_bento_card(
            pm, sched_x, sched_y, sched_w, sched_h, c.card_bg, c.hairline,
        );

        draw_text(
            pm,
            &fonts.bold,
            13.5,
            sched_x + 36.0,
            sched_y + 38.0,
            lang.schedule_header(),
            c.silver,
            1.2,
        );
        let rem_label = lang.days_remaining_label(plan.days_remaining);
        draw_text_right(
            pm,
            &fonts.semibold,
            14.5,
            sched_x + sched_w - 36.0,
            sched_y + 38.0,
            &rem_label,
            c.silver,
        );

        let total_tiles = plan.daily_schedule.len() + usize::from(plan.overflow_days > 0);
        let cols = total_tiles.min(7).max(1);
        let rows = total_tiles.div_ceil(cols);
        let grid_x = sched_x + 36.0;
        let grid_y = sched_y + 58.0;
        let grid_w = sched_w - 72.0;
        let grid_h = sched_h - 82.0;
        let gap = 12.0;
        let tile_w = (grid_w - gap * (cols as f32 - 1.0)) / cols as f32;
        let tile_h = (grid_h - gap * (rows as f32 - 1.0)) / rows as f32;

        for (i, item) in plan.daily_schedule.iter().enumerate() {
            let col = i % cols;
            let row = i / cols;
            let tx = grid_x + col as f32 * (tile_w + gap);
            let ty = grid_y + row as f32 * (tile_h + gap);

            let bg = if item.is_today {
                c.tile_today_bg
            } else {
                c.tile_bg
            };
            let border = if item.is_today {
                c.hairline_strong
            } else {
                c.hairline
            };
            fill_rounded_rect(pm, tx, ty, tile_w, tile_h, 13.0, bg);
            stroke_rounded_rect(pm, tx, ty, tile_w, tile_h, 13.0, border, 1.0);

            let pad_x = 16.0;
            let top_text_y = ty + (if rows == 1 { 34.0 } else { 25.0 });
            let dw = draw_text(
                pm,
                &fonts.bold,
                if rows == 1 { 18.0 } else { 15.0 },
                tx + pad_x,
                top_text_y,
                &item.day_number,
                c.white,
                0.0,
            );
            draw_text(
                pm,
                &fonts.semibold,
                if rows == 1 { 13.0 } else { 11.5 },
                tx + pad_x + dw + 7.0,
                top_text_y,
                item.weekday_abbr,
                c.silver,
                0.5,
            );
            fill_circle(pm, tx + tile_w - 18.0, top_text_y - 5.0, 4.0, c.accent);

            let hrs_y = ty + tile_h - (if rows == 1 { 46.0 } else { 26.0 });
            draw_text(
                pm,
                &fonts.semibold,
                if rows == 1 { 24.0 } else { 18.0 },
                tx + pad_x,
                hrs_y,
                &item.hours_str,
                c.white,
                -0.3,
            );
            if rows == 1 {
                let msgs_str = format!("{} msgs", lang.format_number(item.messages));
                draw_text(
                    pm,
                    &fonts.regular,
                    14.0,
                    tx + pad_x,
                    ty + tile_h - 18.0,
                    &msgs_str,
                    c.silver,
                    0.0,
                );
            }
        }

        if plan.overflow_days > 0 {
            let i = plan.daily_schedule.len();
            let col = i % cols;
            let row = i / cols;
            let tx = grid_x + col as f32 * (tile_w + gap);
            let ty = grid_y + row as f32 * (tile_h + gap);

            fill_rounded_rect(pm, tx, ty, tile_w, tile_h, 13.0, c.tile_bg);
            stroke_rounded_rect(pm, tx, ty, tile_w, tile_h, 13.0, c.hairline, 1.0);
            let top_text_y = ty + (if rows == 1 { 34.0 } else { 25.0 });
            let more = lang.more_days_label(plan.overflow_days);
            draw_text(
                pm,
                &fonts.bold,
                15.0,
                tx + 16.0,
                top_text_y,
                &more,
                c.white,
                0.0,
            );
            draw_text(
                pm,
                &fonts.regular,
                14.0,
                tx + 16.0,
                ty + tile_h - 22.0,
                lang.same_pace(),
                c.silver,
                0.0,
            );
        }
    }
}

fn hero_metrics(plan: &XPPlan, lang: Lang, verb_msgs: &str) -> (&'static str, String, String) {
    if plan.has_deadline {
        let daily_str = plan
            .medium
            .daily_time_str
            .clone()
            .unwrap_or_else(|| plan.medium.total_time_str.clone());
        let d_msgs = plan.medium.daily_messages.unwrap_or(0.0).round() as u64;
        (
            lang.hero_daily_eyebrow(),
            daily_str,
            format!(
                "{} {} • {} {}",
                lang.format_number(plan.medium.total_messages),
                verb_msgs,
                lang.format_number(d_msgs),
                lang.per_day_compact()
            ),
        )
    } else {
        (
            lang.hero_total_eyebrow(),
            plan.medium.total_time_str.clone(),
            format!(
                "{} {}",
                lang.format_number(plan.medium.total_messages),
                verb_msgs
            ),
        )
    }
}

fn render_scenarios_footer(
    pm: &mut Pixmap,
    plan: &XPPlan,
    fonts: &FontPack,
    lang: Lang,
    c: &RenderColors,
    is_regression: bool,
) {
    let bot_y = 816.0;
    let bot_h = 212.0;
    let bot_x = 64.0;
    let bot_w = 1792.0;
    draw_bento_card(pm, bot_x, bot_y, bot_w, bot_h, c.card_bg, c.hairline);

    draw_text(
        pm,
        &fonts.bold,
        13.5,
        bot_x + 36.0,
        bot_y + 38.0,
        lang.scenarios_header(),
        c.silver,
        1.2,
    );

    let inner_x = bot_x + 36.0;
    let inner_w = bot_w - 72.0;
    let col_w = inner_w / 3.0;
    let pa = c.pill_alpha;

    draw_scenario_col(
        pm,
        fonts,
        &plan.optimistic,
        c.green,
        c.green.with_alpha(pa),
        c.white,
        c.silver,
        inner_x,
        bot_y + 58.0,
        is_regression,
        plan.has_deadline,
        lang,
    );
    draw_line(
        pm,
        inner_x + col_w - 16.0,
        bot_y + 62.0,
        inner_x + col_w - 16.0,
        bot_y + bot_h - 28.0,
        c.hairline,
        1.0,
    );

    draw_scenario_col(
        pm,
        fonts,
        &plan.medium,
        c.accent,
        c.accent.with_alpha(pa),
        c.white,
        c.silver,
        inner_x + col_w + 16.0,
        bot_y + 58.0,
        is_regression,
        plan.has_deadline,
        lang,
    );
    draw_line(
        pm,
        inner_x + col_w * 2.0 - 16.0,
        bot_y + 62.0,
        inner_x + col_w * 2.0 - 16.0,
        bot_y + bot_h - 28.0,
        c.hairline,
        1.0,
    );

    draw_scenario_col(
        pm,
        fonts,
        &plan.conservative,
        c.orange,
        c.orange.with_alpha(pa),
        c.white,
        c.silver,
        inner_x + col_w * 2.0 + 16.0,
        bot_y + 58.0,
        is_regression,
        plan.has_deadline,
        lang,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_scenario_col(
    pm: &mut Pixmap,
    fonts: &FontPack,
    sc: &ScenarioResult,
    fg: RgbaColor,
    pill_bg: RgbaColor,
    primary_text: RgbaColor,
    secondary_text: RgbaColor,
    x: f32,
    y: f32,
    is_regression: bool,
    has_deadline: bool,
    lang: Lang,
) {
    let sign = if is_regression { "-" } else { "" };
    let pill_label = format!("{} • {}{} XP/msg", sc.label, sign, sc.xp_per_msg);
    let label_w = measure_text(&fonts.semibold, 15.0, &pill_label, 0.0);
    let pill_w = label_w + 42.0;
    let pill_h = 32.0;

    fill_rounded_rect(pm, x, y, pill_w, pill_h, 16.0, pill_bg);
    fill_circle(pm, x + 16.0, y + pill_h * 0.5, 4.0, fg);
    draw_text(
        pm,
        &fonts.semibold,
        15.0,
        x + 28.0,
        y + 21.5,
        &pill_label,
        fg,
        0.0,
    );

    let msgs_fmt = lang.format_number(sc.total_messages);
    let (primary, meta) = if has_deadline {
        let daily_str = sc
            .daily_time_str
            .clone()
            .unwrap_or_else(|| sc.total_time_str.clone());
        let daily_msgs = lang.format_number(sc.daily_messages.unwrap_or(0.0).round() as u64);
        (
            daily_str,
            format!(
                "Total: {} • {} {} • {} msgs",
                sc.total_time_str,
                daily_msgs,
                lang.per_day_compact(),
                msgs_fmt
            ),
        )
    } else {
        (
            sc.total_time_str.clone(),
            format!(
                "{} {} • {} min",
                msgs_fmt,
                if is_regression {
                    lang.verb_msgs_regression()
                } else {
                    lang.verb_msgs_progression()
                },
                lang.format_number(sc.total_minutes)
            ),
        )
    };

    draw_text(
        pm,
        &fonts.bold,
        42.0,
        x,
        y + 86.0,
        &primary,
        primary_text,
        -1.0,
    );
    draw_text(
        pm,
        &fonts.regular,
        15.5,
        x,
        y + 116.0,
        &meta,
        secondary_text,
        0.0,
    );
}

/// Anti-aliased Apple Fitness Ring with rounded end-caps.
#[allow(clippy::too_many_arguments)]
fn draw_progress_ring(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    ratio: f32,
    track_col: RgbaColor,
    fill_col: RgbaColor,
) {
    // Full circular track
    if let Some(track_path) = PathBuilder::from_circle(cx, cy, radius) {
        let mut paint = Paint::default();
        paint.set_color(track_col.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width: thickness,
            ..Stroke::default()
        };
        pm.stroke_path(&track_path, &paint, &stroke, Transform::identity(), None);
    }

    let clamped = ratio.clamp(0.0, 1.0);
    if clamped <= 0.002 {
        return;
    }

    let sweep = clamped * 2.0 * PI;
    let steps = ((clamped * 96.0).ceil() as usize).max(8);
    let start_ang = -PI * 0.5;

    let mut pb = PathBuilder::new();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let ang = start_ang + sweep * t;
        let px = cx + radius * ang.cos();
        let py = cy + radius * ang.sin();
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }

    if let Some(arc_path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(fill_col.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width: thickness,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&arc_path, &paint, &stroke, Transform::identity(), None);
    }
}

fn draw_embedded_logo(pm: &mut Pixmap, x: f32, y: f32, size: u32) {
    static CACHED_LOGO_24: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    const LOGO_BYTES: &[u8] = include_bytes!("../assets/logo.png");

    let premul_opt = if size == 24 {
        CACHED_LOGO_24
            .get_or_init(|| decode_premul_logo(LOGO_BYTES, 24))
            .clone()
    } else {
        decode_premul_logo(LOGO_BYTES, size)
    };

    if let Some(premul) = premul_opt {
        if let Some(logo_pm) =
            IntSize::from_wh(size, size).and_then(|sz| Pixmap::from_vec(premul, sz))
        {
            pm.draw_pixmap(
                x.round() as i32,
                y.round() as i32,
                logo_pm.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
}

fn decode_premul_logo(bytes: &[u8], size: u32) -> Option<Vec<u8>> {
    let dyn_img = image::load_from_memory(bytes).ok()?;
    let resized = image::imageops::resize(&dyn_img.to_rgba8(), size, size, FilterType::Lanczos3);
    let mut premul = Vec::with_capacity((size * size * 4) as usize);
    for px in resized.pixels() {
        let a = px.0[3] as u32;
        premul.push(((px.0[0] as u32 * a + 127) / 255) as u8);
        premul.push(((px.0[1] as u32 * a + 127) / 255) as u8);
        premul.push(((px.0[2] as u32 * a + 127) / 255) as u8);
        premul.push(px.0[3]);
    }
    Some(premul)
}

#[allow(clippy::too_many_arguments)]
fn draw_avatar(
    pm: &mut Pixmap,
    avatar: Option<&RgbaImage>,
    username: &str,
    x: f32,
    y: f32,
    size: u32,
    fonts: &FontPack,
    avatar_bg: RgbaColor,
    ring_color: RgbaColor,
    initials_color: RgbaColor,
) {
    let r = size as f32 * 0.5;
    let cx = x + r;
    let cy = y + r;

    if let Some(img) = avatar {
        let resized = if img.width() != size || img.height() != size {
            image::imageops::resize(img, size, size, FilterType::Lanczos3)
        } else {
            img.clone()
        };
        let mut premul = Vec::with_capacity((size * size * 4) as usize);
        for px in resized.pixels() {
            let a = px.0[3] as u32;
            premul.push(((px.0[0] as u32 * a + 127) / 255) as u8);
            premul.push(((px.0[1] as u32 * a + 127) / 255) as u8);
            premul.push(((px.0[2] as u32 * a + 127) / 255) as u8);
            premul.push(px.0[3]);
        }
        if let Some(av_pm) =
            IntSize::from_wh(size, size).and_then(|sz| Pixmap::from_vec(premul, sz))
        {
            pm.draw_pixmap(
                x.round() as i32,
                y.round() as i32,
                av_pm.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        stroke_circle(pm, cx, cy, r, ring_color, 1.5);
    } else {
        fill_circle(pm, cx, cy, r, avatar_bg);
        stroke_circle(pm, cx, cy, r, ring_color, 1.5);
        let initials = extract_initials(username);
        draw_text_centered(
            pm,
            &fonts.bold,
            size as f32 * 0.36,
            cx,
            cy + size as f32 * 0.12,
            &initials,
            initials_color,
        );
    }
}

fn extract_initials(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return "?".to_string();
    }
    if parts.len() == 1 {
        return parts[0].chars().take(2).collect::<String>().to_uppercase();
    }
    let a = parts[0].chars().next().unwrap_or('?');
    let b = parts[parts.len() - 1].chars().next().unwrap_or('?');
    format!("{a}{b}").to_uppercase()
}

/// Fast 2x2 box-filter downscale (1920x1080 -> 960x540 straight RGBA) for ultra-low RAM live preview.
pub fn pixmap_to_half_preview_rgba(pm: &Pixmap) -> (usize, usize, Vec<u8>) {
    let w = pm.width() as usize;
    let h = pm.height() as usize;
    let pw = w / 2;
    let ph = h / 2;
    let pixels = pm.pixels();
    let mut out = Vec::with_capacity(pw * ph * 4);

    for y in 0..ph {
        let row0 = (y * 2) * w;
        let row1 = (y * 2 + 1) * w;
        for x in 0..pw {
            let x0 = x * 2;
            let p00 = pixels[row0 + x0];
            let p01 = pixels[row0 + x0 + 1];
            let p10 = pixels[row1 + x0];
            let p11 = pixels[row1 + x0 + 1];
            // Infographic background is 100% opaque (alpha=255), so averaging premultiplied channels is exact
            let r = ((p00.red() as u16 + p01.red() as u16 + p10.red() as u16 + p11.red() as u16)
                >> 2) as u8;
            let g = ((p00.green() as u16
                + p01.green() as u16
                + p10.green() as u16
                + p11.green() as u16)
                >> 2) as u8;
            let b =
                ((p00.blue() as u16 + p01.blue() as u16 + p10.blue() as u16 + p11.blue() as u16)
                    >> 2) as u8;
            out.push(r);
            out.push(g);
            out.push(b);
            out.push(255);
        }
    }
    (pw, ph, out)
}

// ---- Vector Primitives ----

fn draw_bento_card(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    card_bg: RgbaColor,
    hairline: RgbaColor,
) {
    fill_rounded_rect(pm, x, y, w, h, 22.0, card_bg);
    stroke_rounded_rect(pm, x, y, w, h, 22.0, hairline, 1.0);
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<tiny_skia::Path> {
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    const K: f32 = 0.552_284_8;
    let c = r * K;

    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + c, y, x + w, y + r - c, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + c, x + w - r + c, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - c, y + h, x, y + h - r + c, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - c, x + r - c, y, x + r, y);
    pb.close();
    pb.finish()
}

fn fill_rounded_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: RgbaColor) {
    if let Some(path) = rounded_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        pm.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn stroke_rounded_rect(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: RgbaColor,
    width: f32,
) {
    if let Some(path) = rounded_rect_path(x + 0.5, y + 0.5, w - 1.0, h - 1.0, r) {
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, color: RgbaColor) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        pm.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn stroke_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, color: RgbaColor, width: f32) {
    if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn draw_line(pm: &mut Pixmap, x1: f32, y1: f32, x2: f32, y2: f32, color: RgbaColor, width: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

// ---- Anti-Aliased Typography (ab_glyph) ----

fn measure_text(font: &FontArc, px: f32, text: &str, tracking: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(px));
    let mut width = 0.0f32;
    let mut prev_id = None;
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(prev) = prev_id {
            width += scaled.kern(prev, gid) + tracking;
        }
        width += scaled.h_advance(gid);
        prev_id = Some(gid);
    }
    width
}

fn truncate_text(font: &FontArc, px: f32, text: &str, max_w: f32) -> String {
    if measure_text(font, px, text, -0.5) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut test = out.clone();
        test.push(ch);
        test.push('…');
        if measure_text(font, px, &test, -0.5) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    pm: &mut Pixmap,
    font: &FontArc,
    px: f32,
    x: f32,
    baseline_y: f32,
    text: &str,
    color: RgbaColor,
    tracking: f32,
) -> f32 {
    let scaled = font.as_scaled(PxScale::from(px));
    let pm_w = pm.width() as i32;
    let pm_h = pm.height() as i32;
    let pixels = pm.pixels_mut();

    let mut pen_x = x;
    let mut prev_id = None;

    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(prev) = prev_id {
            pen_x += scaled.kern(prev, gid) + tracking;
        }
        let glyph =
            gid.with_scale_and_position(PxScale::from(px), ab_glyph::point(pen_x, baseline_y));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            let min_x = bounds.min.x.floor() as i32;
            let min_y = bounds.min.y.floor() as i32;
            outlined.draw(|gx, gy, cov| {
                let alpha = (cov * (color.3 as f32 / 255.0)).clamp(0.0, 1.0);
                if alpha <= 0.002 {
                    return;
                }
                let px_x = min_x + gx as i32;
                let px_y = min_y + gy as i32;
                if px_x < 0 || px_y < 0 || px_x >= pm_w || px_y >= pm_h {
                    return;
                }
                let idx = (px_y * pm_w + px_x) as usize;
                let dst = pixels[idx];
                let inv = 1.0 - alpha;
                let out_r = (color.0 as f32 * alpha + dst.red() as f32 * inv)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let out_g = (color.1 as f32 * alpha + dst.green() as f32 * inv)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let out_b = (color.2 as f32 * alpha + dst.blue() as f32 * inv)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                if let Some(blended) = PremultipliedColorU8::from_rgba(out_r, out_g, out_b, 255) {
                    pixels[idx] = blended;
                }
            });
        }
        pen_x += scaled.h_advance(gid);
        prev_id = Some(gid);
    }
    pen_x - x
}

fn draw_text_right(
    pm: &mut Pixmap,
    font: &FontArc,
    px: f32,
    right_x: f32,
    baseline_y: f32,
    text: &str,
    color: RgbaColor,
) {
    let w = measure_text(font, px, text, 0.0);
    draw_text(pm, font, px, right_x - w, baseline_y, text, color, 0.0);
}

fn draw_text_centered(
    pm: &mut Pixmap,
    font: &FontArc,
    px: f32,
    center_x: f32,
    baseline_y: f32,
    text: &str,
    color: RgbaColor,
) {
    let w = measure_text(font, px, text, 0.0);
    draw_text(
        pm,
        font,
        px,
        center_x - w * 0.5,
        baseline_y,
        text,
        color,
        0.0,
    );
}
