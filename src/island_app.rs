//! MEE6 Dynamic Insland by hansuke
//! Dynamic Island nativa em Rust para Windows, 100% focada em conectar ao seu
//! servidor Discord via MEE6 para acompanhar seu XP ao vivo e prever quando você
//! vai atingir o nível desejado.

use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration as StdDuration, Instant};

use arboard::Clipboard;
use chrono::{Datelike, Duration, Local, NaiveDate};
use egui::{
    Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke,
    TextureHandle, TextureOptions, Ui, Vec2, ViewportCommand,
};

use crate::config::{load_config, save_config, IslandConfig};
use crate::i18n::Lang;
use crate::island_theme::{IslandPalette, IslandPosition, IslandShape, IslandTheme, SpectrumStyle};
use crate::math::{
    build_discord_markdown, calculate_xp_plan, format_minutes, format_xp_number, xp_for_level,
    DeadlineMode, Milestone, PlanMode, XPPlan,
};
use crate::mee6_api::{self, SyncEvent};
use crate::sound::{self, AlertSound};
use crate::spring::{AnimStyle, IslandPhysics};
use crate::startup;
use crate::update_check;

pub const CANVAS_W: f32 = 540.0;
pub const CANVAS_H: f32 = 448.0;
const STUDIO_W: f32 = 960.0;
const STUDIO_H: f32 = 600.0;
const CONFIRMED_INTERVAL: StdDuration = StdDuration::from_secs(60);
const AUTO_INTERVAL: StdDuration = StdDuration::from_secs(70);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Reminder {
    Idle,
    Running(StdDuration),
    Paused(StdDuration),
    Waiting,
}

#[test]
fn cancel_stops_all_reminder_states() {
    for confirmed in [true, false] {
        for mut timer in [
            Reminder::Running(StdDuration::from_secs(1)),
            Reminder::Paused(AUTO_INTERVAL),
            Reminder::Waiting,
        ] {
            timer.cancel();
            assert!(!timer.advance(AUTO_INTERVAL, confirmed));
            assert_eq!(timer, Reminder::Idle);
            assert!(timer.timer_rect(Rect::ZERO).is_none());
            assert_ne!(timer.label(confirmed), "Enviei mensagem");
            assert_eq!(
                timer.click(confirmed),
                Reminder::Running(if confirmed {
                    CONFIRMED_INTERVAL
                } else {
                    AUTO_INTERVAL
                })
            );
        }
    }
}

impl Reminder {
    fn timer_rect(self, rect: Rect) -> Option<Rect> {
        if self == Reminder::Idle {
            return None;
        }
        Some(Rect::from_center_size(
            Pos2::new(rect.left() + 160.0, rect.center().y),
            Vec2::new(132.0, 30.0),
        ))
    }

    fn cancel(&mut self) {
        *self = Self::Idle;
    }

    fn click(self, confirmed: bool) -> Self {
        match self {
            Self::Idle | Self::Waiting => Self::Running(if confirmed {
                CONFIRMED_INTERVAL
            } else {
                AUTO_INTERVAL
            }),
            Self::Running(left) => Self::Paused(left),
            Self::Paused(left) => Self::Running(left),
        }
    }

    fn advance(&mut self, elapsed: StdDuration, confirmed: bool) -> bool {
        let Self::Running(left) = self else {
            return false;
        };
        *left = left.saturating_sub(elapsed);
        if !left.is_zero() {
            return false;
        }
        *self = if confirmed {
            Self::Waiting
        } else {
            Self::Running(AUTO_INTERVAL)
        };
        true
    }

    fn running(self) -> bool {
        matches!(self, Self::Running(_))
    }

    fn warning(self) -> bool {
        matches!(self, Self::Running(left) if left <= StdDuration::from_secs(10))
    }

    fn label(self, confirmed: bool) -> String {
        match self {
            Self::Waiting => "Enviei mensagem".into(),
            Self::Idle if confirmed => format!("▶ {}", reminder_text(CONFIRMED_INTERVAL)),
            Self::Idle => format!("▶ {}", reminder_text(AUTO_INTERVAL)),
            Self::Running(left) => format!("⏸ {}", reminder_text(left)),
            Self::Paused(left) => format!("▶ {}", reminder_text(left)),
        }
    }
}

fn forecast_image(
    plan: &XPPlan,
    avatar: Option<&image::RgbaImage>,
    lang: Lang,
) -> Result<arboard::ImageData<'static>, String> {
    use crate::renderer::{render_infographic, FontPack};
    use crate::theme::{ChartLayout, ChartTheme, ExportFormat};
    let pm = render_infographic(
        plan,
        avatar,
        &FontPack::load()?,
        lang,
        ChartTheme::Midnight,
        ChartLayout::BentoGrid,
        ExportFormat::Square1x1,
    );
    Ok(arboard::ImageData {
        width: pm.width() as usize,
        height: pm.height() as usize,
        // O fundo opaco torna RGBA pré-multiplicado e RGBA direto idênticos.
        bytes: pm.take().into(),
    })
}

#[test]
fn forecast_image_has_full_rgba_buffer() {
    let plan = calculate_xp_plan(
        "Alex",
        23,
        116,
        crate::math::Target::AtLeast(30),
        DeadlineMode::DailyHours(2.0),
        None,
        10,
        Lang::Pt,
        &[],
    );
    let img = forecast_image(&plan, None, Lang::Pt).unwrap();
    assert_eq!((img.width, img.height), (1080, 1080));
    assert_eq!(img.bytes.len(), 1080 * 1080 * 4);
    assert!(img.bytes.chunks_exact(4).all(|p| p[3] == 255));
    assert!(img.bytes.chunks_exact(4).any(|p| p[0] > 200));
}

fn reminder_text(remaining: StdDuration) -> String {
    let secs = remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0);
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

#[test]
fn automatic_reminder_warns_and_restarts_once() {
    let mut timer = Reminder::Idle.click(false);
    assert!(!timer.advance(StdDuration::from_secs(59), false));
    assert!(!timer.warning());
    assert!(!timer.advance(StdDuration::from_secs(1), false));
    assert!(timer.warning());
    assert!(timer.label(false).contains("00:10"));
    assert!(timer.advance(StdDuration::from_secs(10), false));
    assert_eq!(timer, Reminder::Running(AUTO_INTERVAL));
    assert!(timer.advance(StdDuration::from_secs(200), false));
    assert_eq!(timer, Reminder::Running(AUTO_INTERVAL));
}

#[test]
fn confirmation_prompt_only_after_expiry() {
    let mut timer = Reminder::Idle;
    assert!(timer.timer_rect(Rect::ZERO).is_none());
    timer = timer.click(true);
    assert_ne!(timer.label(true), "Enviei mensagem");
    assert!(timer.advance(CONFIRMED_INTERVAL, true));
    assert!(timer.timer_rect(Rect::ZERO).is_some());
    assert_eq!(timer.label(true), "Enviei mensagem");
}

#[test]
fn confirmed_reminder_waits_for_each_message() {
    let mut timer = Reminder::Idle;
    assert!(!timer.advance(CONFIRMED_INTERVAL, true));
    timer = timer.click(true);
    assert!(!timer.advance(StdDuration::from_secs(49), true));
    assert!(!timer.warning());
    assert!(!timer.advance(StdDuration::from_secs(1), true));
    assert!(timer.warning());
    assert!(!timer.advance(StdDuration::from_millis(9999), true));
    assert!(timer.label(true).contains("00:01"));
    assert!(timer.advance(StdDuration::from_millis(1), true));
    assert_eq!(timer, Reminder::Waiting);
    assert!(!timer.advance(StdDuration::from_secs(300), true));
    assert_eq!(timer, Reminder::Waiting);
    timer = timer.click(true);
    assert!(timer.label(true).contains("01:00"));
    assert!(timer.advance(CONFIRMED_INTERVAL, true));
    assert_eq!(timer, Reminder::Waiting);
}

#[test]
fn reminder_pause_preserves_time() {
    let mut timer = Reminder::Idle.click(true);
    timer.advance(StdDuration::from_secs(42), true);
    timer = timer.click(true);
    assert!(!timer.advance(CONFIRMED_INTERVAL, true));
    assert_eq!(
        timer.click(true),
        Reminder::Running(StdDuration::from_secs(18))
    );
}

const NUM_TABS: usize = 5;

fn wheel_tab(tab: usize, raw: f32, remaining: f32) -> usize {
    // A scroll area clears the remaining delta when it scrolls. Ignore inertia alone.
    if raw < -0.2 && remaining < 0.0 && tab + 1 < NUM_TABS {
        tab + 1
    } else if raw > 0.2 && remaining > 0.0 {
        tab.saturating_sub(1)
    } else {
        tab
    }
}

#[test]
fn settings_scrolls_before_switching_tabs() {
    assert_eq!(wheel_tab(3, -40.0, 0.0), 3);
    assert_eq!(wheel_tab(3, 40.0, 0.0), 3);
    assert_eq!(wheel_tab(3, -40.0, -5.0), 4);
    assert_eq!(wheel_tab(3, 40.0, 5.0), 2);
    assert_eq!(wheel_tab(3, 0.0, -5.0), 3);
    assert_eq!(wheel_tab(4, -40.0, -5.0), 4);
    assert_eq!(wheel_tab(0, 40.0, 5.0), 0);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScheduleMode {
    Free,
    TargetDate,
    DailyHours,
}

impl ScheduleMode {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => ScheduleMode::TargetDate,
            2 => ScheduleMode::DailyHours,
            _ => ScheduleMode::Free,
        }
    }
    fn to_u8(self) -> u8 {
        match self {
            ScheduleMode::Free => 0,
            ScheduleMode::TargetDate => 1,
            ScheduleMode::DailyHours => 2,
        }
    }
}

pub struct DynamicIslandApp {
    // Aparência & sistema
    lang: Lang,
    island_theme: IslandTheme,
    applied_visual_theme: Option<IslandTheme>,
    island_shape: IslandShape,
    island_position: IslandPosition,
    anim_style: AnimStyle,
    spectrum_style: SpectrumStyle,
    hover_expand: bool,
    free_position: Option<(i32, i32)>,
    drag_offset: Option<Vec2>,
    run_on_startup: bool,
    progress: crate::progress::Progress,
    level_until: Option<Instant>,
    check_game: Instant,
    applied_size: Option<u8>,
    hidden_for_game: bool,
    studio_mode: bool,

    // Conexão MEE6 / Discord
    discord_guild_id: String,
    discord_user_query: String,
    auto_sync_discord: bool,
    connected_guild_name: Option<String>,
    connected_rank: Option<usize>,
    last_sync_clock: Option<String>,
    sync_error: Option<String>,
    failure_history: Vec<String>,
    sync_rx: Option<mee6_api::Search>,
    rank_cache: mee6_api::RankCache,
    rank_hint: String,
    search_rank: usize,
    retry_until: Option<Instant>,
    last_auto_sync: Instant,

    // Dados ao vivo do jogador + alvo de previsão
    username: String,
    current_level: u32,
    current_xp: u64,
    target_level: u32,
    schedule_mode: ScheduleMode,
    deadline_day: u32,
    deadline_month: u32,
    deadline_year: i32,
    deadline_hour: u32,
    deadline_minute: u32,
    daily_hours: f32,
    milestones: Vec<Milestone>,
    avatar: Option<image::RgbaImage>,
    avatar_tex: Option<TextureHandle>,

    // Lembrete recorrente de mensagem
    reminder: Reminder,
    confirm_message: bool,
    sound_enabled: bool,
    alert_sound: AlertSound,
    alert_flash_until: Option<Instant>,

    // Física, Hover, Abas e Win32 Clip Region
    physics: IslandPhysics,
    active_tab: usize,
    expanded: bool,
    hover_since: Option<Instant>,
    leave_since: Option<Instant>,
    last_scroll_switch: Instant,
    last_frame: Instant,
    start_time: Instant,
    position_dirty: bool,
    window_outer_pos: Option<Pos2>,
    #[cfg(windows)]
    hwnd: windows::Win32::Foundation::HWND,
    last_rgn_key: (i32, i32, i32, i32, i32, bool),

    // Toast & Update checker
    toast_text: Option<String>,
    toast_until: Option<Instant>,
    update_rx: Option<Receiver<Option<update_check::Release>>>,
    available_update: Option<update_check::Release>,
    next_check: Instant,
    download_rx: Option<Receiver<Result<tempfile::NamedTempFile, &'static str>>>,
    update_error: Option<&'static str>,
    config_dirty_since: Option<Instant>,
}

impl DynamicIslandApp {
    pub fn new(hwnd: windows::Win32::Foundation::HWND) -> Self {
        let cfg = load_config();
        let now = Local::now();
        let fallback_date = now.date_naive() + Duration::days(7);

        let (dl_d, dl_m, dl_y) =
            if NaiveDate::from_ymd_opt(cfg.deadline_year, cfg.deadline_month, cfg.deadline_day)
                .is_some()
            {
                (cfg.deadline_day, cfg.deadline_month, cfg.deadline_year)
            } else {
                (
                    fallback_date.day(),
                    fallback_date.month(),
                    fallback_date.year(),
                )
            };

        let now_inst = Instant::now();
        startup::set_run_on_startup(cfg.run_on_startup);

        let has_saved_server =
            !cfg.discord_guild_id.trim().is_empty() && !cfg.discord_user_query.trim().is_empty();

        let mut app = Self {
            lang: cfg.lang,
            island_theme: cfg.island_theme,
            applied_visual_theme: None,
            island_shape: cfg.island_shape,
            island_position: cfg.island_position,
            anim_style: cfg.anim_style,
            spectrum_style: cfg.spectrum_style,
            hover_expand: cfg.hover_expand,
            free_position: cfg.free_position,
            drag_offset: None,
            run_on_startup: cfg.run_on_startup,
            progress: cfg.progress,
            level_until: None,
            check_game: now_inst,
            applied_size: None,
            hidden_for_game: false,
            studio_mode: false,

            discord_guild_id: cfg.discord_guild_id,
            discord_user_query: cfg.discord_user_query,
            auto_sync_discord: cfg.auto_sync_discord,
            connected_guild_name: None,
            connected_rank: None,
            last_sync_clock: None,
            sync_error: None,
            failure_history: Vec::new(),
            sync_rx: None,
            rank_cache: cfg.rank_cache,
            rank_hint: cfg.rank_hint.map(|n| n.to_string()).unwrap_or_default(),
            search_rank: 1,
            retry_until: None,
            last_auto_sync: now_inst,

            username: cfg.username,
            current_level: cfg.current_level,
            current_xp: cfg.current_xp,
            target_level: cfg.target_level,
            schedule_mode: ScheduleMode::from_u8(cfg.schedule_mode),
            deadline_day: dl_d,
            deadline_month: dl_m,
            deadline_year: dl_y,
            deadline_hour: cfg.deadline_hour,
            deadline_minute: cfg.deadline_minute,
            daily_hours: cfg.daily_hours,
            milestones: cfg.milestones,
            avatar: None,
            avatar_tex: None,

            reminder: Reminder::Idle,
            confirm_message: cfg.confirm_message,
            sound_enabled: cfg.sound_enabled,
            alert_sound: cfg.alert_sound,
            alert_flash_until: None,

            physics: IslandPhysics::new(274.0, 38.0),
            // Se ainda não conectou a nenhum servidor, abre direto na aba Conectar!
            active_tab: if has_saved_server { 0 } else { 2 },
            expanded: true,
            hover_since: None,
            leave_since: None,
            last_scroll_switch: now_inst,
            last_frame: now_inst,
            start_time: now_inst,
            position_dirty: true,
            window_outer_pos: None,
            #[cfg(windows)]
            hwnd,
            last_rgn_key: (0, 0, 0, 0, 0, false),

            toast_text: Some(if has_saved_server {
                "Sincronizando com o MEE6...".to_string()
            } else {
                "Conecte seu servidor MEE6!".to_string()
            }),
            toast_until: Some(now_inst + StdDuration::from_secs(3)),
            update_rx: None,
            next_check: now_inst,
            download_rx: None,
            update_error: None,
            available_update: None,
            config_dirty_since: None,
        };

        if has_saved_server {
            app.start_discord_sync(false);
        }
        app
    }

    fn is_connected(&self) -> bool {
        self.connected_guild_name.is_some()
    }

    fn waiting_for_mee6(&self) -> bool {
        self.sync_rx.is_some() && self.retry_until.is_some_and(|t| t > Instant::now())
    }

    fn start_discord_sync(&mut self, notify: bool) {
        if self.sync_rx.is_some() {
            return;
        }
        let guild = self.discord_guild_id.clone();
        let query = self
            .progress
            .current()
            .map(|profile| profile.user.clone())
            .unwrap_or_else(|| self.discord_user_query.clone());
        if guild.trim().is_empty() || query.trim().is_empty() {
            if notify {
                self.sync_error =
                    Some("Preencha o ID/Link do servidor e seu @usuario.".to_string());
            }
            return;
        }
        let hint = mee6_api::rank_hint(&self.rank_hint);
        if !self.rank_hint.trim().is_empty() && hint.is_none() {
            self.sync_error = Some("Informe uma posição positiva ou deixe o campo vazio.".into());
            return;
        }
        let hint = hint.or_else(|| self.rank_cache.lookup(&guild, &query));
        if !notify && hint.is_none() {
            self.sync_error = Some(
                "Informe a posição do /rank ou clique em Conectar para iniciar a busca.".into(),
            );
            self.active_tab = 2;
            return;
        }
        self.retry_until = None;
        self.search_rank = hint.unwrap_or(1);
        self.sync_error = None;
        self.last_auto_sync = Instant::now();
        if notify {
            self.show_toast("Buscando dados no MEE6...", 55.0);
        }
        self.sync_rx = Some(mee6_api::start(guild, query, hint, !notify));
    }

    fn enter_studio_mode(&mut self, ctx: &egui::Context) {
        self.studio_mode = true;
        self.last_rgn_key = (0, 0, 0, 0, 0, false);
        let ppp = ctx.pixels_per_point().max(0.1);
        let (sw_px, sh_px) = get_primary_screen_size();
        let sw = sw_px as f32 / ppp;
        let sh = sh_px as f32 / ppp;
        let size = Vec2::new(
            STUDIO_W.min((sw - 24.0).max(1.0)),
            STUDIO_H.min((sh - 68.0).max(1.0)),
        );
        let pos = Pos2::new(
            ((sw - size.x) * 0.5).max(16.0),
            ((sh - 44.0 - size.y) * 0.5).max(8.0),
        );
        self.window_outer_pos = Some(pos);
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
    }

    fn exit_studio_mode(&mut self, ctx: &egui::Context) {
        self.studio_mode = false;
        self.expanded = false;
        self.last_rgn_key = (0, 0, 0, 0, 0, false);
        self.position_dirty = true;
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(CANVAS_W, CANVAS_H)));
    }

    fn show_toast(&mut self, msg: impl Into<String>, nudge: f32) {
        self.toast_text = Some(msg.into());
        self.toast_until = Some(Instant::now() + StdDuration::from_secs(3));
        self.physics.trigger_nudge(nudge);
    }

    fn mark_config_dirty(&mut self) {
        self.config_dirty_since = Some(Instant::now());
    }

    fn flush_config_if_needed(&mut self, force: bool) {
        let should = match self.config_dirty_since {
            Some(t) => force || t.elapsed() >= StdDuration::from_millis(600),
            None => false,
        };
        if !should {
            return;
        }
        let mut cfg = IslandConfig::default();
        cfg.lang = self.lang;
        cfg.island_theme = self.island_theme;
        cfg.island_shape = self.island_shape;
        cfg.island_position = self.island_position;
        cfg.anim_style = self.anim_style;
        cfg.spectrum_style = self.spectrum_style;
        cfg.alert_sound = self.alert_sound;
        cfg.confirm_message = self.confirm_message;
        cfg.sound_enabled = self.sound_enabled;
        cfg.hover_expand = self.hover_expand;
        cfg.free_position = self.free_position;
        cfg.run_on_startup = self.run_on_startup;
        cfg.discord_guild_id = self.discord_guild_id.clone();
        if let Some(i) = self.progress.active {
            self.progress.profiles[i].target = self.target_level;
        }
        cfg.progress = self.progress.clone();
        cfg.rank_cache = self.rank_cache.clone();
        cfg.rank_hint = mee6_api::rank_hint(&self.rank_hint);
        cfg.discord_user_query = self.discord_user_query.clone();
        cfg.auto_sync_discord = self.auto_sync_discord;
        cfg.username = self.username.clone();
        cfg.current_level = self.current_level;
        cfg.current_xp = self.current_xp;
        cfg.target_level = self.target_level;
        cfg.schedule_mode = self.schedule_mode.to_u8();
        cfg.deadline_day = self.deadline_day;
        cfg.deadline_month = self.deadline_month;
        cfg.deadline_year = self.deadline_year;
        cfg.deadline_hour = self.deadline_hour;
        cfg.deadline_minute = self.deadline_minute;
        cfg.daily_hours = self.daily_hours;
        cfg.milestones = self.milestones.clone();
        if save_config(&cfg).is_ok() {
            self.config_dirty_since = None;
        } else {
            self.config_dirty_since = Some(Instant::now());
        }
    }

    fn build_plan(&self) -> XPPlan {
        let mode = match self.schedule_mode {
            ScheduleMode::Free => DeadlineMode::None,
            ScheduleMode::TargetDate => {
                let dt = NaiveDate::from_ymd_opt(
                    self.deadline_year,
                    self.deadline_month,
                    self.deadline_day,
                )
                .and_then(|d| d.and_hms_opt(self.deadline_hour, self.deadline_minute, 0));
                match dt {
                    Some(t) => DeadlineMode::TargetDate(t),
                    None => DeadlineMode::None,
                }
            }
            ScheduleMode::DailyHours => DeadlineMode::DailyHours(self.daily_hours),
        };
        calculate_xp_plan(
            &self.username,
            self.current_level,
            self.current_xp,
            crate::math::Target::AtLeast(self.target_level),
            mode,
            None,
            10,
            self.lang,
            &self.milestones,
        )
    }

    fn timer_color(&self, pal: IslandPalette, time: f64) -> Color32 {
        if self.reminder.warning() {
            let pulse = (time * 4.0).sin() as f32;
            if pal.is_light {
                Color32::from_rgb(255, 196, 35)
            } else {
                Color32::from_rgb(255, (211.0 + pulse * 23.0) as u8, 65)
            }
        } else if self.reminder == Reminder::Waiting
            || self.alert_flash_until.is_some_and(|t| Instant::now() < t)
        {
            pal.green
        } else {
            pal.accent
        }
    }

    fn click_reminder(&mut self) {
        self.reminder = self.reminder.click(self.confirm_message);
        self.alert_flash_until = None;
        self.toast_until = None;
    }

    fn tick_cooldown(&mut self, elapsed: StdDuration) {
        if self.reminder.advance(elapsed, self.confirm_message) {
            self.alert_flash_until = Some(Instant::now() + StdDuration::from_secs(4));
            if self.sound_enabled {
                sound::play_alert_sound(self.alert_sound);
            }
            if !self.confirm_message {
                self.show_toast("Hora de enviar uma mensagem no Discord", 100.0);
            }
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.sync_rx {
            let event = match rx.events.try_recv() {
                Ok(event) => Some(event),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(SyncEvent::Finished(Err(
                    "Busca interrompida. Tente novamente.".into(),
                ))),
            };
            if let Some(event) = event {
                let result = match event {
                    SyncEvent::Retry(until) => {
                        self.retry_until = Some(until);
                        return;
                    }
                    SyncEvent::Searching(start) => {
                        self.retry_until = None;
                        self.search_rank = start;
                        return;
                    }
                    SyncEvent::Finished(result) => result,
                };
                self.last_auto_sync = Instant::now();
                self.sync_rx = None;
                match result {
                    Ok(data) => {
                        let first_connect = self.connected_guild_name.is_none();
                        self.sync_error = None;
                        self.connected_guild_name = Some(data.guild_name.clone());
                        self.connected_rank = Some(data.rank);
                        self.rank_cache.remember(
                            &self.discord_guild_id,
                            &self.discord_user_query,
                            data.rank,
                        );
                        self.rank_hint = data.rank.to_string();
                        self.last_sync_clock = Some(Local::now().format("%H:%M:%S").to_string());
                        let guild =
                            mee6_api::extract_guild_id(&self.discord_guild_id).unwrap_or_default();
                        let leveled = self.progress.observe(
                            guild,
                            &data,
                            self.target_level,
                            crate::progress::today(),
                        );
                        self.username = data.username;
                        self.current_level = data.level;
                        self.current_xp = data.current_xp;
                        if !data.role_milestones.is_empty() {
                            self.milestones = data.role_milestones;
                        }
                        self.avatar_tex = None;
                        self.avatar = data.avatar;
                        if let Some(av) = &self.avatar {
                            let cimg = ColorImage::from_rgba_unmultiplied(
                                [av.width() as usize, av.height() as usize],
                                av.as_raw(),
                            );
                            self.avatar_tex = Some(ctx.load_texture(
                                "island_avatar",
                                cimg,
                                TextureOptions::LINEAR,
                            ));
                        }
                        if first_connect && self.active_tab == 2 {
                            self.active_tab = 0;
                        }
                        self.mark_config_dirty();
                        if leveled {
                            self.level_until = Some(Instant::now() + StdDuration::from_secs(4));
                            self.physics.trigger_nudge(95.0);
                        } else if first_connect {
                            self.show_toast(
                                format!(
                                    "{} • Nv. {} (#{})",
                                    data.guild_name, self.current_level, data.rank
                                ),
                                75.0,
                            );
                        }
                    }
                    Err(e) => {
                        self.sync_error = Some(e.clone());
                        self.failure_history.push(format!(
                            "{} · {}",
                            Local::now().format("%d/%m %H:%M"),
                            e
                        ));
                        if self.failure_history.len() > 20 {
                            self.failure_history.remove(0);
                        }
                        self.show_toast(e, 50.0);
                    }
                }
            }
        }

        if self.auto_sync_discord
            && self.sync_error.is_none()
            && self.is_connected()
            && self.sync_rx.is_none()
            && !self.discord_guild_id.trim().is_empty()
            && !self.discord_user_query.trim().is_empty()
            && self.last_auto_sync.elapsed() >= StdDuration::from_secs(60)
        {
            self.start_discord_sync(false);
        }
    }

    fn poll_updates(&mut self, ctx: &egui::Context) {
        if self.update_rx.is_none()
            && self.download_rx.is_none()
            && Instant::now() >= self.next_check
        {
            self.next_check = Instant::now() + StdDuration::from_secs(5 * 60);
            let (tx, rx) = mpsc::channel();
            self.update_rx = Some(rx);
            thread::spawn(move || {
                let _ = tx.send(update_check::check_latest_release(env!(
                    "CARGO_PKG_VERSION"
                )));
            });
        }
        if let Some(rx) = &self.update_rx {
            if let Ok(info) = rx.try_recv() {
                self.update_rx = None;
                if let Some(release) = info {
                    if self.available_update.as_ref().map(|r| &r.tag) != Some(&release.tag) {
                        self.show_toast(format!("Atualização {} disponível", release.tag), 30.0);
                        self.update_error = None;
                    }
                    self.available_update = Some(release);
                }
            }
        }
        if let Some(rx) = &self.download_rx {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Err("Download interrompido"),
            };
            self.download_rx = None;
            let installed = result.and_then(|file| {
                self.flush_config_if_needed(true);
                if self.config_dirty_since.is_some() {
                    return Err("Falha ao salvar ajustes");
                }
                update_check::install(file).map_err(|_| "Falha ao instalar")
            });
            match installed {
                Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Close),
                Err(reason) => self.update_error = Some(reason),
            }
        }
    }

    fn update_banner(&mut self, ui: &mut Ui, pal: IslandPalette) {
        let Some(release) = self.available_update.as_ref() else {
            return;
        };
        ui.horizontal(|ui| {
            let busy = self.download_rx.is_some();
            let caption = if busy {
                "Baixando e verificando...".to_owned()
            } else if let Some(reason) = self.update_error {
                reason.to_owned()
            } else {
                format!("Versão {} disponível", release.tag)
            };
            ui.label(
                RichText::new(caption)
                    .size(11.5)
                    .color(if self.update_error.is_some() {
                        pal.orange
                    } else {
                        pal.fg
                    }),
            );
            if self.update_error.is_some() {
                ui.hyperlink_to("GitHub", update_check::RELEASES_URL);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if busy {
                    ui.spinner();
                } else {
                    let text = if self.update_error.is_some() {
                        "Tentar novamente"
                    } else {
                        "Atualizar agora"
                    };
                    let button = egui::Button::new(
                        RichText::new(text)
                            .size(11.5)
                            .strong()
                            .color(if pal.is_light { Color32::WHITE } else { pal.bg }),
                    )
                    .fill(pal.accent)
                    .corner_radius(9.0)
                    .min_size(Vec2::new(115.0, 24.0));
                    if ui
                        .add(button)
                        .on_hover_text("Baixar, verificar e reiniciar o aplicativo")
                        .clicked()
                    {
                        let release = release.clone();
                        let (tx, rx) = mpsc::channel();
                        self.download_rx = Some(rx);
                        self.update_error = None;
                        thread::spawn(move || {
                            let _ = tx.send(update_check::download(&release));
                        });
                    }
                }
            });
        });
    }

    fn cancel_reminder(&mut self) {
        self.reminder.cancel();
        self.alert_flash_until = None;
        self.toast_until = None;
    }

    fn begin_drag(&mut self, response: &egui::Response, rect: Rect) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(origin) = response.ctx.input(|i| i.pointer.press_origin()) {
                self.drag_offset = Some(rect.center_top() - origin);
            }
        }
    }

    fn position_window(&mut self, ctx: &egui::Context) {
        if let Some(offset) = self.drag_offset {
            if !ctx.input(|i| i.pointer.primary_down()) {
                self.drag_offset = None;
                self.mark_config_dirty();
            } else if let Some((x, y)) = get_cursor_pos_px() {
                let point = Pos2::new(x as f32, y as f32) / ctx.pixels_per_point() + offset;
                self.free_position = Some((point.x.round() as i32, point.y.round() as i32));
                self.position_dirty = true;
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        }
        if !self.position_dirty || self.studio_mode {
            return;
        }
        self.position_dirty = false;
        let ppp = ctx.pixels_per_point().max(0.1);
        let (sw_px, sh_px) = get_primary_screen_size();
        let sw = sw_px as f32 / ppp;
        let sh = sh_px as f32 / ppp;

        let pos = if let Some((x, y)) = self.free_position {
            Pos2::new(
                (x as f32 - CANVAS_W * 0.5).clamp(0.0, (sw - CANVAS_W).max(0.0)),
                (y as f32 - 8.0).clamp(0.0, (sh - CANVAS_H - 44.0).max(0.0)),
            )
        } else {
            match self.island_position {
                IslandPosition::TopCenter => Pos2::new((sw - CANVAS_W) * 0.5, 0.0),
                IslandPosition::TopLeft => Pos2::new(12.0, 0.0),
                IslandPosition::TopRight => Pos2::new((sw - CANVAS_W - 12.0).max(0.0), 0.0),
                IslandPosition::BottomCenter => {
                    Pos2::new((sw - CANVAS_W) * 0.5, (sh - CANVAS_H - 44.0).max(0.0))
                }
            }
        };
        self.window_outer_pos = Some(pos);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
    }

    fn current_island_rect(&self, cur_w: f32, cur_h: f32) -> Rect {
        let nudge = self.physics.nudge.value;
        let w = (cur_w + nudge).clamp(110.0, CANVAS_W - 16.0);
        let h = (cur_h + nudge * 0.16).clamp(34.0, CANVAS_H - 16.0);

        if let (Some((x, y)), Some(origin)) = (self.free_position, self.window_outer_pos) {
            let left = (x as f32 - origin.x - w * 0.5).clamp(0.0, CANVAS_W - w);
            let top = (y as f32 - origin.y).clamp(0.0, CANVAS_H - h);
            return Rect::from_min_size(Pos2::new(left, top), Vec2::new(w, h));
        }

        let cx = CANVAS_W * 0.5;
        let x = match self.island_position {
            IslandPosition::TopLeft => 8.0,
            IslandPosition::TopRight => CANVAS_W - 8.0 - w,
            _ => cx - w * 0.5,
        };

        let y = match self.island_position {
            IslandPosition::BottomCenter => CANVAS_H - 10.0 - h,
            _ => match self.island_shape {
                IslandShape::Notch => 0.0,
                _ => 8.0,
            },
        };

        Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
    }

    fn island_corner_radius(&self, rect: Rect) -> f32 {
        let t = self.physics.expand_t.value.clamp(0.0, 1.0);
        match self.island_shape {
            IslandShape::Pill => {
                let r_collapsed = rect.height() * 0.5;
                let r_expanded = 30.0;
                r_collapsed + (r_expanded - r_collapsed) * t
            }
            IslandShape::Notch => 18.0 + 10.0 * t,
            IslandShape::Win11 => 12.0 + 4.0 * t,
        }
    }

    fn sync_win32_clip_region(
        &mut self,
        ctx: &egui::Context,
        rect: Rect,
        radius: f32,
        flat_top: bool,
    ) {
        let ppp = ctx.pixels_per_point().max(0.1);
        let l = (rect.left() * ppp).round() as i32;
        let t = (rect.top() * ppp).round() as i32;
        let r = (rect.right() * ppp).round() as i32;
        let b = (rect.bottom() * ppp).round() as i32;
        let rad = (radius * ppp).round() as i32;
        let key = (l, t, r, b, rad, flat_top);
        #[cfg(windows)]
        if key != self.last_rgn_key
            && apply_window_round_region(self.hwnd, l, t, r, b, rad, flat_top)
        {
            self.last_rgn_key = key;
        }
    }

    fn target_dimensions(&self) -> (f32, f32) {
        let has_toast = self
            .toast_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);
        if self.expanded {
            let (w, h) = match self.active_tab {
                0 => (504.0, 214.0), // Live XP & Meta rápida
                1 => (510.0, 368.0), // Previsões & Cronograma
                2 => (
                    504.0,
                    if self.sync_error.is_some() {
                        366.0
                    } else {
                        338.0
                    },
                ), // Conectar Servidor MEE6
                4 => (504.0, 348.0),
                _ => (504.0, 394.0), // Aparência & Sistema
            };
            (
                w,
                h + if self.available_update.is_some() {
                    31.0
                } else {
                    0.0
                },
            )
        } else if has_toast {
            (324.0, 40.0)
        } else {
            (284.0, 38.0)
        }
    }

    fn update_hover(&mut self, ctx: &egui::Context, island_rect: Rect) {
        let ppp = ctx.pixels_per_point().max(0.1);
        let origin = ctx
            .input(|i| i.viewport().outer_rect.map(|r| r.min))
            .or(self.window_outer_pos)
            .unwrap_or(Pos2::ZERO);

        let cursor_local = get_cursor_pos_px()
            .map(|(cx, cy)| Pos2::new(cx as f32 / ppp - origin.x, cy as f32 / ppp - origin.y));

        let margin = if self.expanded { 14.0 } else { 6.0 };
        let hit_rect = island_rect.expand(margin);
        let hovered = cursor_local.map(|p| hit_rect.contains(p)).unwrap_or(false);
        let has_focus = ctx.memory(|m| m.focused().is_some());

        let now = Instant::now();
        if hovered {
            self.leave_since = None;
            if !self.expanded
                && self
                    .reminder
                    .timer_rect(island_rect)
                    .is_some_and(|r| cursor_local.is_some_and(|p| r.contains(p)))
            {
                self.hover_since = None;
                return;
            }
            if self.hover_expand && !self.expanded {
                let since = *self.hover_since.get_or_insert(now);
                let delay = StdDuration::from_millis(90).saturating_sub(since.elapsed());
                if delay.is_zero() {
                    self.expanded = true;
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(delay);
                }
            }
        } else {
            self.hover_since = None;
            if self.expanded && self.hover_expand && !has_focus {
                let since = *self.leave_since.get_or_insert(now);
                let delay = StdDuration::from_millis(360).saturating_sub(since.elapsed());
                if delay.is_zero() {
                    self.expanded = false;
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(delay);
                }
            } else {
                self.leave_since = None;
            }
        }
    }

    fn paint_island_chrome(
        &self,
        ui: &mut Ui,
        rect: Rect,
        pal: IslandPalette,
        plan: &XPPlan,
        alert_active: bool,
    ) -> Option<usize> {
        let painter = ui.painter();
        let t = self.physics.expand_t.value.clamp(0.0, 1.0);
        let rad = self.island_corner_radius(rect).round() as u8;
        let is_regression = plan.mode == PlanMode::Regression;

        let rounding = match self.island_shape {
            IslandShape::Notch if self.island_position != IslandPosition::BottomCenter => {
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: rad,
                    se: rad,
                }
            }
            _ => CornerRadius::same(rad),
        };

        let accent = if alert_active {
            pal.green
        } else if is_regression {
            pal.red
        } else {
            pal.accent
        };

        let border_col = if self.reminder.warning() || self.reminder == Reminder::Waiting {
            self.timer_color(pal, ui.input(|i| i.time))
        } else if alert_active {
            Color32::from_rgba_unmultiplied(pal.green.r(), pal.green.g(), pal.green.b(), 200)
        } else {
            pal.border
        };
        paint_shell(painter, rect, rounding, pal.bg, border_col);

        let mut clicked_tab = None;
        if t > 0.55 {
            let dot_x = rect.right() - 10.0;
            let mid_y = rect.center().y;
            let spacing = 12.0;
            let start_y = mid_y - ((NUM_TABS - 1) as f32 * spacing) * 0.5;
            for i in 0..NUM_TABS {
                let y = start_y + i as f32 * spacing;
                let active = i == self.active_tab;
                let dot_rect = Rect::from_center_size(Pos2::new(dot_x, y), Vec2::splat(11.0));
                if ui
                    .interact(dot_rect, ui.id().with(("page_dot", i)), Sense::click())
                    .clicked()
                {
                    clicked_tab = Some(i);
                }
                let r = if active { 2.9 } else { 1.9 };
                let col = if active {
                    Color32::from_rgba_unmultiplied(
                        pal.fg.r(),
                        pal.fg.g(),
                        pal.fg.b(),
                        (235.0 * t) as u8,
                    )
                } else {
                    Color32::from_rgba_unmultiplied(
                        pal.sec.r(),
                        pal.sec.g(),
                        pal.sec.b(),
                        (120.0 * t) as u8,
                    )
                };
                painter.circle_filled(Pos2::new(dot_x, y), r, col);
            }
        }
        clicked_tab
    }

    fn paint_spectrum(&self, painter: &egui::Painter, rect: Rect, color: Color32, active: bool) {
        // The idle spectrum is static. Animated spectrum frames are useful only while
        // there is active sync/audio-like activity, and avoiding them saves a repaint loop.
        let elapsed = if active {
            self.start_time.elapsed().as_secs_f32()
        } else {
            0.0
        };
        match self.spectrum_style {
            SpectrumStyle::Bars => {
                let bars = 5usize;
                let bar_w = 2.6;
                let gap = 2.4;
                let total_w = bars as f32 * bar_w + (bars - 1) as f32 * gap;
                let x0 = rect.center().x - total_w * 0.5;
                let cy = rect.center().y;
                for i in 0..bars {
                    let phase = elapsed * if active { 4.6 } else { 1.4 } + i as f32 * 0.95;
                    let amp = if active {
                        0.32 + 0.68 * ((phase.sin() * 0.5 + 0.5) * (phase * 0.63 + 1.1).cos().abs())
                    } else {
                        0.22 + 0.16 * (phase.sin() * 0.5 + 0.5)
                    };
                    let bh = (rect.height() * amp).max(3.5);
                    let brect = Rect::from_min_size(
                        Pos2::new(x0 + i as f32 * (bar_w + gap), cy - bh * 0.5),
                        Vec2::new(bar_w, bh),
                    );
                    painter.rect_filled(brect, CornerRadius::from(bar_w * 0.5), color);
                }
            }
            SpectrumStyle::PulseOrb => {
                let c = rect.center();
                let pulse = (elapsed * if active { 3.6 } else { 1.4 }).sin() * 0.5 + 0.5;
                let r_outer = rect.height() * (0.34 + 0.14 * pulse);
                painter.circle_filled(
                    c,
                    r_outer,
                    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 55),
                );
                painter.circle_filled(c, rect.height() * 0.24, color);
            }
            SpectrumStyle::Plasma => {
                let steps = 12;
                let cy = rect.center().y;
                let mut pts = Vec::with_capacity(steps);
                for i in 0..steps {
                    let u = i as f32 / (steps - 1) as f32;
                    let x = rect.left() + u * rect.width();
                    let amp = if active {
                        rect.height() * 0.34
                    } else {
                        rect.height() * 0.12
                    };
                    let y = cy + (u * 8.5 + elapsed * if active { 5.2 } else { 2.0 }).sin() * amp;
                    pts.push(Pos2::new(x, y));
                }
                painter.add(egui::Shape::line(pts, Stroke::new(2.0_f32, color)));
            }
        }
    }

    fn paint_avatar(
        &self,
        painter: &egui::Painter,
        center: Pos2,
        radius: f32,
        pal: IslandPalette,
        accent: Color32,
    ) {
        let rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
        if let Some(tex) = &self.avatar_tex {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            painter.circle_stroke(
                center,
                radius,
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 55)),
            );
        } else {
            painter.circle_filled(
                center,
                radius,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 42),
            );
            painter.circle_stroke(center, radius, Stroke::new(1.3_f32, accent));
            let initial = self
                .username
                .chars()
                .next()
                .unwrap_or('M')
                .to_ascii_uppercase()
                .to_string();
            painter.text(
                center,
                Align2::CENTER_CENTER,
                initial,
                FontId::proportional(radius * 0.95),
                pal.fg,
            );
        }
    }

    /// Pílula colapsada: Avatar Discord + Nv. X | XP atual no nível (ou timer) + Espectro + Status online
    fn ui_collapsed_pill(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        pal: IslandPalette,
        plan: &XPPlan,
        alert_active: bool,
    ) {
        let painter = ui.painter();
        let accent = if alert_active {
            pal.green
        } else if plan.mode == PlanMode::Regression {
            pal.red
        } else {
            pal.accent
        };

        let toast_active = self
            .toast_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false);

        let timer = self.reminder.timer_rect(rect);
        let pill = ui
            .interact(rect, ui.id().with("pill_click"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Grab);
        self.begin_drag(&pill, rect);
        let over_timer = timer
            .is_some_and(|r| ui.input(|i| i.pointer.hover_pos().is_some_and(|p| r.contains(p))));
        if over_timer {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if pill.clicked() && over_timer {
            self.click_reminder();
        } else if pill.clicked() {
            self.expanded = true;
            self.physics.trigger_nudge(45.0);
        }

        if toast_active && timer.is_none() {
            if let Some(msg) = &self.toast_text {
                painter.circle_filled(Pos2::new(rect.left() + 18.0, rect.center().y), 4.2, accent);
                painter.text(
                    Pos2::new(rect.left() + 30.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    msg,
                    FontId::proportional(11.8),
                    pal.fg,
                );
                return;
            }
        }

        let av_c = Pos2::new(rect.left() + 19.0, rect.center().y);
        self.paint_avatar(painter, av_c, 11.5, pal, accent);

        painter.text(
            Pos2::new(rect.left() + 36.0, rect.center().y),
            Align2::LEFT_CENTER,
            format!("Nv. {}", plan.current_level),
            FontId::proportional(12.2),
            pal.fg,
        );

        let div_x = rect.left() + 88.0;
        painter.line_segment(
            [
                Pos2::new(div_x, rect.center().y - 8.0),
                Pos2::new(div_x, rect.center().y + 8.0),
            ],
            Stroke::new(1.0_f32, pal.border),
        );

        if let Some(button) = timer {
            let color = self.timer_color(pal, ui.input(|i| i.time));
            let bright = self.reminder.warning() || self.reminder == Reminder::Waiting;
            painter.rect_filled(
                button,
                13.0,
                if bright {
                    color
                } else {
                    color.linear_multiply(if over_timer { 0.4 } else { 0.22 })
                },
            );
            painter.text(
                button.center(),
                Align2::CENTER_CENTER,
                self.reminder.label(self.confirm_message),
                FontId::proportional(11.8),
                if bright { Color32::BLACK } else { pal.fg },
            );
        } else {
            let mid_text = if self.is_connected() {
                format!(
                    "{} / {}",
                    compact_xp(self.current_xp),
                    compact_xp(xp_for_level(self.current_level))
                )
            } else {
                "Conectar MEE6".to_string()
            };
            painter.text(
                Pos2::new(div_x + 10.0, rect.center().y),
                Align2::LEFT_CENTER,
                mid_text,
                FontId::monospace(11.8),
                pal.sec,
            );
        }

        let spec_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 50.0, rect.center().y - 9.0),
            Vec2::new(24.0, 18.0),
        );
        self.paint_spectrum(
            painter,
            spec_rect,
            accent,
            self.reminder.running() || self.sync_rx.is_some() || alert_active,
        );

        if self.available_update.is_some() {
            let c = Pos2::new(rect.right() - 15.0, rect.center().y);
            painter.circle_filled(c, 8.0, pal.accent);
            let ink = Stroke::new(1.5, if pal.is_light { Color32::WHITE } else { pal.bg });
            painter.line_segment([c - Vec2::Y * 4.0, c + Vec2::Y * 3.0], ink);
            painter.add(egui::Shape::line(
                vec![
                    c + Vec2::new(-3.5, 0.0),
                    c + Vec2::new(0.0, 3.5),
                    c + Vec2::new(3.5, 0.0),
                ],
                ink,
            ));
            return;
        }
        let dot_col = if self.is_connected() || alert_active {
            pal.green
        } else {
            pal.orange
        };
        painter.circle_filled(
            Pos2::new(rect.right() - 15.0, rect.center().y),
            3.6,
            dot_col,
        );
    }

    fn ui_expanded_island(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        rect: Rect,
        pal: IslandPalette,
        plan: &XPPlan,
        alert_active: bool,
    ) {
        let inner = rect.shrink2(Vec2::new(16.0, 12.0));
        let content_rect =
            Rect::from_min_max(inner.min, Pos2::new(inner.max.x - 12.0, inner.max.y));

        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(content_rect));
        child_ui.set_clip_rect(content_rect);

        let fade = ((self.physics.expand_t.value - 0.35) / 0.55).clamp(0.0, 1.0);
        child_ui.set_opacity(fade);

        // Navegação e controles da ilha
        child_ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let tabs = ["Ao vivo", "Previsões", "Servidor", "Ajustes", "Progresso"];
            for (idx, label) in tabs.iter().enumerate() {
                let active = self.active_tab == idx;
                let weight = ctx.animate_bool_with_time(ui.id().with(("tab", idx)), active, 0.16);
                let fill = pal.accent.linear_multiply(0.19 * weight);
                let stroke = Stroke::NONE;
                let btn =
                    egui::Button::new(RichText::new(*label).size(11.0).strong().color(if active {
                        pal.fg
                    } else {
                        pal.sec
                    }))
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(10))
                    .min_size(Vec2::new(0.0, 22.0));
                if ui.add(btn).clicked() {
                    self.active_tab = idx;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let close_btn = egui::Button::new(RichText::new("×").size(10.5).color(pal.sec))
                    .fill(pal.card)
                    .corner_radius(CornerRadius::same(9))
                    .min_size(Vec2::new(20.0, 20.0));
                if ui.add(close_btn).on_hover_text("Fechar").clicked() {
                    self.flush_config_if_needed(true);
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }

                let min_btn = egui::Button::new(RichText::new("—").size(10.5).color(pal.sec))
                    .fill(pal.card)
                    .corner_radius(CornerRadius::same(9))
                    .min_size(Vec2::new(20.0, 20.0));
                if ui.add(min_btn).on_hover_text("Recolher").clicked() {
                    self.expanded = false;
                    self.mark_config_dirty();
                }

                let expand_big =
                    egui::Button::new(RichText::new("↗").size(11.5).strong().color(pal.accent))
                        .fill(Color32::from_rgba_unmultiplied(
                            pal.accent.r(),
                            pal.accent.g(),
                            pal.accent.b(),
                            30,
                        ))
                        .corner_radius(CornerRadius::same(9))
                        .min_size(Vec2::new(22.0, 20.0));
                if ui
                    .add(expand_big)
                    .on_hover_text("Abrir interface maior")
                    .clicked()
                {
                    self.enter_studio_mode(ctx);
                }

                let grip = ui.available_rect_before_wrap();
                let drag = ui
                    .interact(grip, ui.id().with("move_island"), Sense::drag())
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .on_hover_text("Arraste para mover a ilha");
                let c = grip.center();
                ui.painter().rect_filled(
                    Rect::from_center_size(c, Vec2::new(30.0, 3.0)),
                    1.5,
                    pal.sec
                        .linear_multiply(if drag.hovered() { 0.95 } else { 0.4 }),
                );
                self.begin_drag(&drag, rect);
            });
        });

        child_ui.add_space(7.0);
        child_ui.separator();
        child_ui.add_space(6.0);
        self.update_banner(&mut child_ui, pal);
        let distance = (self.physics.tab_pos.value - self.active_tab as f32)
            .abs()
            .min(1.0);
        child_ui.set_opacity(fade * (1.0 - 0.75 * distance));

        match self.active_tab {
            0 => self.tab_live_xp(&mut child_ui, pal, plan, alert_active),
            1 => self.tab_forecasts(&mut child_ui, pal, plan),
            2 => self.tab_connect_server(&mut child_ui, pal),
            4 => self.tab_progress(&mut child_ui, pal, plan),
            _ => {
                // Keep the header fixed. The full panel already has its own scroll area.
                egui::ScrollArea::vertical()
                    .id_salt("island_settings")
                    .min_scrolled_height(0.0)
                    .auto_shrink([false, true])
                    .show(&mut child_ui, |ui| {
                        self.tab_settings(ui, pal);
                        ui.add_space(8.0);
                    });
            }
        }
    }

    /// Dashboard 0 — XP Ao Vivo do Servidor + Seletor de Nível Alvo + Barra de Progresso + Previsão Rápida
    fn tab_live_xp(&mut self, ui: &mut Ui, pal: IslandPalette, plan: &XPPlan, alert_active: bool) {
        let is_regression = plan.mode == PlanMode::Regression;
        let accent = if alert_active {
            pal.green
        } else if is_regression {
            pal.red
        } else {
            pal.accent
        };

        // Topo: Avatar Discord + Nome + Badge Servidor/Rank + Botão Sync
        ui.horizontal(|ui| {
            let (av_rect, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
            self.paint_avatar(ui.painter(), av_rect.center(), 25.0, pal, accent);

            ui.add_space(6.0);
            let profile_width = (ui.available_width() - 62.0).max(120.0);
            ui.vertical(|ui| {
                ui.set_width(profile_width);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    ui.scope(|ui| {
                        ui.set_max_width(profile_width * 0.5);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&plan.username)
                                    .size(15.5)
                                    .strong()
                                    .color(pal.fg),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&plan.username);
                    });
                    if self.waiting_for_mee6() {
                        if ui
                            .button(
                                RichText::new("Dados salvos · em espera")
                                    .size(10.0)
                                    .color(pal.orange),
                            )
                            .clicked()
                        {
                            self.active_tab = 2;
                        }
                    } else if let (Some(g), Some(r)) =
                        (&self.connected_guild_name, self.connected_rank)
                    {
                        egui::Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(
                                pal.green.r(),
                                pal.green.g(),
                                pal.green.b(),
                                28,
                            ))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("#{r}  ·  {g}"))
                                        .size(10.0)
                                        .strong()
                                        .color(pal.green),
                                );
                            });
                    } else {
                        let conn_pill = egui::Button::new(
                            RichText::new("Conectar servidor")
                                .size(10.0)
                                .strong()
                                .color(pal.orange),
                        )
                        .fill(Color32::from_rgba_unmultiplied(
                            pal.orange.r(),
                            pal.orange.g(),
                            pal.orange.b(),
                            28,
                        ))
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(conn_pill).clicked() {
                            self.active_tab = 2;
                        }
                    }
                });

                // Linha interativa: Nível Atual → Nível Alvo ajustável em 1 clique!
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Nível {}   ·   Meta", plan.current_level))
                            .size(11.5)
                            .color(pal.sec),
                    );
                    if ui.small_button("−").clicked() && self.target_level > 1 {
                        self.target_level -= 1;
                        self.mark_config_dirty();
                    }
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.target_level)
                                .prefix("Nv. ")
                                .range(0..=999),
                        )
                        .changed()
                    {
                        self.mark_config_dirty();
                    }
                    if ui.small_button("+").clicked() && self.target_level < 999 {
                        self.target_level += 1;
                        self.mark_config_dirty();
                    }
                });

                let lvl_max = xp_for_level(self.current_level);
                ui.label(
                    RichText::new(format!(
                        "No nível: {} / {} XP  •  Faltam {} XP p/ meta",
                        format_xp_number(self.current_xp),
                        format_xp_number(lvl_max),
                        format_xp_number(plan.abs_xp_difference)
                    ))
                    .size(10.5)
                    .color(pal.sec),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.vertical_centered(|ui| {
                    let (area, button) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                    let center = area.center();
                    let hover = ui
                        .ctx()
                        .animate_bool_with_time(button.id, button.hovered(), 0.14);
                    let painter = ui.painter();
                    painter.circle_filled(center, 14.0, pal.card_alt);
                    painter.circle_filled(center, 14.0, pal.accent.linear_multiply(0.22 * hover));
                    let angle = if self.sync_rx.is_some() && !self.waiting_for_mee6() {
                        ui.input(|i| i.time as f32) * 5.0
                    } else {
                        hover * 0.4
                    };
                    let end = angle - 0.4;
                    let color = if self.sync_rx.is_some() || button.hovered() {
                        pal.accent
                    } else {
                        pal.fg
                    };
                    let stroke = Stroke::new(1.6, color);
                    let points = (0..=32)
                        .map(|i| center + Vec2::angled(end - 5.0 + i as f32 * 5.0 / 32.0) * 6.0)
                        .collect();
                    painter.add(egui::Shape::line(points, stroke));
                    let tip = center + Vec2::angled(end) * 6.0;
                    painter.add(egui::Shape::line(
                        vec![
                            tip - Vec2::angled(angle + 0.15) * 3.8,
                            tip,
                            tip + Vec2::angled(angle - 1.1) * 3.8,
                        ],
                        stroke,
                    ));
                    if button.on_hover_text("Atualizar XP do MEE6 agora").clicked() {
                        self.start_discord_sync(true);
                    }
                    if let Some(ts) = &self.last_sync_clock {
                        ui.label(RichText::new(ts).size(9.0).color(pal.sec));
                    }
                });
            });
        });

        ui.add_space(8.0);

        // Barra de progresso estilo Apple Scrubber
        let prog = ui.ctx().animate_value_with_time(
            ui.id().with("xp_progress"),
            (plan.progress_ratio as f32).clamp(0.0, 1.0),
            0.32,
        );
        let (bar_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
        let cy = bar_rect.center().y;
        let track = Rect::from_min_max(
            Pos2::new(bar_rect.left(), cy - 3.0),
            Pos2::new(bar_rect.right(), cy + 3.0),
        );
        ui.painter()
            .rect_filled(track, CornerRadius::same(3), pal.card_alt);
        let fill_w = track.width() * prog;
        let fill_r = Rect::from_min_size(track.min, Vec2::new(fill_w, 6.0));
        ui.painter()
            .rect_filled(fill_r, CornerRadius::same(3), accent);

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} / {} XP ({:.1}%)",
                    format_xp_number(plan.current_total_xp),
                    format_xp_number(plan.target_total_xp),
                    plan.progress_percent
                ))
                .size(10.5)
                .color(pal.sec),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(ms) = &plan.next_milestone {
                    ui.label(
                        RichText::new(format!("★ Cargo: {} (Nv. {})", ms.name, ms.level))
                            .size(10.5)
                            .color(pal.orange),
                    );
                }
            });
        });

        ui.add_space(6.0);

        // Rodapé funcional: Previsão rápida + Lembrete opcional
        ui.horizontal(|ui| {
            egui::Frame::NONE
                .fill(pal.card_alt)
                .corner_radius(CornerRadius::same(11))
                .inner_margin(egui::Margin::symmetric(9, 5))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{}  ·  {} msgs a 20 XP",
                            plan.medium.total_time_str, plan.medium.total_messages
                        ))
                        .size(11.5)
                        .strong()
                        .color(pal.fg),
                    );
                });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.reminder != Reminder::Idle {
                    let cancel =
                        egui::Button::new(RichText::new("Cancelar").size(12.0).color(pal.red))
                            .fill(pal.card_alt)
                            .corner_radius(11.0)
                            .min_size(Vec2::new(62.0, 28.0));
                    if ui
                        .add(cancel)
                        .on_hover_text("Parar e zerar o cronômetro")
                        .clicked()
                    {
                        self.cancel_reminder();
                    }
                }

                let bright = self.reminder.warning() || self.reminder == Reminder::Waiting;
                let color = self.timer_color(pal, ui.input(|i| i.time));
                let t_btn = egui::Button::new(
                    RichText::new(self.reminder.label(self.confirm_message))
                        .size(11.5)
                        .strong()
                        .color(if bright { Color32::BLACK } else { pal.fg }),
                )
                .fill(if bright {
                    color
                } else {
                    color.linear_multiply(0.24)
                })
                .corner_radius(11.0)
                .min_size(Vec2::new(72.0, 28.0));
                let hint = match self.reminder {
                    Reminder::Running(_) => "Pausar contagem",
                    Reminder::Paused(_) => "Retomar contagem",
                    _ if self.confirm_message => {
                        "Clique após enviar a mensagem para iniciar 60 segundos"
                    }
                    _ => "Iniciar lembrete automático a cada 70 segundos",
                };
                if ui.add(t_btn).on_hover_text(hint).clicked() {
                    self.click_reminder();
                }
            });
        });
    }

    /// Dashboard 1 — Previsões detalhadas (25 / 20 / 15 XP/msg) + Cronograma + Cargos do Servidor
    fn tab_forecasts(&mut self, ui: &mut Ui, pal: IslandPalette, plan: &XPPlan) {
        ui.spacing_mut().item_spacing = Vec2::new(7.0, 8.0);
        ui.spacing_mut().interact_size.y = 27.0;
        ui.style_mut().override_font_id = Some(FontId::proportional(14.0));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Meta").size(15.0).strong());
            if ui
                .add(
                    egui::DragValue::new(&mut self.target_level)
                        .prefix("Nv. ")
                        .range(0..=999),
                )
                .changed()
            {
                self.mark_config_dirty();
            }
            let xp = if plan.mode == PlanMode::Reached {
                "Meta atingida".into()
            } else {
                format!("{} XP", format_xp_number(plan.abs_xp_difference))
            };
            ui.add_sized(
                [if self.studio_mode { 86.0 } else { 110.0 }, 27.0],
                egui::Label::new(RichText::new(&xp).size(13.0).color(pal.sec)).truncate(),
            )
            .on_hover_text(format!("Diferença até a meta · {xp}"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let valid = plan.mode == PlanMode::Reached
                    || self.schedule_mode != ScheduleMode::TargetDate
                    || (plan.has_deadline && !plan.deadline_expired);
                let image = ui
                    .add_enabled(
                        valid,
                        egui::Button::new(RichText::new("Copiar imagem").size(12.5).color(pal.fg))
                            .fill(pal.accent.linear_multiply(0.32))
                            .corner_radius(8.0)
                            .min_size(Vec2::new(104.0, 31.0)),
                    )
                    .clicked();
                let text = ui
                    .add_enabled(
                        valid,
                        egui::Button::new(RichText::new("Copiar resumo").size(12.5))
                            .fill(pal.card_alt)
                            .corner_radius(8.0)
                            .min_size(Vec2::new(100.0, 31.0)),
                    )
                    .clicked();
                let short = ui
                    .add_enabled(
                        valid,
                        egui::Button::new(RichText::new("Curto").size(11.5))
                            .fill(pal.card_alt)
                            .corner_radius(8.0)
                            .min_size(Vec2::new(52.0, 31.0)),
                    )
                    .clicked();
                if image || text || short {
                    let result = if image {
                        forecast_image(plan, self.avatar.as_ref(), self.lang).and_then(|img| {
                            Clipboard::new()
                                .and_then(|mut cb| cb.set_image(img))
                                .map_err(|e| e.to_string())
                        })
                    } else {
                        let value = if short {
                            format!(
                                "{} → Nv. {} · {} XP · {} msgs restantes",
                                plan.username,
                                plan.target_level,
                                format_xp_number(plan.abs_xp_difference),
                                format_xp_number(plan.medium.total_messages)
                            )
                        } else {
                            build_discord_markdown(plan, self.lang)
                        };
                        Clipboard::new()
                            .and_then(|mut cb| cb.set_text(value))
                            .map_err(|e| e.to_string())
                    };
                    self.show_toast(
                        if result.is_err() {
                            "Falha ao copiar. Tente novamente."
                        } else if image {
                            "Imagem copiada! Cole com Ctrl+V."
                        } else {
                            "Resumo copiado! Cole com Ctrl+V."
                        },
                        30.0,
                    );
                }
            });
        });
        ui.columns(3, |cols| {
            for (col, (mode, label)) in cols.iter_mut().zip([
                (ScheduleMode::Free, "Tempo total"),
                (ScheduleMode::DailyHours, "Horas por dia"),
                (ScheduleMode::TargetDate, "Data limite"),
            ]) {
                let active = self.schedule_mode == mode;
                let button = egui::Button::new(RichText::new(label).size(14.0).color(if active {
                    pal.fg
                } else {
                    pal.sec
                }))
                .fill(if active {
                    pal.accent.linear_multiply(0.26)
                } else {
                    pal.card_alt
                })
                .stroke(if active {
                    Stroke::new(1.0_f32, pal.accent)
                } else {
                    Stroke::NONE
                })
                .corner_radius(10.0);
                if col
                    .add_sized([col.available_width(), 33.0], button)
                    .clicked()
                    && !active
                {
                    self.schedule_mode = mode;
                    self.mark_config_dirty();
                }
            }
        });
        match self.schedule_mode {
            ScheduleMode::Free => {
                ui.label(
                    RichText::new("Estimativa com 1 mensagem válida por minuto")
                        .size(13.0)
                        .color(pal.sec),
                );
            }
            ScheduleMode::DailyHours => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Por dia").size(13.0));
                    if ui
                        .add(
                            egui::Slider::new(&mut self.daily_hours, 0.25..=16.0)
                                .step_by(0.25)
                                .suffix(" h"),
                        )
                        .changed()
                    {
                        self.mark_config_dirty();
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(&plan.subtitle_text)
                                .size(12.0)
                                .color(pal.green),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&plan.subtitle_text);
                });
            }
            ScheduleMode::TargetDate => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = if self.studio_mode { 4.0 } else { 7.0 };
                    ui.spacing_mut().interact_size.x = if self.studio_mode { 40.0 } else { 47.0 };
                    ui.label(RichText::new("Chegar até").size(13.0));
                    if ui
                        .add(egui::DragValue::new(&mut self.deadline_day).range(1..=31))
                        .changed()
                    {
                        self.mark_config_dirty();
                    }
                    ui.label("/");
                    if ui
                        .add(egui::DragValue::new(&mut self.deadline_month).range(1..=12))
                        .changed()
                    {
                        self.mark_config_dirty();
                    }
                    ui.label("/");
                    if ui
                        .add(egui::DragValue::new(&mut self.deadline_year).range(2024..=2035))
                        .changed()
                    {
                        self.mark_config_dirty();
                    }
                    ui.label("às");
                    if ui
                        .add(egui::DragValue::new(&mut self.deadline_hour).range(0..=23))
                        .changed()
                    {
                        self.mark_config_dirty();
                    }
                    ui.label(":");
                    if ui
                        .add(egui::DragValue::new(&mut self.deadline_minute).range(0..=59))
                        .changed()
                    {
                        self.mark_config_dirty();
                    }
                });
                if plan.mode != PlanMode::Reached && (!plan.has_deadline || plan.deadline_expired) {
                    ui.colored_label(pal.orange, "Escolha uma data e hora válidas no futuro.");
                    return;
                }
            }
        }
        ui.spacing_mut().item_spacing.y = 5.0;
        let status = format!(
            "{:.1}% da meta · {} XP acumulados · Mensagens estimadas",
            plan.progress_percent,
            format_xp_number(plan.current_total_xp)
        );
        ui.add(egui::Label::new(RichText::new(&status).size(12.0).color(pal.sec)).truncate())
            .on_hover_text(
                "O XP é o total desde o nível zero. O app não conta mensagens no Discord.",
            );
        ui.columns(3, |cols| {
            for (col, (name, sc, color)) in cols.iter_mut().zip([
                ("Rápido", &plan.optimistic, pal.green),
                ("Médio", &plan.medium, pal.accent),
                ("Lento", &plan.conservative, pal.orange),
            ]) {
                let featured = sc.xp_per_msg == 20;
                let base = if self.studio_mode { pal.bg } else { pal.card };
                egui::Frame::NONE
                    .fill(if featured {
                        base.lerp_to_gamma(color, 0.10)
                    } else {
                        base
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if featured {
                            color.linear_multiply(0.65)
                        } else {
                            pal.border
                        },
                    ))
                    .corner_radius(14.0)
                    .inner_margin(9.0)
                    .show(col, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(format!("{name} · {} XP", sc.xp_per_msg))
                                    .size(13.5)
                                    .strong()
                                    .color(color),
                            );
                            let value = match self.schedule_mode {
                                _ if plan.mode == PlanMode::Reached => "Concluída".to_owned(),
                                ScheduleMode::DailyHours => {
                                    let days = (sc.total_minutes as f64
                                        / (self.daily_hours.clamp(0.25, 24.0) as f64 * 60.0))
                                        .ceil()
                                        as u64;
                                    if days == 1 {
                                        "1 dia".to_owned()
                                    } else {
                                        format!("{days} dias")
                                    }
                                }
                                _ => sc
                                    .daily_time_str
                                    .clone()
                                    .unwrap_or_else(|| sc.total_time_str.clone()),
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&value)
                                        .size(if value.chars().count() > 10 {
                                            18.0
                                        } else {
                                            23.0
                                        })
                                        .strong()
                                        .color(pal.fg),
                                )
                                .truncate(),
                            )
                            .on_hover_text(value);
                            let (track, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 6.0),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(track, 3.0, pal.border);
                            let width = plan.bar_width(track.width());
                            if width > 0.0 {
                                ui.painter().rect_filled(
                                    Rect::from_min_size(
                                        track.min,
                                        Vec2::new(width, track.height()),
                                    ),
                                    3.0,
                                    color,
                                );
                            }
                            for line in [
                                format!("≈ {} enviadas", format_xp_number(plan.estimated_sent(sc))),
                                format!("Faltam {} msgs", format_xp_number(sc.total_messages)),
                            ] {
                                ui.add(
                                    egui::Label::new(RichText::new(&line).size(12.0).color(pal.fg))
                                        .truncate(),
                                )
                                .on_hover_text(plan.message_summary(sc, Lang::Pt));
                            }
                        });
                    });
            }
        });
        if let Some(p) = self.progress.current() {
            ui.label(
                RichText::new(p.estimate(crate::progress::today(), plan.abs_xp_difference))
                    .size(12.0)
                    .color(pal.sec),
            );
        }
        if self.toast_until.is_some_and(|until| Instant::now() < until) {
            ui.add(
                egui::Label::new(
                    RichText::new(self.toast_text.as_deref().unwrap_or_default()).size(13.0),
                )
                .truncate(),
            );
        } else if let Some(ms) = &plan.next_milestone {
            let detail = format!(
                "Próximo cargo · {} (Nv. {}) · {} XP restantes · {}",
                ms.name,
                ms.level,
                format_xp_number(ms.xp_remaining),
                format_minutes(ms.xp_remaining as f64 / 20.0, false)
            );
            ui.add(
                egui::Label::new(RichText::new(&detail).size(13.0).color(pal.orange)).truncate(),
            )
            .on_hover_text(detail);
        } else {
            let note = match self.schedule_mode {
                ScheduleMode::TargetDate => format!(
                    "Ritmo médio · {} msgs por dia",
                    plan.medium
                        .total_messages
                        .div_ceil(u64::from(plan.days_remaining.max(1)))
                ),
                ScheduleMode::DailyHours => "A data estimada considera o ritmo médio.".to_owned(),
                ScheduleMode::Free => "O ritmo médio considera 20 XP por mensagem.".to_owned(),
            };
            ui.label(RichText::new(note).size(12.5).color(pal.sec));
        }
    }

    /// Dashboard 2 — Conexão Guiada e Super Fácil com o Servidor MEE6
    fn tab_connect_server(&mut self, ui: &mut Ui, pal: IslandPalette) {
        if self.studio_mode {
            ui.visuals_mut().extreme_bg_color = pal.bg;
        }
        ui.spacing_mut().item_spacing.y = 5.0;
        if !self.progress.profiles.is_empty() {
            let mut selected = None;
            ui.horizontal(|ui| {
                ui.label("Perfis salvos");
                let idx = self.progress.active.unwrap_or(usize::MAX);
                if ui.small_button("‹").clicked() {
                    selected = Some(if idx == 0 || idx == usize::MAX {
                        self.progress.profiles.len() - 1
                    } else {
                        idx - 1
                    });
                }
                if ui.small_button("›").clicked() {
                    selected = Some(idx.wrapping_add(1) % self.progress.profiles.len());
                }
                if ui.button("+ Novo").clicked() {
                    self.detach_profile();
                    self.discord_guild_id.clear();
                    self.target_level = IslandConfig::default().target_level;
                    self.rank_hint.clear();
                    self.mark_config_dirty();
                }
                let label = self
                    .progress
                    .current()
                    .map(|p| format!("{} · {}", p.name, p.username))
                    .unwrap_or_else(|| "Escolha com as setas".to_owned());
                ui.add(egui::Label::new(&label).truncate())
                    .on_hover_text(label);
            });
            if let Some(i) = selected {
                self.switch_profile(i);
            }
        }
        let connected = self.is_connected();
        let (status, color) = if self.waiting_for_mee6() {
            ("Em espera", pal.orange)
        } else if self.sync_rx.is_some() {
            ("Sincronizando...", pal.accent)
        } else if self.sync_error.is_some() {
            ("Busca interrompida", pal.orange)
        } else if connected {
            ("Conectado", pal.green)
        } else {
            ("Conectar ao MEE6", pal.fg)
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(status).size(13.0).strong().color(color));
            if let (Some(g), Some(rank)) = (&self.connected_guild_name, self.connected_rank) {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{g}  ·  #{rank}"))
                            .size(12.0)
                            .color(pal.fg),
                    )
                    .truncate(),
                );
            }
        });
        if let Some(error) = &self.sync_error {
            ui.label(RichText::new(error).size(11.0).color(pal.red));
        }
        if let Some(until) = self.retry_until.filter(|_| self.sync_rx.is_some()) {
            let seconds = until
                .saturating_duration_since(Instant::now())
                .as_secs_f32()
                .ceil() as u64;
            ui.label(
                RichText::new(format!(
                    "Pausa do MEE6 · nova tentativa em {} min {:02} s",
                    seconds / 60,
                    seconds % 60
                ))
                .size(11.5)
                .color(pal.sec),
            );
        } else if self.sync_rx.is_some() {
            ui.label(
                RichText::new(format!(
                    "Consultando a partir de #{}…",
                    format_xp_number(self.search_rank as u64)
                ))
                .size(11.5)
                .color(pal.sec),
            );
        } else if connected && self.sync_error.is_none() {
            ui.label(
                RichText::new(
                    "Para trocar de conta, informe o @usuário ou ID do Discord e sincronize.",
                )
                .size(11.0)
                .color(pal.sec),
            );
        } else if !connected {
            ui.label(
                RichText::new("Cole o link do ranking ou o ID do servidor e informe seu @usuário.")
                    .size(11.0)
                    .color(pal.sec),
            );
        }
        ui.add_space(2.0);
        let mut enter = false;
        let mut edited = false;
        for (title, hint, field) in [
            (
                "Servidor",
                "Link do ranking MEE6 ou ID do servidor",
                &mut self.discord_guild_id,
            ),
            (
                "Discord",
                "@usuário ou ID do Discord",
                &mut self.discord_user_query,
            ),
        ] {
            ui.horizontal(|ui| {
                let label = ui.add_sized(
                    [68.0, 29.0],
                    egui::Label::new(RichText::new(title).size(12.0).color(pal.fg)),
                );
                let width = (ui.available_width() - 68.0).max(60.0);
                let input = ui
                    .add_sized(
                        [width, 29.0],
                        egui::TextEdit::singleline(field)
                            .font(egui::FontId::proportional(12.0))
                            .margin(egui::Margin::symmetric(9, 6))
                            .vertical_align(egui::Align::Center)
                            .hint_text(hint),
                    )
                    .labelled_by(label.id);
                edited |= input.changed();
                enter |= input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui
                    .add_sized(
                        [56.0, 28.0],
                        egui::Button::new(RichText::new("Colar").size(11.5)).fill(pal.card_alt),
                    )
                    .clicked()
                {
                    if let Ok(text) = Clipboard::new().and_then(|mut cb| cb.get_text()) {
                        if !text.trim().is_empty() {
                            *field = text.trim().to_owned();
                            edited = true;
                        }
                    }
                }
            });
        }
        if edited {
            self.detach_profile();
            self.rank_hint.clear();
        }
        ui.horizontal(|ui| {
            let label = ui.add_sized(
                [68.0, 29.0],
                egui::Label::new(RichText::new("Posição").size(12.0)),
            );
            let input = ui
                .add_sized(
                    [ui.available_width(), 29.0],
                    egui::TextEdit::singleline(&mut self.rank_hint)
                        .font(FontId::proportional(12.0))
                        .margin(egui::Margin::symmetric(9, 6))
                        .hint_text("Opcional · posição do /rank para acelerar a busca"),
                )
                .labelled_by(label.id);
            edited |= input.changed();
            enter |= input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        });
        if edited {
            self.sync_rx = None;
            self.sync_error = None;
            self.mark_config_dirty();
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if ui
                .checkbox(
                    &mut self.auto_sync_discord,
                    RichText::new("Atualizar a cada minuto").size(12.0),
                )
                .changed()
            {
                self.mark_config_dirty();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let caption = if self.sync_rx.is_some() {
                    "Cancelar"
                } else if connected {
                    "Sincronizar"
                } else {
                    "Conectar"
                };
                let button = egui::Button::new(
                    RichText::new(caption)
                        .size(12.0)
                        .strong()
                        .color(if pal.is_light { Color32::WHITE } else { pal.bg }),
                )
                .fill(pal.accent)
                .corner_radius(9.0)
                .min_size(Vec2::new(124.0, 29.0));
                let clicked = ui.add(button).clicked();
                if clicked && self.sync_rx.is_some() {
                    self.sync_rx = None;
                    self.sync_error =
                        Some("Busca cancelada. Sincronize para tentar novamente.".into());
                } else if clicked || enter {
                    self.mark_config_dirty();
                    self.start_discord_sync(true);
                }
            });
        });
        ui.separator();
        if let Some(ts) = self.last_sync_clock.clone() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Última atualização às {ts}"))
                        .size(11.0)
                        .color(pal.sec),
                );
            });
        } else {
            ui.label(
                RichText::new("Sem posição, a busca percorre o ranking público e pode demorar.")
                    .size(11.0)
                    .color(pal.sec),
            );
        }
    }

    fn tab_progress(&mut self, ui: &mut Ui, pal: IslandPalette, plan: &XPPlan) {
        use crate::progress::today;
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        let Some(idx) = self.progress.active else {
            ui.heading("Seu progresso");
            ui.label("Sincronize um perfil na aba Servidor para começar a registrar XP.");
            if !self.studio_mode && ui.button("Abrir Servidor").clicked() {
                self.active_tab = 2;
            }
            return;
        };
        let day = today();
        let p = &mut self.progress.profiles[idx];
        let xp = p.days.get(&day).copied().unwrap_or(0);
        let mut changed = false;
        let profile = format!(
            "{} · {}{}",
            p.name,
            p.username,
            if self.connected_guild_name.is_none() {
                " · dados salvos"
            } else {
                ""
            }
        );
        ui.add(egui::Label::new(RichText::new(profile).size(12.0).color(pal.sec)).truncate());
        ui.horizontal(|ui| {
            ui.label(RichText::new("Meta diária").strong().size(15.0));
            changed |= ui
                .add(
                    egui::DragValue::new(&mut p.goal)
                        .range(1..=10_000_000)
                        .suffix(" XP")
                        .speed(10.0),
                )
                .changed();
            let status = if xp >= p.goal {
                "Meta atingida!".to_owned()
            } else {
                format!("Faltam {} XP", format_xp_number(p.goal - xp))
            };
            ui.colored_label(pal.green, status);
        });
        ui.add(
            egui::ProgressBar::new(xp as f32 / p.goal.max(1) as f32)
                .fill(pal.green)
                .desired_width(ui.available_width())
                .text(format!("{} XP hoje", format_xp_number(xp))),
        );
        let secs = p.session.map_or(0, |start| start.elapsed().as_secs());
        ui.label(
            RichText::new(format!(
                "Sessão · +{} XP   /   {:02}:{:02}:{:02} com o perfil aberto",
                format_xp_number(p.gained),
                secs / 3600,
                secs / 60 % 60,
                secs % 60
            ))
            .size(13.0)
            .color(pal.fg),
        );
        changed |= choices(
            ui,
            pal,
            "Histórico",
            &mut self.progress.month,
            [false, true],
            ["7 dias", "30 dias"],
        );
        let count = if self.progress.month { 30 } else { 7 };
        let start = day - count + 1;
        let peak = p
            .days
            .range(start..=day)
            .map(|(_, v)| *v)
            .max()
            .unwrap_or(0)
            .max(1);
        let (area, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 88.0), Sense::hover());
        ui.painter().rect_filled(area, 10.0, pal.card_alt);
        let width = (area.width() - 12.0) / count as f32;
        for i in 0..count {
            let date = start + i;
            let value = p.days.get(&date).copied();
            let x = area.left() + 6.0 + width * (i as f32 + 0.5);
            let h = 44.0 * value.unwrap_or(0) as f32 / peak as f32;
            let y = area.bottom() - 21.0;
            let bar = Rect::from_center_size(
                Pos2::new(x, y - h * 0.5),
                Vec2::new((width * 0.66).min(34.0), h.max(2.0)),
            );
            let color = if date == day {
                pal.green
            } else if value.is_some() {
                pal.accent
            } else {
                pal.border
            };
            ui.painter().rect_filled(bar, 3.0, color);
            let d = NaiveDate::from_num_days_from_ce_opt(date).unwrap();
            let label = value.map(format_xp_number).unwrap_or_else(|| "—".into());
            if count == 7 || i % 7 == 0 || date == day {
                ui.painter().text(
                    Pos2::new(x, y + 10.0),
                    Align2::CENTER_CENTER,
                    d.format("%d").to_string(),
                    FontId::proportional(10.5),
                    pal.sec,
                );
            }
            if count == 7 {
                ui.painter().text(
                    Pos2::new(x, y - h - 9.0),
                    Align2::CENTER_CENTER,
                    if label.len() > 7 {
                        compact_xp(value.unwrap_or(0))
                    } else {
                        label.clone()
                    },
                    FontId::proportional(11.0),
                    pal.fg,
                );
            }
            let slot = Rect::from_center_size(
                Pos2::new(x, area.center().y),
                Vec2::new(width, area.height()),
            );
            let detail = if value.is_some() {
                format!("{label} XP")
            } else {
                "Sem leitura".into()
            };
            ui.interact(slot, ui.id().with(date), Sense::hover())
                .on_hover_text(format!("{} · {detail}", d.format("%d/%m")));
        }
        ui.label(RichText::new(p.estimate(day,plan.abs_xp_difference)).size(12.5).color(pal.fg))
            .on_hover_text("Média dos últimos 7 dias anteriores, desde a primeira leitura. Dias sem registro contam como zero.");
        ui.label(
            RichText::new("XP registrado desde a primeira sincronização de cada dia.")
                .size(11.0)
                .color(pal.sec),
        );
        if changed {
            self.mark_config_dirty();
        }
    }

    fn detach_profile(&mut self) {
        if let Some(i) = self.progress.active.take() {
            let p = &mut self.progress.profiles[i];
            p.target = self.target_level;
            p.session = None;
            p.gained = 0;
        }
        self.sync_rx = None;
        self.sync_error = None;
        self.retry_until = None;
        self.avatar = None;
        self.avatar_tex = None;
        self.milestones.clear();
        self.current_level = 0;
        self.current_xp = 0;
        self.username.clear();
        self.connected_rank = None;
        self.connected_guild_name = None;
        self.last_sync_clock = None;
        self.cancel_reminder();
        self.level_until = None;
    }

    fn switch_profile(&mut self, idx: usize) {
        if self.progress.active == Some(idx) && self.is_connected() {
            return;
        }
        self.detach_profile();
        let p = &self.progress.profiles[idx];
        self.discord_guild_id = p.guild.clone();
        self.discord_user_query = p.user.clone();
        self.rank_hint = p.rank.to_string();
        self.target_level = p.target;
        self.username = p.username.clone();
        self.current_level = p.level;
        self.current_xp = p.xp;
        self.progress.active = Some(idx);
        self.mark_config_dirty();
        self.start_discord_sync(false);
    }

    fn game_and_scale(&mut self, ctx: &egui::Context) -> bool {
        let now = Instant::now();
        if self.applied_size != Some(self.progress.size) {
            let zoom = match self.progress.size {
                0 => 0.9,
                2 => 1.2,
                _ => 1.0,
            };
            if (ctx.zoom_factor() - zoom).abs() > 0.001 {
                ctx.set_zoom_factor(zoom);
                ctx.request_repaint();
                return true;
            }
            self.applied_size = Some(self.progress.size);
            if self.studio_mode {
                self.enter_studio_mode(ctx);
            } else {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(CANVAS_W, CANVAS_H)));
            }
            self.position_dirty = true;
        }
        if !self.progress.game || self.studio_mode {
            self.hidden_for_game = false;
        } else if now >= self.check_game {
            self.check_game = now + StdDuration::from_millis(700);
            self.hidden_for_game = fullscreen_active();
        }
        if self.hidden_for_game {
            self.sync_win32_clip_region(ctx, Rect::ZERO, 0.0, false);
            // Verificar novamente se o jogo saiu de tela cheia, mesmo sem entrada do mouse.
            ctx.request_repaint_after(self.check_game.saturating_duration_since(now));
        }
        self.hidden_for_game
    }

    fn schedule_repaint(&self, ctx: &egui::Context, animating: bool) {
        let ms = if animating || self.level_until.is_some() {
            16
        } else if self.reminder.warning() {
            50
        } else if self.reminder.running() {
            100
        } else if (self.sync_rx.is_some() && !self.waiting_for_mee6())
            || self.download_rx.is_some()
            || self.update_rx.is_some()
        {
            250
        } else if self.progress.game && !self.studio_mode {
            700
        } else {
            // Manter relógio, auto-sync e verificação de versões sem depender do mouse.
            1000
        };
        // O egui desconta predicted_dt do atraso e pode transformar 16 ms em zero.
        let predicted = ctx.input(|i| StdDuration::from_secs_f32(i.predicted_dt));
        ctx.request_repaint_after(StdDuration::from_millis(ms) + predicted);
    }

    fn restore_defaults(&mut self) {
        let defaults = IslandConfig::default();
        self.island_theme = defaults.island_theme;
        self.island_shape = defaults.island_shape;
        self.island_position = defaults.island_position;
        self.anim_style = defaults.anim_style;
        self.spectrum_style = defaults.spectrum_style;
        self.hover_expand = defaults.hover_expand;
        self.free_position = defaults.free_position;
        self.run_on_startup = defaults.run_on_startup;
        self.auto_sync_discord = defaults.auto_sync_discord;
        self.confirm_message = defaults.confirm_message;
        self.sound_enabled = defaults.sound_enabled;
        self.alert_sound = defaults.alert_sound;
        self.progress.size = defaults.progress.size;
        self.progress.game = defaults.progress.game;
        self.schedule_mode = ScheduleMode::from_u8(defaults.schedule_mode);
        self.daily_hours = defaults.daily_hours;
        self.target_level = defaults.target_level;
        self.failure_history.clear();
        self.mark_config_dirty();
        self.show_toast("Configurações restauradas", 30.0);
    }

    fn tab_settings(&mut self, ui: &mut Ui, pal: IslandPalette) {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
        ui.horizontal(|ui| {
            if ui
                .button(RichText::new("Restaurar padrões").size(11.5))
                .clicked()
            {
                self.restore_defaults();
            }
            ui.label(
                RichText::new("Preferências locais")
                    .size(11.0)
                    .color(pal.sec),
            );
        });
        if !self.failure_history.is_empty() {
            ui.collapsing("Histórico de falhas", |ui| {
                for item in self.failure_history.iter().rev().take(5) {
                    ui.label(RichText::new(item).size(10.5).color(pal.orange));
                }
            });
        }
        ui.horizontal(|ui| {
            ui.add_sized(
                [84.0, 26.0],
                egui::Label::new(RichText::new("Tema").size(12.0)),
            );
            for theme in IslandTheme::ALL {
                let colors = theme.palette();
                let (rect, response) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                let c = rect.center();
                ui.painter().circle_filled(c, 10.0, colors.bg);
                ui.painter().circle_filled(c, 5.5, colors.accent);
                let selected = self.island_theme == theme;
                ui.painter().circle_stroke(
                    c,
                    11.0,
                    Stroke::new(
                        if selected { 2.0 } else { 1.0 },
                        if selected {
                            pal.accent
                        } else if response.hovered() || response.has_focus() {
                            pal.fg
                        } else {
                            pal.border
                        },
                    ),
                );
                if response.on_hover_text(theme.label()).clicked() {
                    self.island_theme = theme;
                    self.mark_config_dirty();
                }
            }
            ui.label(
                RichText::new(self.island_theme.label())
                    .size(11.5)
                    .color(pal.sec),
            );
        });
        if choices(
            ui,
            pal,
            "Tamanho",
            &mut self.progress.size,
            [0, 1, 2],
            ["Compacto", "Médio", "Grande"],
        ) {
            self.mark_config_dirty();
        }
        if ui
            .checkbox(
                &mut self.progress.game,
                "Modo jogo · ocultar a ilha em tela cheia",
            )
            .changed()
        {
            self.mark_config_dirty();
        }
        let mut changed = choices(
            ui,
            pal,
            "Formato",
            &mut self.island_shape,
            IslandShape::ALL,
            ["Cápsula", "Recorte", "Windows"],
        );
        changed |= choices(
            ui,
            pal,
            "Animação",
            &mut self.anim_style,
            AnimStyle::ALL,
            ["Padrão", "Suave", "Elástica", "Rápida"],
        );
        changed |= choices(
            ui,
            pal,
            "Visualizador",
            &mut self.spectrum_style,
            SpectrumStyle::ALL,
            ["Barras", "Pulso", "Plasma"],
        );
        let mut position = self.free_position.is_none().then_some(self.island_position);
        if choices(
            ui,
            pal,
            "Posição",
            &mut position,
            IslandPosition::ALL.map(Some),
            ["Topo", "Esquerda", "Direita", "Embaixo"],
        ) {
            if let Some(pos) = position {
                self.free_position = None;
                self.island_position = pos;
                self.position_dirty = true;
                changed = true;
            }
        }
        let hint = if self.free_position.is_some() {
            "Posição livre ativa. Arraste a ilha ou escolha uma posição acima."
        } else {
            "Para mover livremente, arraste a cápsula ou a barra superior."
        };
        ui.label(RichText::new(hint).size(11.0).color(pal.sec));
        ui.separator();
        if choices(
            ui,
            pal,
            "Lembrete",
            &mut self.confirm_message,
            [false, true],
            ["Automático · 70 s", "Confirmado · 60 s"],
        ) {
            self.cancel_reminder();
            changed = true;
        }
        ui.horizontal(|ui| {
            ui.add_sized(
                [84.0, 24.0],
                egui::Label::new(RichText::new("Alerta").size(12.0)),
            );
            ui.visuals_mut().window_fill = pal.card;
            egui::ComboBox::from_id_salt("island_sound_cb")
                .width(145.0)
                .selected_text(RichText::new(self.alert_sound.label(self.lang)).size(11.5))
                .show_ui(ui, |ui| {
                    for sound in AlertSound::ALL {
                        if ui
                            .selectable_value(&mut self.alert_sound, sound, sound.label(self.lang))
                            .changed()
                        {
                            changed = true;
                            sound::play_alert_sound(sound);
                        }
                    }
                });
            if ui.button(RichText::new("Ouvir").size(11.0)).clicked() {
                sound::play_alert_sound(self.alert_sound);
            }
            ui.separator();
            for lang in Lang::ALL {
                changed |= ui
                    .selectable_value(&mut self.lang, lang, RichText::new(lang.code()).size(11.0))
                    .on_hover_text("Idioma")
                    .changed();
            }
        });
        ui.horizontal(|ui| {
            changed |= ui
                .checkbox(
                    &mut self.hover_expand,
                    RichText::new("Expandir ao passar o mouse").size(11.5),
                )
                .changed();
            ui.add_space(8.0);
            if ui
                .checkbox(
                    &mut self.run_on_startup,
                    RichText::new("Iniciar com o Windows").size(11.5),
                )
                .changed()
            {
                startup::set_run_on_startup(self.run_on_startup);
                changed = true;
            }
        });
        if changed {
            self.mark_config_dirty();
        }
    }

    /// Modo Interface Maior — tudo visível lado a lado, sempre no topo, 1 clique p/ voltar à Ilha
    fn ui_studio_mode(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        pal: IslandPalette,
        plan: &XPPlan,
        alert_active: bool,
    ) {
        let full = ui.max_rect();
        let rad = 20.0;
        self.sync_win32_clip_region(ctx, full, rad, false);

        paint_shell(
            ui.painter(),
            full,
            CornerRadius::from(rad),
            pal.bg,
            pal.border,
        );

        let inner = full.shrink(16.0);
        let mut root = ui.new_child(egui::UiBuilder::new().max_rect(inner));

        root.horizontal(|ui| {
            let accent = if plan.mode == PlanMode::Regression {
                pal.red
            } else {
                pal.accent
            };
            let (av_r, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
            self.paint_avatar(ui.painter(), av_r.center(), 13.0, pal, accent);
            ui.add_space(4.0);
            ui.label(
                RichText::new("MEE6 Dynamic Insland — Painel Completo")
                    .size(14.5)
                    .strong()
                    .color(pal.fg),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let close_b = egui::Button::new(RichText::new("×").size(12.0).color(pal.sec))
                    .fill(pal.card)
                    .corner_radius(CornerRadius::same(10))
                    .min_size(Vec2::new(28.0, 26.0));
                if ui.add(close_b).clicked() {
                    self.flush_config_if_needed(true);
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }

                let back_b = egui::Button::new(
                    RichText::new("Voltar para a ilha")
                        .size(12.0)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(pal.accent)
                .corner_radius(CornerRadius::same(12))
                .min_size(Vec2::new(0.0, 26.0));
                if ui.add(back_b).clicked() {
                    self.exit_studio_mode(ctx);
                }
            });
        });

        let drag_rect = Rect::from_min_size(inner.min, Vec2::new(inner.width() - 250.0, 30.0));
        if root
            .interact(drag_rect, root.id().with("studio_drag"), Sense::drag())
            .drag_started()
        {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        root.add_space(10.0);
        self.update_banner(&mut root, pal);

        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(&mut root, |root| {
                root.set_min_width(900.0);
                root.spacing_mut().item_spacing.x = 12.0;
                root.columns(2, |cols| {
                    let card = egui::Frame::NONE
                        .fill(pal.card)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(egui::Margin::same(12));
                    for col in cols.iter_mut() {
                        col.spacing_mut().item_spacing.x = 8.0;
                    }
                    card.show(&mut cols[0], |ui| {
                        ui.set_min_width(ui.available_width());
                        self.tab_connect_server(ui, pal);
                    });
                    cols[0].add_space(10.0);
                    card.show(&mut cols[0], |ui| {
                        ui.set_min_width(ui.available_width());
                        self.tab_settings(ui, pal);
                    });
                    card.show(&mut cols[1], |ui| {
                        ui.set_min_width(ui.available_width());
                        self.tab_live_xp(ui, pal, plan, alert_active);
                    });
                    cols[1].add_space(10.0);
                    card.show(&mut cols[1], |ui| {
                        ui.set_min_width(ui.available_width());
                        self.tab_forecasts(ui, pal, plan);
                    });
                    cols[1].add_space(10.0);
                    card.show(&mut cols[1], |ui| {
                        ui.set_min_width(ui.available_width());
                        self.tab_progress(ui, pal, plan);
                    });
                });
            });
    }
}

// SetWindowRgn defines the outer silhouette. Fill through that edge so egui
// only anti-aliases the inner curve, even on fractional DPI scales.
fn paint_shell(
    painter: &egui::Painter,
    rect: Rect,
    corners: CornerRadius,
    bg: Color32,
    edge: Color32,
) {
    let scale = painter.ctx().pixels_per_point();
    let width = (1.5 * scale).round().max(2.0) / scale;
    let inset = |r: u8| r.saturating_sub(width.round() as u8);
    let inner = CornerRadius {
        nw: inset(corners.nw),
        ne: inset(corners.ne),
        sw: inset(corners.sw),
        se: inset(corners.se),
    };
    painter.rect_filled(rect.expand(1.0 / scale), CornerRadius::ZERO, edge);
    painter.rect_filled(rect.shrink(width), inner, bg);
}

fn choices<T: Copy + PartialEq, const N: usize>(
    ui: &mut Ui,
    pal: IslandPalette,
    title: &str,
    current: &mut T,
    values: [T; N],
    labels: [&str; N],
) -> bool {
    ui.horizontal(|ui| {
        ui.add_sized(
            [84.0, 25.0],
            egui::Label::new(RichText::new(title).size(12.0)),
        );
        let width = ((ui.available_width() - (N - 1) as f32 * ui.spacing().item_spacing.x)
            / N as f32)
            .floor();
        let mut changed = false;
        for (value, label) in values.into_iter().zip(labels) {
            let active = value == *current;
            let button = egui::Button::new(RichText::new(label).size(11.5).color(if active {
                pal.fg
            } else {
                pal.sec
            }))
            .corner_radius(8.0)
            .stroke(if active {
                Stroke::new(1.0, pal.accent.linear_multiply(0.65))
            } else {
                Stroke::NONE
            })
            .fill(if active {
                pal.accent.linear_multiply(0.22)
            } else {
                pal.card_alt
            });
            if ui.add_sized([width.max(36.0), 25.0], button).clicked() && !active {
                *current = value;
                changed = true;
            }
        }
        changed
    })
    .inner
}

fn compact_xp(v: u64) -> String {
    if v >= 1_000_000 {
        format!("{:.2}M", v as f64 / 1_000_000.0)
    } else if v >= 1_000 {
        format!("{:.2}K", v as f64 / 1_000.0)
    } else {
        v.to_string()
    }
}

#[cfg(windows)]
fn fullscreen_active() -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn SHQueryUserNotificationState(state: *mut i32) -> i32;
    }
    let mut state = 0;
    // QUNS_BUSY (tela cheia) e QUNS_RUNNING_D3D_FULL_SCREEN.
    unsafe { SHQueryUserNotificationState(&mut state) == 0 && matches!(state, 2 | 3) }
}

#[cfg(not(windows))]
fn fullscreen_active() -> bool {
    false
}

impl Drop for DynamicIslandApp {
    fn drop(&mut self) {
        self.flush_config_if_needed(true);
    }
}

impl DynamicIslandApp {
    pub fn update(&mut self, root: &mut Ui) {
        let ctx = &root.ctx().clone();
        let now = Instant::now();
        let elapsed = now - self.last_frame;
        let dt = elapsed.as_secs_f32().clamp(0.001, 0.05);
        self.last_frame = now;

        if let Some(end) = self.level_until {
            let left = end.saturating_duration_since(now).as_secs_f32();
            if left <= 0.0 {
                self.level_until = None;
            } else if !self.hidden_for_game {
                let fade = (left * 3.0).min((4.0 - left) * 4.0).clamp(0.0, 1.0);
                let rect = if self.studio_mode {
                    ctx.content_rect()
                } else {
                    self.current_island_rect(self.physics.width.value, self.physics.height.value)
                };
                let center = rect.center_top() + Vec2::new(0.0, rect.height().min(40.0) * 0.5);
                let banner = Rect::from_center_size(center, Vec2::new(206.0, 28.0));
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    egui::Id::new("new_level"),
                ));
                let pal = self.island_theme.palette();
                painter.rect_filled(banner, 14.0, pal.green.linear_multiply(fade));
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    format!("★  Subiu para o nível {}!", self.current_level),
                    FontId::proportional(14.0),
                    Color32::BLACK.linear_multiply(fade),
                );
            }
        }
        self.position_window(ctx);
        self.poll_background(ctx);
        self.poll_updates(ctx);
        self.tick_cooldown(elapsed);
        self.flush_config_if_needed(false);
        if self.game_and_scale(ctx) {
            return;
        }

        let pal = self.island_theme.palette();
        let mut visuals = if pal.is_light {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = Color32::TRANSPARENT;
        visuals.override_text_color = Some(pal.fg);
        visuals.extreme_bg_color = pal.card;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
        for state in [
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
        ] {
            state.corner_radius = CornerRadius::same(7);
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke.color = pal.fg;
        }
        visuals.widgets.inactive.weak_bg_fill = pal.card;
        visuals.widgets.hovered.weak_bg_fill = pal.card_alt;
        visuals.widgets.active.weak_bg_fill = pal.accent.linear_multiply(0.28);
        visuals.widgets.inactive.bg_fill = pal.card;
        visuals.widgets.hovered.bg_fill = pal.card_alt;
        visuals.selection.bg_fill = pal.accent;
        if self.applied_visual_theme != Some(self.island_theme) {
            ctx.set_visuals(visuals);
            self.applied_visual_theme = Some(self.island_theme);
        }

        let plan = self.build_plan();
        let alert_active = self.reminder == Reminder::Waiting
            || self
                .alert_flash_until
                .map(|t| Instant::now() < t)
                .unwrap_or(false);

        if self.studio_mode {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(Color32::TRANSPARENT))
                .show_inside(root, |ui| {
                    self.ui_studio_mode(ctx, ui, pal, &plan, alert_active);
                });
            self.schedule_repaint(ctx, false);
            return;
        }

        let (tw, th) = self.target_dimensions();
        let animating = self.physics.step(
            dt,
            tw,
            th,
            self.active_tab as f32,
            self.expanded,
            self.anim_style,
            1.0,
        );
        let bounds = self.current_island_rect(self.physics.width.value, self.physics.height.value);
        let ppp = ctx.pixels_per_point();
        let snap = |p: Pos2| Pos2::new((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp);
        let island_rect = Rect::from_min_max(snap(bounds.min), snap(bounds.max));
        let rad = self.island_corner_radius(island_rect);
        let flat_top = self.island_shape == IslandShape::Notch
            && self.island_position != IslandPosition::BottomCenter;
        self.sync_win32_clip_region(ctx, island_rect, rad, flat_top);
        if self.drag_offset.is_none() && !ctx.input(|i| i.pointer.primary_down()) {
            self.update_hover(ctx, island_rect);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::TRANSPARENT))
            .show_inside(root, |ui| {
                if let Some(tab) =
                    self.paint_island_chrome(ui, island_rect, pal, &plan, alert_active)
                {
                    self.active_tab = tab;
                }

                if self.physics.expand_t.value < 0.42 {
                    self.ui_collapsed_pill(ui, island_rect, pal, &plan, alert_active);
                } else {
                    self.ui_expanded_island(ctx, ui, island_rect, pal, &plan, alert_active);
                }
            });

        // Let the content consume the wheel before navigating between tabs.
        if self.expanded && self.last_scroll_switch.elapsed() >= StdDuration::from_millis(180) {
            let next = ctx.input(|i| {
                let raw = i
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                        _ => None,
                    })
                    .sum();
                wheel_tab(self.active_tab, raw, i.smooth_scroll_delta.y)
            });
            if next != self.active_tab {
                self.active_tab = next;
                self.last_scroll_switch = now;
                ctx.request_repaint();
            }
        }

        self.schedule_repaint(ctx, animating);
    }
}

#[cfg(windows)]
fn apply_window_round_region(
    hwnd: windows::Win32::Foundation::HWND,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    radius: i32,
    flat_top: bool,
) -> bool {
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
    };
    unsafe {
        let diam = (radius * 2).max(2);
        let rgn = if right <= left || bottom <= top {
            CreateRectRgn(0, 0, 0, 0)
        } else {
            CreateRoundRectRgn(left, top, right + 1, bottom + 1, diam, diam)
        };
        if rgn.0.is_null() {
            return false;
        }
        if flat_top {
            let top_h = ((bottom - top) / 2).max(radius);
            let top_rgn = CreateRectRgn(left, top, right, top + top_h);
            if !top_rgn.0.is_null() {
                let _ = CombineRgn(rgn, rgn, top_rgn, RGN_OR);
                let _ = DeleteObject(top_rgn);
            }
        }
        if SetWindowRgn(hwnd, rgn, true) == 0 {
            let _ = DeleteObject(rgn);
            return false;
        }
        true
    }
}

#[cfg(windows)]
fn get_cursor_pos_px() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn get_cursor_pos_px() -> Option<(i32, i32)> {
    None
}

#[cfg(windows)]
fn get_primary_screen_size() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

#[cfg(not(windows))]
fn get_primary_screen_size() -> (i32, i32) {
    (1920, 1080)
}
