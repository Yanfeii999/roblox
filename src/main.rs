#![windows_subsystem = "windows"]

mod ai_chat;
mod web_search;
mod app_data;
mod dpapi;
mod effects;
mod license;
mod login_webview;
mod music_player;
mod roblox_api;
mod win_utils;

use dpapi::{dpapi_decrypt, dpapi_encrypt, load_config, save_config, Account, AppConfig};
use eframe::egui::{self, Color32, RichText, Stroke};
use effects::{BgEffect, EffectState};
use music_player::MusicPlayer;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use win_utils::{
    boost_game_speed, clean_ram, kill_background_tasks, network_totals, optimize_roblox_processes, process_stats, roblox_pids, system_cpu_times, system_disks, system_ram, send_anti_afk_to_roblox, ProcStats, SingletonMutex,
};

enum UiMessage {
    AccountAdded(Result<Account, String>),
    LaunchResult(Result<String, String>),
    AccountPid(u64, u32),
    Latency(Option<u64>),
    Log(String),
    AiReply(Result<String, String>),
    AiKeyCheck(Result<String, String>),
    AiModelsLoaded(Result<Vec<String>, String>),
}

#[derive(PartialEq, Eq)]
enum ActiveTab {
    Home,
    Lag,
    Launcher,
    MusicAfk,
    YoutubeVideo,
    SocialWeb,
    AntiAfk,
    AiChat,
    Theme,
    Settings,
}

fn format_key_remaining(secs: u64, vi: bool) -> String {
    const DAY: u64 = 86400;
    if secs >= 10 * 365 * DAY {
        return if vi { "Vĩnh viễn".into() } else { "Lifetime".into() };
    }
    let mut parts: Vec<String> = Vec::new();
    let mut push = |n: u64, v: &str, e: &str| {
        if n > 0 { parts.push(format!("{} {}", n, if vi { v } else { e })); }
    };
    if secs >= DAY {
        let days = secs / DAY;
        if days >= 300 {
            push(days / 30, "tháng", "month(s)");
            push(days % 30, "ngày", "day(s)");
        } else {
            push(days, "ngày", "day(s)");
        }
        push((secs % DAY) / 3600, "giờ", "hour(s)");
        push((secs % 3600) / 60, "phút", "minute(s)");
    } else {
        push(secs / 3600, "giờ", "hour(s)");
        push((secs % 3600) / 60, "phút", "minute(s)");
        push(secs % 60, "giây", "second(s)");
    }
    if parts.is_empty() { parts.push(if vi { "0 giây".into() } else { "0 second(s)".into() }); }
    parts.join(" ")
}

fn local_ai_reply(prompt: &str, vi: bool) -> String {
    let p = prompt.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| p.contains(w));
    if has(&["chào", "hello", "hi", "hey", "alo"]) {
        return if vi {
            "Chào bạn! Mình là TANKA AI. Bạn cần giúp về thêm tài khoản, vào game, key, giảm lag, nhạc hay giao diện?".into()
        } else {
            "Hello! I am TANKA AI. Do you need help with adding an account, launching a game, keys, lag, music, or the theme?".into()
        };
    }
    if has(&["thêm tài khoản", "add account", "đăng nhập", "login", "proton", "vpn"]) {
        return if vi {
            "Để thêm tài khoản: bật Proton VPN, chọn máy chủ miễn phí nhanh nhất, vào Cài đặt > Giao thức > Stealth (TCP), bấm Kết nối lại và chờ hiện Được bảo vệ. Sau đó vào mục Roblox và nhấn Thêm tài khoản.".into()
        } else {
            "To add an account: turn on Proton VPN, pick the fastest free server, set Settings > Protocol > Stealth (TCP), reconnect and wait for Protected. Then open Roblox and choose Add Account.".into()
        };
    }
    if has(&["vào game", "launch", "401", "auth ticket", "không vào được game"]) {
        return if vi {
            "Nếu vào game báo lỗi 401, cookie của tài khoản đó thường đã hết hạn. Bật Proton VPN, thêm lại đúng tài khoản để lấy cookie mới, tick tài khoản trong bảng rồi nhấn Vào game.".into()
        } else {
            "If launching shows error 401, that account cookie has usually expired. Turn on Proton VPN, add the same account again for a fresh cookie, tick it in the table, then launch.".into()
        };
    }
    if has(&["key", "chìa khóa", "kích hoạt", "hết hạn", "reset", "hwid"]) {
        return if vi {
            "Key free dùng 24 giờ. Key mua có 7 ngày, 1 tháng, 1 năm và Vĩnh viễn. Chỉ key mua mới reset HWID được, mỗi lần cách nhau ít nhất 14 ngày. Bạn đang gặp lỗi key nào?".into()
        } else {
            "The free key lasts 24 hours. Paid keys last 7 days, 1 month, 1 year, or Lifetime. Only paid keys can reset HWID, at least 14 days apart. Which key problem are you seeing?".into()
        };
    }
    if has(&["lag", "ram", "cpu", "chậm", "giảm lag"]) {
        return if vi {
            "Bạn mở mục Giảm lag ở thanh bên trái: ở đó có Tối ưu treo máy, Chống gây lag, Xoá tác vụ chạy ngầm, Tăng tốc game và Làm sạch RAM. Bảng tài khoản cũng hiện CPU, RAM, ổ cứng và mạng của từng acc đang chạy.".into()
        } else {
            "Open Reduce lag in the left sidebar for optimize, anti-lag, background-task cleanup, game boost, and RAM cleanup. The account table also shows CPU, RAM, disk, and network per running account.".into()
        };
    }
    if has(&["nhạc", "music", "youtube", "spotify", "zing"]) {
        return if vi {
            "Vào mục Nghe nhạc (Link), dán link YouTube, Spotify, Apple Music, Zing MP3 hoặc SoundCloud rồi nhấn Thêm vào danh sách. Tick bài muốn nghe và dùng thanh phát ở dưới để phát, tạm dừng, chuyển bài và chỉnh âm lượng.".into()
        } else {
            "Open Music (Link), paste a YouTube, Spotify, Apple Music, Zing MP3, or SoundCloud link, then add it to the list. Tick a track and use the bottom player to play, pause, skip, and set volume.".into()
        };
    }
    if has(&["giao diện", "theme", "màu", "viền"]) {
        return if vi {
            "Vào mục Giao diện để đổi theme 4 mùa, màu chữ nổi bật, viền và hiệu ứng. Thay đổi được lưu để lần mở app sau vẫn giữ nguyên.".into()
        } else {
            "Open Theme to change the four seasons, highlight text color, border, and effects. Your choices are saved for the next launch.".into()
        };
    }
    if has(&["api key", "api", "model"]) {
        return if vi {
            "Để hỏi AI đầy đủ, chọn nhà cung cấp ở phía trên, dán API key của bạn, chọn model rồi nhấn Lưu model + key. Chưa có API key thì mình vẫn trả lời được các câu hỏi cơ bản về TANKA.".into()
        } else {
            "For full AI answers, pick a provider above, paste your API key, choose a model, then save model + key. Without an API key I can still answer basic TANKA questions.".into()
        };
    }
    if vi {
        "Mình chưa có API key nên chỉ trả lời được các câu hỏi cơ bản về TANKA: thêm tài khoản, vào game, key, giảm lag, nhạc và giao diện. Muốn hỏi tự do, bạn dán API key ở phía trên rồi nhấn Lưu model + key nhé.".into()
    } else {
        "I do not have an API key yet, so I can only answer basic TANKA questions: adding accounts, launching, keys, lag, music, and theme. Paste an API key above and save model + key for free-form questions.".into()
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct ThemePrefs {
    version: u8,
    selected_theme: String,
    wallpaper_active: bool,
    overlay_percent: u8,
    effect_index: u8,
    show_border: bool,
    animate: bool,
    rgb_border: bool,
    dark_mode: bool,
    bg_color: [u8; 4],
    text_color: [u8; 4],
    border_color: [u8; 4],
}

impl Default for ThemePrefs {
    fn default() -> Self {
        Self {
            version: 2,
            selected_theme: "(Default White)".into(),
            wallpaper_active: false,
            overlay_percent: 20,
            effect_index: 0,
            show_border: true,
            animate: false,
            rgb_border: false,
            dark_mode: false,
            bg_color: [248, 250, 252, 255],
            text_color: [15, 23, 42, 255],
            border_color: [56, 189, 248, 255],
        }
    }
}

struct LauncherApp {
    config: AppConfig,
    selected_ids: HashSet<u64>,
    confirm_delete_selected: bool,
    logs: Vec<String>,
    tx: Sender<UiMessage>,
    rx: Receiver<UiMessage>,
    _mutex: Option<SingletonMutex>,
    active_tab: ActiveTab,

    // Âm nhạc & Anti-AFK
    music_title_input: String,
    music_input: String,
    music: MusicPlayer,
    anti_afk_enabled: bool,
    last_afk_tick: Instant,
    account_pids: HashMap<u64, u32>,
    proc_prev: HashMap<u32, (ProcStats, Instant)>,
    proc_rows: Vec<(String, u32, u64, f64, u64, f64, u64, f64)>,
    last_stats_refresh: Instant,
    net_latency_ms: Option<u64>,
    sys_cpu_pct: Option<f64>,
    sys_down_kbs: f64,
    sys_up_kbs: f64,
    sys_disks: Vec<(String, u64, u64)>,
    sys_prev_cpu: Option<(u64, u64)>,
    sys_prev_net: Option<(u64, u64, Instant)>,
    sys_last_sample: Instant,
    sys_sample_count: u64,
    sys_history: VecDeque<(f32, f32, f32, f32, f32)>,
    sys_paused: bool,

    // AI
    ai_cfg: ai_chat::AiConfig,
    mcp_agent: usize,
    ai_profiles: Vec<ai_chat::AiProfile>,
    ai_selected_profile: Option<usize>,
    ai_profile_status: String,
    ai_key_check_busy: bool,
    ai_models: Vec<String>,
    ai_models_loading: bool,
    ai_history: Vec<ai_chat::ChatMessage>,
    ai_input: String,
    ai_search: String,
    ai_sidebar_collapsed: bool,
    ai_show_settings: bool,
    ai_show_mcp: bool,
    ai_search_open: bool,
    getkey_popup_open: bool,
    ai_busy: bool,

    // YouTube WebView
    youtube_url_input: String,
    youtube_lang_vi: bool,
    app_lang_vi: bool,

    // Discord Webhook
    discord_webhook_url: String,
    discord_notify_msg: String,

    // Giao diện & Hiệu ứng
    dark_mode: bool,
    bg_color: Color32,
    text_color: Color32,
    border_color: Color32,
    rgb_border: bool,
    draw_border_decor: bool,
    animate_effect: bool,
    bg_effect: BgEffect,
    effect_state: EffectState,
    theme_files: Vec<PathBuf>,
    bg_texture: Option<egui::TextureHandle>,
    bg_frames: Vec<(egui::ColorImage, Duration)>,
    bg_frame_idx: usize,
    bg_last_frame: Instant,
    overlay_percent: u8,
    theme_filter: usize,
    selected_theme_name: String,
    theme_mp4_notice: bool,
    logo_texture: Option<egui::TextureHandle>,
    logo_frames: Vec<(egui::ColorImage, Duration)>,
    logo_frame_idx: usize,
    logo_last_frame: Instant,
    active_theme_name: String,

    // Bản quyền Key 12h
    key_input: String,
    key_status: String,
    license_remaining_secs: Option<u64>,
    last_license_check: Instant,
    update_required: Option<(String, String, String, String)>,
    last_version_check: Instant,
}

impl LauncherApp {
    fn new(cc: &eframe::CreationContext<'_>, mutex: Option<SingletonMutex>) -> Self {
        setup_vietnamese_fonts(&cc.egui_ctx);
        let _ = app_data::initialize();
        let _ = theme_dir();
        let _ = music_player::music_dir();
        install_default_theme();
        let theme_prefs = load_theme_prefs();
        let theme_files = scan_theme_files();
        let (tx, rx) = channel();
        let config = load_config();
        let ai_profiles = ai_chat::load_profiles();
        let license_remaining_secs = license::check_saved_license(&config.encrypted_license);

        let mut logs = Vec::new();
        if mutex.is_some() {
            logs.push("[HỆ THỐNG] Đã kích hoạt ROBLOX_singletonMutex & ROBLOX_singletonEvent.".into());
        } else {
            logs.push("[CẢNH BÁO] Không thể tạo ROBLOX_singletonMutex.".into());
        }

        let mut app = Self {
            config,
            selected_ids: HashSet::new(),
            confirm_delete_selected: false,
            logs,
            tx,
            rx,
            _mutex: mutex,
            active_tab: ActiveTab::Home,
            music_title_input: String::new(),
            music_input: String::new(),
            music: MusicPlayer::default(),
            anti_afk_enabled: false,
            last_afk_tick: Instant::now(),
            account_pids: HashMap::new(),
            proc_prev: HashMap::new(),
            proc_rows: Vec::new(),
            last_stats_refresh: Instant::now() - Duration::from_secs(10),
            net_latency_ms: None,
            sys_cpu_pct: None,
            sys_down_kbs: 0.0,
            sys_up_kbs: 0.0,
            sys_disks: Vec::new(),
            sys_prev_cpu: None,
            sys_prev_net: None,
            sys_last_sample: Instant::now() - Duration::from_secs(10),
            sys_sample_count: 0,
            sys_history: VecDeque::new(),
            sys_paused: false,
            ai_cfg: ai_chat::AiConfig::default(),
            mcp_agent: 0,
            ai_profiles,
            ai_selected_profile: None,
            ai_profile_status: String::new(),
            ai_key_check_busy: false,
            ai_models: Vec::new(),
            ai_models_loading: false,
            ai_history: Vec::new(),
            ai_input: String::new(),
            ai_search: String::new(),
            ai_sidebar_collapsed: false,
            ai_show_settings: false,
            ai_show_mcp: false,
            ai_search_open: false,
            getkey_popup_open: false,
            ai_busy: false,
            youtube_url_input: "https://www.youtube.com".to_string(),
            youtube_lang_vi: true,
            app_lang_vi: true,
            discord_webhook_url: String::new(),
            discord_notify_msg: String::new(),
            dark_mode: theme_prefs.dark_mode,
            bg_color: Color32::from_rgba_unmultiplied(theme_prefs.bg_color[0], theme_prefs.bg_color[1], theme_prefs.bg_color[2], theme_prefs.bg_color[3]),
            text_color: Color32::from_rgba_unmultiplied(theme_prefs.text_color[0], theme_prefs.text_color[1], theme_prefs.text_color[2], theme_prefs.text_color[3]),
            border_color: Color32::from_rgba_unmultiplied(theme_prefs.border_color[0], theme_prefs.border_color[1], theme_prefs.border_color[2], theme_prefs.border_color[3]),
            rgb_border: theme_prefs.rgb_border,
            draw_border_decor: theme_prefs.show_border,
            animate_effect: theme_prefs.animate,
            bg_effect: effect_from_index(theme_prefs.effect_index),
            effect_state: EffectState::default(),
            theme_files,
            bg_texture: None,
            bg_frames: Vec::new(),
            bg_frame_idx: 0,
            bg_last_frame: Instant::now(),
            overlay_percent: theme_prefs.overlay_percent.min(90),
            theme_filter: 0,
            selected_theme_name: if theme_prefs.wallpaper_active { theme_prefs.selected_theme.clone() } else { "(Default White)".into() },
            theme_mp4_notice: false,
            logo_texture: None,
            logo_frames: load_tanka_logo_frames(),
            logo_frame_idx: 0,
            logo_last_frame: Instant::now(),
            active_theme_name: if theme_prefs.wallpaper_active { theme_prefs.selected_theme.clone() } else { "(Default White)".into() },
            key_input: String::new(),
            key_status: "Vui lòng nhập chìa khóa hoặc bấm Lấy chìa khóa để nhận key free 24 giờ.".into(),
            license_remaining_secs,
            last_license_check: Instant::now(),
            update_required: license::check_update_required(),
            last_version_check: Instant::now(),
        };
        if let Some((image, _)) = app.logo_frames.first() {
            app.logo_texture = Some(cc.egui_ctx.load_texture("tanka_animated_logo", image.clone(), Default::default()));
        }
        if let Some(profile) = app.ai_profiles.first() {
            if let Ok(key) = ai_chat::decrypt_profile_key(profile) {
                app.ai_cfg.api_key = key;
                app.ai_cfg.base_url = profile.base_url.clone();
                app.ai_cfg.model = profile.model.clone();
                app.ai_selected_profile = Some(0);
            }
        }
        let theme_path = theme_prefs.wallpaper_active.then(|| app.theme_files.iter()
            .find(|path| path.extension().map_or(true, |ext| !ext.eq_ignore_ascii_case("mp4"))
                && path.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(&theme_prefs.selected_theme)))
            .cloned()).flatten();
        if let Some(path) = theme_path {
            app.selected_theme_name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            app.load_theme_asset(&cc.egui_ctx, &path);
        }
        app
    }

    fn push_log(&mut self, msg: impl Into<String>) {
        self.logs.push(msg.into());
        if self.logs.len() > 100 {
            self.logs.remove(0);
        }
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        let mut style = (*ctx.style()).clone();
        let mut visuals = if self.dark_mode {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = self.panel_background();
        visuals.override_text_color = Some(self.text_color);
        visuals.widgets.noninteractive.fg_stroke.color = self.text_color;
        visuals.widgets.inactive.fg_stroke.color = self.text_color;
        visuals.widgets.hovered.fg_stroke.color = self.text_color;
        visuals.widgets.active.fg_stroke.color = self.text_color;
        visuals.widgets.open.fg_stroke.color = self.text_color;
        visuals.hyperlink_color = self.text_color;
        visuals.warn_fg_color = self.text_color;
        visuals.error_fg_color = self.text_color;

        let accent = self.border_color;
        let btn_bg = if self.dark_mode {
            Color32::from_rgb(32, 36, 48)
        } else {
            Color32::WHITE
        };

        visuals.widgets.inactive.rounding = egui::Rounding::same(10.0);
        visuals.widgets.inactive.bg_fill = btn_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.2_f32, accent);

        visuals.widgets.hovered.rounding = egui::Rounding::same(10.0);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.8_f32, accent);

        visuals.widgets.active.rounding = egui::Rounding::same(10.0);
        visuals.widgets.active.bg_stroke = Stroke::new(2.0_f32, accent);

        style.visuals = visuals;
        ctx.set_style(style);
    }

    fn panel_background(&self) -> Color32 {
        if self.bg_texture.is_some() {
            return Color32::from_rgba_unmultiplied(11, 18, 33, 105);
        }
        Color32::from_rgba_unmultiplied(
            self.bg_color.r(),
            self.bg_color.g(),
            self.bg_color.b(),
            255,
        )
    }

    fn load_theme_asset(&mut self, ctx: &egui::Context, path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|ext| ext.to_str()).map(str::to_ascii_lowercase) else {
            return false;
        };
        if ext == "mp4" {
            self.bg_frames.clear();
            return false;
        }
        let Ok(bytes) = std::fs::read(path) else { return false };
        let mut frames = Vec::new();
        if ext == "gif" {
            if let Ok(decoder) = image::codecs::gif::GifDecoder::new(Cursor::new(&bytes)) {
                if let Ok(decoded) = image::AnimationDecoder::into_frames(decoder).collect_frames() {
                    frames = decoded.into_iter().map(|frame| {
                        let (numerator, denominator) = frame.delay().numer_denom_ms();
                        let delay_ms = if denominator == 0 { 80 } else { numerator / denominator }.max(30);
                        let rgba = frame.into_buffer();
                        let size = [rgba.width() as usize, rgba.height() as usize];
                        let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                        (image, Duration::from_millis(delay_ms as u64))
                    }).collect();
                }
            }
        }
        let image = if let Some((image, _)) = frames.first() {
            image.clone()
        } else {
            let Ok(image) = image::load_from_memory(&bytes) else { return false };
            let rgba = image.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
        };
        self.bg_texture = Some(ctx.load_texture("theme_background", image, Default::default()));
        self.bg_frames = frames;
        self.bg_frame_idx = 0;
        self.bg_last_frame = Instant::now();
        self.active_theme_name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        self.theme_mp4_notice = false;
        true
    }

    fn advance_theme_animation(&mut self, ctx: &egui::Context) {
        if !self.animate_effect || self.bg_frames.len() < 2 { return; }
        let delay = self.bg_frames[self.bg_frame_idx].1;
        let elapsed = self.bg_last_frame.elapsed();
        if elapsed >= delay {
            self.bg_frame_idx = (self.bg_frame_idx + 1) % self.bg_frames.len();
            self.bg_last_frame = Instant::now();
            if let Some(texture) = self.bg_texture.as_mut() {
                texture.set(self.bg_frames[self.bg_frame_idx].0.clone(), Default::default());
            }
        }
        ctx.request_repaint_after(delay.saturating_sub(elapsed.min(delay)));
    }

    fn advance_logo_animation(&mut self, ctx: &egui::Context) {
        if self.logo_frames.len() < 2 { return; }
        let delay = self.logo_frames[self.logo_frame_idx].1;
        let elapsed = self.logo_last_frame.elapsed();
        if elapsed >= delay {
            self.logo_frame_idx = (self.logo_frame_idx + 1) % self.logo_frames.len();
            self.logo_last_frame = Instant::now();
            if let Some(texture) = self.logo_texture.as_mut() {
                texture.set(self.logo_frames[self.logo_frame_idx].0.clone(), Default::default());
            }
        }
        ctx.request_repaint_after(delay.saturating_sub(elapsed.min(delay)));
    }

    fn paint_wallpaper(&self, ui: &egui::Ui) {
        if let Some(texture) = &self.bg_texture {
            let painter = ui.painter();
            let screen = ui.ctx().screen_rect();
            painter.image(
                texture.id(),
                screen,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            let overlay_percent = self.overlay_percent.max(12).min(90);
            let overlay_alpha = ((overlay_percent as f32 / 100.0) * 255.0) as u8;
            if overlay_alpha > 0 {
                painter.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(8, 18, 35, overlay_alpha));
            }
        }
    }

    fn save_theme_settings(&self) {
        save_theme_prefs(&ThemePrefs {
            version: 2,
            selected_theme: self.active_theme_name.clone(),
            wallpaper_active: self.bg_texture.is_some(),
            overlay_percent: self.overlay_percent,
            effect_index: effect_index(self.bg_effect),
            show_border: self.draw_border_decor,
            animate: self.animate_effect,
            rgb_border: self.rgb_border,
            dark_mode: self.dark_mode,
            bg_color: self.bg_color.to_array(),
            text_color: self.text_color.to_array(),
            border_color: self.border_color.to_array(),
        });
    }
}

impl LauncherApp {
    fn sample_system_monitor(&mut self, ctx: &egui::Context) {
        if self.active_tab != ActiveTab::Home {
            // Returning to Home restarts deltas instead of showing a spike.
            self.sys_prev_cpu = None;
            self.sys_prev_net = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
        if self.sys_paused {
            self.sys_prev_cpu = None;
            self.sys_prev_net = None;
            return;
        }
        if self.sys_last_sample.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.sys_last_sample = Instant::now();
        self.sys_sample_count += 1;

        if let Some((idle, total)) = system_cpu_times() {
            if let Some((prev_idle, prev_total)) = self.sys_prev_cpu {
                let total_delta = total.saturating_sub(prev_total);
                if total_delta > 0 {
                    let idle_delta = idle.saturating_sub(prev_idle);
                    self.sys_cpu_pct = Some((100.0 * (1.0 - idle_delta as f64 / total_delta as f64)).clamp(0.0, 100.0));
                }
            }
            self.sys_prev_cpu = Some((idle, total));
        }

        if self.sys_sample_count % 2 == 1 {
            self.sys_disks = system_disks();
        }

        if let Some((rx, tx)) = network_totals() {
            if let Some((prev_rx, prev_tx, prev_at)) = self.sys_prev_net {
                let secs = prev_at.elapsed().as_secs_f64().max(0.1);
                self.sys_down_kbs = rx.saturating_sub(prev_rx) as f64 / 1024.0 / secs;
                self.sys_up_kbs = tx.saturating_sub(prev_tx) as f64 / 1024.0 / secs;
            }
            self.sys_prev_net = Some((rx, tx, Instant::now()));
        }

        if self.sys_sample_count % 3 == 1 {
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let started = Instant::now();
                let ms = std::net::TcpStream::connect_timeout(
                    &"1.1.1.1:443".parse().unwrap(),
                    Duration::from_secs(1),
                )
                .ok()
                .map(|_| started.elapsed().as_millis() as u64);
                let _ = tx.send(UiMessage::Latency(ms));
            });
        }

        let ram_pct = system_ram()
            .map(|(used, total)| if total > 0 { used as f32 * 100.0 / total as f32 } else { 0.0 })
            .unwrap_or(0.0);
        self.sys_history.push_back((
            self.sys_cpu_pct.unwrap_or(0.0) as f32,
            ram_pct,
            self.sys_down_kbs as f32,
            self.sys_up_kbs as f32,
            self.net_latency_ms.unwrap_or(0) as f32,
        ));
        while self.sys_history.len() > 60 {
            self.sys_history.pop_front();
        }
    }

    fn sys_chart(&self, ui: &mut egui::Ui, title: &str, subtitle: &str, values: &[f32], second: Option<&[f32]>, max_value: f32, unit: &str, vi: bool, width: f32) {
        egui::Frame::none()
            .fill(self.panel_background())
            .stroke(Stroke::new(1.2_f32, self.border_color))
            .rounding(14.0)
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.set_width((width - 28.0).max(180.0));
                ui.set_height(162.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(title).size(15.0).strong().color(self.border_color));
                        ui.label(RichText::new(subtitle).size(11.0).color(self.text_color));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("{:.0} {}", values.last().copied().unwrap_or(0.0), unit)).size(18.0).strong().color(self.text_color));
                    });
                });
                if second.is_some() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(if vi { "— Tải xuống" } else { "— Download" }).size(11.0).color(self.border_color));
                        ui.label(RichText::new(if vi { "— Tải lên" } else { "— Upload" }).size(11.0).color(Color32::from_rgb(190, 145, 45)));
                    });
                }
                let chart_w = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(egui::vec2(chart_w, 92.0), egui::Sense::hover());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 8.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70));
                painter.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, self.border_color));
                for i in 1..4 {
                    let y = rect.top() + rect.height() * i as f32 / 4.0;
                    painter.line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], Stroke::new(0.6_f32, Color32::from_rgba_unmultiplied(120, 120, 120, 55)));
                }
                if values.len() < 2 {
                    painter.text(rect.center(), egui::Align2::CENTER_CENTER, if vi { "Đang thu thập dữ liệu..." } else { "Collecting data..." }, egui::FontId::proportional(13.0), self.text_color);
                } else {
                    let mut max = max_value.max(values.iter().copied().fold(0.0_f32, f32::max));
                    if let Some(sec) = second { max = max.max(sec.iter().copied().fold(0.0_f32, f32::max)); }
                    max = max.max(1.0);
                    let draw = |series: &[f32], color: Color32| {
                        if series.len() < 2 { return; }
                        let points: Vec<egui::Pos2> = series.iter().enumerate().map(|(i, v)| egui::pos2(
                            rect.left() + rect.width() * i as f32 / (series.len() - 1) as f32,
                            rect.bottom() - 4.0 - (rect.height() - 8.0) * (v / max).clamp(0.0, 1.0),
                        )).collect();
                        painter.add(egui::Shape::line(points, Stroke::new(2.0_f32, color)));
                    };
                    draw(values, self.border_color);
                    if let Some(sec) = second { draw(sec, Color32::from_rgb(190, 145, 45)); }
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("-60s").size(10.0).color(self.text_color));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(if vi { "Hiện tại" } else { "Now" }).size(10.0).color(self.text_color));
                    });
                });
            });
    }

}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sample_system_monitor(ctx);
        self.apply_theme(ctx);
        self.advance_theme_animation(ctx);
        self.advance_logo_animation(ctx);
        self.music.refresh_process_state();

        let dropped_tracks: Vec<PathBuf> = ctx.input(|input| {
            input.raw.dropped_files.iter().filter_map(|file| file.path.clone()).collect()
        });
        for path in dropped_tracks {
            if self.music.add_local_file(&path.to_string_lossy()) {
                self.push_log(format!("[NHẠC] Đã thêm tệp: {}", path.file_name().unwrap_or_default().to_string_lossy()));
            }
        }

        // Re-check the license every minute while running, so an expired or
        // revoked token locks the app even if it is left open past 12 hours.
        if self.last_license_check.elapsed().as_secs() >= 60 {
            self.last_license_check = Instant::now();
            self.license_remaining_secs =
                license::check_saved_license(&self.config.encrypted_license);
        }

        // Force-update check every 10 minutes: when the admin raises the
        // minimum version, old builds lock themselves with a Discord notice.
        if self.last_version_check.elapsed().as_secs() >= 600 {
            self.last_version_check = Instant::now();
            if let Some(info) = license::check_update_required() {
                self.update_required = Some(info);
            }
        }

        if self.anti_afk_enabled && self.last_afk_tick.elapsed().as_secs() >= 35 + (self.logs.len() as u64 % 40) {
            self.last_afk_tick = Instant::now();
            let count = send_anti_afk_to_roblox();
            if count > 0 {
                self.push_log(format!("[ANTI-AFK/ANTI-BAN] Đã gửi thao tác ngẫu nhiên tới {} cửa sổ Roblox.", count));
            }
        }

        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                UiMessage::AccountAdded(Ok(acc)) => {
                    self.push_log(format!("[TÀI KHOẢN] Đã thêm: {} (ID: {})", acc.username, acc.user_id));
                    self.config.accounts.retain(|a| a.user_id != acc.user_id);
                    self.config.accounts.push(acc);
                    let _ = save_config(&self.config);
                }
                UiMessage::AccountAdded(Err(e)) => {
                    self.push_log(format!("[LỖI] Thêm tài khoản thất bại: {}", e));
                }
                UiMessage::LaunchResult(Ok(user)) => {
                    self.push_log(format!("[LAUNCH] Đã mở Roblox cho {}", user));
                }
                UiMessage::LaunchResult(Err(e)) => {
                    self.push_log(format!("[LỖI] Khởi chạy thất bại: {}", e));
                }
                UiMessage::AccountPid(user_id, pid) => {
                    self.account_pids.insert(user_id, pid);
                }
                UiMessage::Latency(ms) => {
                    self.net_latency_ms = ms;
                }
                UiMessage::Log(message) => self.push_log(message),
                UiMessage::AiReply(res) => {
                    self.ai_busy = false;
                    match res {
                        Ok(reply) => {
                            self.ai_history.push(ai_chat::ChatMessage {
                                role: "assistant".to_string(),
                                content: reply,
                            });
                        }
                        Err(e) => {
                            let lower = e.to_ascii_lowercase();
                            let content = if lower.contains("429") || lower.contains("quota") || lower.contains("insufficient") || lower.contains("rate limit") {
                                if self.app_lang_vi {
                                    "API này đã hết quota hoặc chạm giới hạn hiện tại. Hãy kiểm tra trang quản lý của nhà cung cấp hoặc chọn một model/key khác đã lưu.".to_string()
                                } else {
                                    "This API key has run out of quota or reached its current limit. Check the provider's usage page or select another saved model/key.".to_string()
                                }
                            } else if self.app_lang_vi {
                                "Mình chưa trả lời được vì API key/model hoặc mạng đang lỗi. Bạn kiểm tra lại API key, model đã chọn và kết nối mạng, rồi gửi lại nhé.".to_string()
                            } else {
                                "I could not reply because the API key, model, or network returned an error. Check the API key, selected model, and connection, then send again.".to_string()
                            };
                            self.ai_history.push(ai_chat::ChatMessage {
                                role: "assistant".to_string(),
                                content,
                            });
                            self.push_log(format!("[AI Chat LỖI] {}", e));
                        }
                    }
                }
                UiMessage::AiKeyCheck(res) => {
                    self.ai_key_check_busy = false;
                    self.ai_profile_status = match res {
                        Ok(message) => message,
                        Err(error) => format!("Kiểm tra thất bại: {error}"),
                    };
                }
                UiMessage::AiModelsLoaded(res) => {
                    self.ai_models_loading = false;
                    match res {
                        Ok(models) => {
                            let count = models.len();
                            self.ai_models = models;
                            self.ai_profile_status = if self.app_lang_vi { format!("Đã tải {count} model từ nhà cung cấp/key hiện tại.") } else { format!("Loaded {count} models for the current provider/key.") };
                        }
                        Err(error) => self.ai_profile_status = format!("Không tải được model: {error}"),
                    }
                }
            }
        }

        // Màn hình ép cập nhật: bản cũ hơn phiên bản tối thiểu bị chặn.
        if let Some((min_v, latest_v, discord_url, update_note)) = self.update_required.clone() {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(80.0);
                    ui.label(RichText::new(if self.app_lang_vi { "Đã có bản cập nhật mới!" } else { "A new update is available!" }).size(34.0).strong());
                    ui.add_space(14.0);
                    ui.label(RichText::new(if self.app_lang_vi {
                        format!("Phiên bản {} đã cũ (yêu cầu tối thiểu {}, mới nhất {}). Bản cũ không dùng được nữa. Hãy vào Discord tải bản cập nhật mới rồi mở lại app.", license::APP_VERSION, min_v, latest_v)
                    } else {
                        format!("Version {} is outdated (minimum {}, latest {}). This old build no longer works. Join Discord, download the new update, then reopen the app.", license::APP_VERSION, min_v, latest_v)
                    }).size(18.0));
                    if !update_note.trim().is_empty() {
                        ui.add_space(10.0);
                        ui.label(RichText::new(format!("{} {}", if self.app_lang_vi { "Ghi chú:" } else { "Note:" }, update_note)).size(17.0));
                    }
                    ui.add_space(24.0);
                    if ui.add(egui::Button::new(RichText::new(if self.app_lang_vi { "VÀO DISCORD CẬP NHẬT" } else { "GET THE UPDATE ON DISCORD" }).size(20.0)).min_size(egui::vec2(360.0, 54.0))).clicked() {
                        let _ = win_utils::open_uri(&discord_url);
                    }
                    ui.add_space(10.0);
                    if ui.button(if self.app_lang_vi { "Đóng app" } else { "Close app" }).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
            return;
        }

        // Màn hình khóa Key 12 giờ
        if self.license_remaining_secs.is_none() {
            let mut lock_style = (*ctx.style()).clone();
            lock_style.visuals = egui::Visuals::light();
            lock_style.visuals.widgets.inactive.bg_fill = Color32::WHITE;
            lock_style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_gray(165));
            lock_style.visuals.widgets.inactive.rounding = egui::Rounding::same(36.0);
            lock_style.visuals.widgets.noninteractive.rounding = egui::Rounding::same(36.0);
            lock_style.visuals.widgets.hovered.bg_fill = Color32::from_gray(245);
            lock_style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_gray(120));
            lock_style.visuals.widgets.active.bg_fill = Color32::from_rgb(240, 40, 220);
            lock_style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
            lock_style.visuals.extreme_bg_color = Color32::WHITE;
            lock_style.visuals.panel_fill = Color32::from_rgb(246, 246, 246);
            lock_style.visuals.window_fill = Color32::WHITE;
            ctx.set_style(lock_style);
            let mut activated = false;
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                let area = ui.available_rect_before_wrap();
                let bar = egui::Rect::from_min_max(area.min, egui::pos2(area.max.x, area.min.y + 54.0));
                let center_x = area.center().x + 38.0;
                let place = |cx: f32, top: f32, width: f32, height: f32| egui::Rect::from_min_size(
                    egui::pos2(cx - width * 0.5, area.min.y + top), egui::vec2(width, height));
                ui.painter().rect_filled(area, 0.0, Color32::WHITE);
                ui.painter().rect_stroke(area, 0.0, Stroke::new(1.0_f32, Color32::from_gray(170)));
                if let Some(logo) = &self.logo_texture {
                    ui.put(egui::Rect::from_min_size(egui::pos2(bar.min.x + 32.0, bar.min.y + 8.0), egui::vec2(38.0, 38.0)),
                        egui::Image::new(logo).fit_to_exact_size(egui::vec2(38.0, 38.0)));
                }
                ui.put(egui::Rect::from_min_size(egui::pos2(bar.min.x + 80.0, bar.min.y + 11.0), egui::vec2(140.0, 32.0)),
                    egui::Label::new(RichText::new("TANKA").size(22.0).color(Color32::BLACK)));
                let button = |label: &str| egui::Button::new(RichText::new(label).size(23.0).color(Color32::BLACK)).frame(false);
                let close_rect = egui::Rect::from_min_size(egui::pos2(area.max.x - 75.0, area.min.y), egui::vec2(75.0, 54.0));
                let max_rect = egui::Rect::from_min_size(egui::pos2(area.max.x - 150.0, area.min.y), egui::vec2(75.0, 54.0));
                let min_rect = egui::Rect::from_min_size(egui::pos2(area.max.x - 225.0, area.min.y), egui::vec2(75.0, 54.0));
                if ui.put(close_rect, button("×")).clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                if ui.put(max_rect, button(if maximized { "❐" } else { "□" })).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }
                if ui.put(min_rect, button("−")).clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)); }
                let drag_rect = egui::Rect::from_min_max(egui::pos2(bar.min.x + 225.0, bar.min.y), egui::pos2(bar.max.x - 225.0, bar.max.y));
                if ui.interact(drag_rect, ui.id().with("key_titlebar_drag"), egui::Sense::click_and_drag()).dragged() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0_f32, Color32::from_gray(170)));
                for x in [area.max.x - 225.0, area.max.x - 150.0, area.max.x - 75.0] {
                    ui.painter().line_segment([egui::pos2(x, bar.min.y), egui::pos2(x, bar.max.y)], Stroke::new(1.0_f32, Color32::from_gray(170)));
                }
                ui.put(place(center_x, 94.0, 500.0, 54.0), egui::Label::new(RichText::new(if self.app_lang_vi { "Xác minh chìa khóa" } else { "Verify key" }).size(40.0).color(Color32::BLACK)));
                let hint = if self.app_lang_vi { "Vui lòng nhập chìa khóa:" } else { "Please enter the key:" };
                ui.put(place(center_x, 191.0, 691.0, 75.0), egui::TextEdit::singleline(&mut self.key_input)
                    .font(egui::FontId::proportional(24.0)).hint_text(hint).desired_width(691.0).margin(egui::vec2(30.0, 16.0)));
                let action = |label: &str| egui::Button::new(RichText::new(label).size(19.0).color(Color32::BLACK))
                    .fill(Color32::WHITE).stroke(Stroke::new(1.0_f32, Color32::from_gray(165)))
                    .rounding(egui::Rounding::same(23.0)).min_size(egui::vec2(189.0, 46.0));
                let button_y = area.min.y + 294.0;
                if ui.put(egui::Rect::from_min_size(egui::pos2(center_x - 322.0, button_y), egui::vec2(189.0, 46.0)), action(if self.app_lang_vi { "KÍCH HOẠT" } else { "ACTIVATE" })).clicked() {
                    match license::activate_key(&self.key_input) {
                        Ok((enc, secs)) => {
                            self.config.encrypted_license = enc;
                            let _ = save_config(&self.config);
                            self.license_remaining_secs = Some(secs);
                            self.push_log("[KEY] Kích hoạt thành công.");
                            activated = true;
                        }
                        Err(e) => self.key_status = e,
                    }
                }
                if ui.put(egui::Rect::from_min_size(egui::pos2(center_x - 94.0, button_y), egui::vec2(189.0, 46.0)), action(if self.app_lang_vi { "LẤY CHÌA KHÓA" } else { "GETKEY" })).clicked() {
                    self.getkey_popup_open = true;
                }
                if ui.put(egui::Rect::from_min_size(egui::pos2(center_x + 134.0, button_y), egui::vec2(189.0, 46.0)), action("DISCORD")).clicked() {
                    let _ = win_utils::open_uri("https://discord.gg/EYa7xjFQ9Q");
                }
                let lang_y = area.min.y + 376.0;
                let lang_rect = egui::Rect::from_min_size(egui::pos2(center_x - 130.0, lang_y), egui::vec2(265.0, 56.0));
                ui.painter().rect_filled(lang_rect, egui::Rounding::same(28.0), Color32::WHITE);
                ui.painter().rect_stroke(lang_rect, egui::Rounding::same(28.0), Stroke::new(1.0_f32, Color32::from_gray(150)));
                let selected_rect = if self.app_lang_vi {
                    egui::Rect::from_min_size(lang_rect.min, egui::vec2(130.0, 56.0))
                } else {
                    egui::Rect::from_min_size(egui::pos2(lang_rect.min.x + 135.0, lang_rect.min.y), egui::vec2(130.0, 56.0))
                };
                ui.painter().rect_filled(selected_rect, egui::Rounding::same(28.0), Color32::from_rgb(231, 36, 216));
                ui.painter().rect_stroke(selected_rect, egui::Rounding::same(28.0), Stroke::new(1.0_f32, Color32::from_gray(150)));
                let vi_rect = egui::Rect::from_min_size(lang_rect.min, egui::vec2(132.0, 56.0));
                let en_rect = egui::Rect::from_min_size(egui::pos2(lang_rect.min.x + 132.0, lang_rect.min.y), egui::vec2(133.0, 56.0));
                let vi_response = ui.interact(vi_rect, ui.id().with("key_language_vi"), egui::Sense::click());
                let en_response = ui.interact(en_rect, ui.id().with("key_language_en"), egui::Sense::click());
                ui.painter().text(vi_rect.center(), egui::Align2::CENTER_CENTER, "VI", egui::FontId::proportional(20.0), if self.app_lang_vi { Color32::WHITE } else { Color32::BLACK });
                ui.painter().text(en_rect.center(), egui::Align2::CENTER_CENTER, "EN", egui::FontId::proportional(20.0), if self.app_lang_vi { Color32::BLACK } else { Color32::WHITE });
                if vi_response.clicked() {
                    self.app_lang_vi = true;
                    self.youtube_lang_vi = true;
                }
                if en_response.clicked() {
                    self.app_lang_vi = false;
                    self.youtube_lang_vi = false;
                }
            });
            self.ui_getkey_popup(ctx);
            if activated {
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1180.0, 740.0)));
            }
            return;
        }

        // 1. TOP HEADER BAR
        egui::TopBottomPanel::top("top_header").show(ctx, |ui| {
            self.paint_wallpaper(ui);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if let Some(logo) = &self.logo_texture {
                    ui.add(egui::Image::new(logo).fit_to_exact_size(egui::vec2(38.0, 38.0)));
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new("TANKA").size(16.0).strong().color(self.text_color));
                    let sub = if self.app_lang_vi {
                        "© 2026 Yanfeii_9999 • TANKA. Mọi quyền được bảo lưu."
                    } else {
                        "© 2026 Yanfeii_9999 • TANKA. All rights reserved."
                    };
                    ui.label(RichText::new(sub).size(11.0).color(self.text_color));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(96.0, 32.0), egui::Sense::click());
                    if resp.clicked() { self.app_lang_vi = !self.app_lang_vi; }
                    let painter = ui.painter();
                    painter.rect(rect, 16.0, Color32::WHITE, Stroke::new(1.5_f32, self.border_color));
                    let half = egui::Rect::from_min_size(if self.app_lang_vi { rect.min } else { egui::pos2(rect.center().x, rect.min.y) }, egui::vec2(48.0, 32.0));
                    painter.rect(half, 16.0, self.border_color, Stroke::NONE);
                    painter.text(egui::pos2(rect.min.x + 24.0, rect.center().y), egui::Align2::CENTER_CENTER, "VI", egui::FontId::proportional(14.0), if self.app_lang_vi { Color32::WHITE } else { self.text_color });
                    painter.text(egui::pos2(rect.min.x + 72.0, rect.center().y), egui::Align2::CENTER_CENTER, "EN", egui::FontId::proportional(14.0), if !self.app_lang_vi { Color32::WHITE } else { self.text_color });
                    let active = self.license_remaining_secs.is_some();
                    ui.label(RichText::new(if self.app_lang_vi {
                        if active { "CHÌA KHÓA: ĐANG HOẠT ĐỘNG" } else { "CHÌA KHÓA: CHƯA KÍCH HOẠT" }
                    } else if active { "KEY: ACTIVE" } else { "KEY: NOT ACTIVATED" }).strong().color(self.text_color));
                    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                    let offset = if self.app_lang_vi { 7 * 3600 } else { 24 * 3600 - 5 * 3600 };
                    let t = (secs + offset) % 86400;
                    ui.label(RichText::new(format!("{} {:02}:{:02}:{:02}", if self.app_lang_vi { "Giờ VN" } else { "US Time" }, t / 3600, (t % 3600) / 60, t % 60)).color(self.text_color));
                });
            });
            ui.add_space(4.0);
        });

        // 2. BOTTOM LOG PANEL (đã ẩn theo yêu cầu)

        // 3. LEFT SIDEBAR
        egui::SidePanel::left("left_sidebar").exact_width(185.0).show(ctx, |ui| {
            self.paint_wallpaper(ui);
            ui.add_space(6.0);
            let vi = self.app_lang_vi;
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                ui.label(RichText::new(if vi { "TỔNG QUAN" } else { "OVERVIEW" }).size(11.0).strong().color(self.text_color));
                ui.selectable_value(&mut self.active_tab, ActiveTab::Home, if vi { "🏠 Trang chủ" } else { "🏠 Home" });
                ui.add_space(8.0);

                ui.label(RichText::new(if vi { "TIỆN ÍCH TREO MÁY" } else { "UTILITIES" }).size(11.0).strong().color(self.text_color));
                ui.selectable_value(&mut self.active_tab, ActiveTab::MusicAfk, if vi { "🎵 Nghe nhạc (Link)" } else { "🎵 Music (Link)" });
                ui.selectable_value(&mut self.active_tab, ActiveTab::YoutubeVideo, if vi { "📺 Xem Video (YouTube)" } else { "📺 YouTube Video" });
                ui.selectable_value(&mut self.active_tab, ActiveTab::SocialWeb, if vi { "🌐 Mạng xã hội & Web" } else { "🌐 Social & Web" });
                ui.selectable_value(&mut self.active_tab, ActiveTab::AntiAfk, "⏰ Anti-AFK");
                ui.selectable_value(&mut self.active_tab, ActiveTab::AiChat, "🤖 AI");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Launcher, "🎮 Roblox");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Lag, if vi { "⚡ Giảm lag" } else { "⚡ Reduce lag" });
                ui.add_space(8.0);

                ui.label(RichText::new(if vi { "GIAO DIỆN" } else { "APPEARANCE" }).size(11.0).strong().color(self.text_color));
                ui.selectable_value(&mut self.active_tab, ActiveTab::Theme, if vi { "🎨 Giao diện" } else { "🎨 Theme" });
                ui.selectable_value(&mut self.active_tab, ActiveTab::Settings, if vi { "⚙ Cài đặt" } else { "⚙ Settings" });
            });
        });

        // 4. CENTRAL PANEL
        egui::CentralPanel::default().show(ctx, |ui| {
            self.paint_wallpaper(ui);
            egui::Frame::none()
                .stroke(Stroke::new(1.5_f32, self.border_color))
                .fill(self.panel_background())
                .rounding(8.0)
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    match self.active_tab {
                        ActiveTab::Home => {
                            let vi = self.app_lang_vi;
                            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                                let width = ui.available_width();
                                let gap = 12.0;
                                let card_fill = self.panel_background();
                                let accent = self.border_color;
                                let text = self.text_color;
                                // Header
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(if vi { "TỔNG QUAN HỆ THỐNG" } else { "SYSTEM OVERVIEW" }).size(24.0).strong().color(accent));
                                        ui.label(RichText::new(if vi { "Theo dõi hiệu năng và tình trạng hoạt động của máy tính." } else { "Monitor performance and system status." }).color(text));
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button(if self.sys_paused { if vi { "▶ Tiếp tục" } else { "▶ Resume" } } else if vi { "⏸ Tạm dừng" } else { "⏸ Pause" }).clicked() {
                                            self.sys_paused = !self.sys_paused;
                                        }
                                        if ui.button(if vi { "↻ Làm mới" } else { "↻ Refresh" }).clicked() {
                                            self.sys_paused = false;
                                            self.sys_prev_cpu = None;
                                            self.sys_prev_net = None;
                                            self.sys_last_sample = Instant::now() - Duration::from_secs(10);
                                        }
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(if self.sys_paused { if vi { "● Đã tạm dừng" } else { "● Paused" } } else if vi { "● Đang giám sát" } else { "● Monitoring" }).strong().color(accent));
                                            ui.label(RichText::new(format!("{}: {}s", if vi { "Cập nhật" } else { "Updated" }, self.sys_last_sample.elapsed().as_secs())).size(11.0).color(text));
                                        });
                                    });
                                });
                                ui.add_space(12.0);
                                // 5 overview cards, responsive columns, equal size per row
                                let cols = if width >= 1120.0 { 5 } else if width >= 720.0 { 3 } else if width >= 460.0 { 2 } else { 1 };
                                let card_w = ((width - gap * (cols - 1) as f32) / cols as f32).max(180.0);
                                let ram = system_ram();
                                let fmt_speed = |kbs: f64| if kbs >= 1024.0 { format!("{:.2} MB/s", kbs / 1024.0) } else { format!("{:.0} KB/s", kbs) };
                                for row_start in (0..5).step_by(cols) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for idx in row_start..(row_start + cols).min(5) {
                                            ui.allocate_ui_with_layout(egui::vec2(card_w, 168.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                                egui::Frame::none().fill(card_fill).stroke(Stroke::new(1.2_f32, accent)).rounding(14.0).inner_margin(14.0).show(ui, |ui| {
                                                    ui.set_width((card_w - 28.0).max(150.0));
                                                    ui.set_height(140.0);
                                                    match idx {
                                                        0 => {
                                                            ui.label(RichText::new("CPU").strong().color(accent));
                                                            ui.label(RichText::new(self.sys_cpu_pct.map(|v| format!("{:.0}%", v)).unwrap_or_else(|| if vi { "Đang tải...".into() } else { "Loading...".into() })).size(28.0).strong().color(text));
                                                            ui.label(RichText::new(win_utils::cpu_name()).size(10.0).color(text));
                                                            ui.add(egui::ProgressBar::new((self.sys_cpu_pct.unwrap_or(0.0) / 100.0) as f32).desired_width(ui.available_width()));
                                                            ui.label(RichText::new(if vi { "Đang hoạt động" } else { "Active" }).size(11.0).color(text));
                                                        }
                                                        1 => {
                                                            ui.label(RichText::new("RAM").strong().color(accent));
                                                            if let Some((used, total)) = ram {
                                                                let pct = if total > 0 { used as f64 * 100.0 / total as f64 } else { 0.0 };
                                                                ui.label(RichText::new(format!("{:.1} / {:.1} GB", used as f64 / 1e9, total as f64 / 1e9)).size(22.0).strong().color(text));
                                                                ui.label(RichText::new(format!("{:.0}% · {} {:.1} GB", pct, if vi { "khả dụng" } else { "available" }, total.saturating_sub(used) as f64 / 1e9)).color(text));
                                                                ui.add(egui::ProgressBar::new((pct / 100.0) as f32).desired_width(ui.available_width()));
                                                            } else { ui.label("N/A"); }
                                                        }
                                                        2 => {
                                                            ui.label(RichText::new(if vi { "Ổ CỨNG" } else { "DISK" }).strong().color(accent));
                                                            if self.sys_disks.is_empty() {
                                                                ui.label(if vi { "Đang tải..." } else { "Loading..." });
                                                            } else {
                                                                for (label, used, total) in self.sys_disks.iter().take(3) {
                                                                    let pct = if *total > 0 { *used as f64 * 100.0 / *total as f64 } else { 0.0 };
                                                                    ui.label(RichText::new(format!("{}  {:.0} / {:.0} GB ({:.0}%)", label, *used as f64 / 1e9, *total as f64 / 1e9, pct)).size(12.0).color(text));
                                                                    ui.add(egui::ProgressBar::new((pct / 100.0) as f32).desired_width(ui.available_width()).desired_height(8.0));
                                                                }
                                                                if self.sys_disks.len() > 3 { ui.label(RichText::new(format!("+{} {}", self.sys_disks.len() - 3, if vi { "ổ khác" } else { "more drives" })).size(11.0).color(text)); }
                                                            }
                                                        }
                                                        3 => {
                                                            ui.label(RichText::new(if vi { "MẠNG" } else { "NETWORK" }).strong().color(accent));
                                                            ui.label(RichText::new(if vi { "TẢI XUỐNG" } else { "DOWNLOAD" }).size(11.0).color(text));
                                                            ui.label(RichText::new(format!("↓ {}", fmt_speed(self.sys_down_kbs))).size(20.0).strong().color(text));
                                                            ui.label(RichText::new(if vi { "TẢI LÊN" } else { "UPLOAD" }).size(11.0).color(text));
                                                            ui.label(RichText::new(format!("↑ {}", fmt_speed(self.sys_up_kbs))).size(20.0).strong().color(text));
                                                        }
                                                        _ => {
                                                            ui.label(RichText::new("PING").strong().color(accent));
                                                            ui.label(RichText::new(self.net_latency_ms.map(|v| format!("{} ms", v)).unwrap_or_else(|| if vi { "Đang đo...".into() } else { "Measuring...".into() })).size(28.0).strong().color(text));
                                                            ui.label(RichText::new(match self.net_latency_ms { Some(v) if v < 80 => if vi { "● Kết nối tốt" } else { "● Good connection" }, Some(_) => if vi { "● Kết nối chậm" } else { "● Slow connection" }, None => if vi { "● Đang kiểm tra" } else { "● Checking" } }).color(text));
                                                        }
                                                    }
                                                });
                                            });
                                        }
                                    });
                                    ui.add_space(gap);
                                }
                                // Charts 2x2
                                let cpu_hist: Vec<f32> = self.sys_history.iter().map(|h| h.0).collect();
                                let ram_hist: Vec<f32> = self.sys_history.iter().map(|h| h.1).collect();
                                let down_hist: Vec<f32> = self.sys_history.iter().map(|h| h.2).collect();
                                let up_hist: Vec<f32> = self.sys_history.iter().map(|h| h.3).collect();
                                let ping_hist: Vec<f32> = self.sys_history.iter().map(|h| h.4).collect();
                                let chart_cols = if width >= 760.0 { 2 } else { 1 };
                                let chart_w = ((width - gap * (chart_cols - 1) as f32) / chart_cols as f32).max(260.0);
                                let ram_sub = ram.map(|(u, t)| format!("{:.1} / {:.1} GB · 60s", u as f64 / 1e9, t as f64 / 1e9)).unwrap_or_else(|| "60s".into());
                                for row in 0..2 {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for col in 0..chart_cols {
                                            let n = row * chart_cols + col;
                                            if n >= 4 { break; }
                                            ui.allocate_ui_with_layout(egui::vec2(chart_w, 190.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                                match n {
                                                    0 => self.sys_chart(ui, if vi { "Hiệu năng CPU" } else { "CPU Performance" }, if vi { "60 giây gần nhất" } else { "Last 60 seconds" }, &cpu_hist, None, 100.0, "%", vi, chart_w),
                                                    1 => self.sys_chart(ui, if vi { "Sử dụng RAM" } else { "Memory Usage" }, &ram_sub, &ram_hist, None, 100.0, "%", vi, chart_w),
                                                    2 => self.sys_chart(ui, if vi { "Mạng" } else { "Network" }, if vi { "60 giây gần nhất" } else { "Last 60 seconds" }, &down_hist, Some(&up_hist), 1.0, "KB/s", vi, chart_w),
                                                    _ => self.sys_chart(ui, if vi { "Độ trễ mạng" } else { "Ping Latency" }, if vi { "60 giây gần nhất" } else { "Last 60 seconds" }, &ping_hist, None, 1.0, "ms", vi, chart_w),
                                                }
                                            });
                                        }
                                    });
                                    ui.add_space(gap);
                                }
                                // System information
                                ui.label(RichText::new(if vi { "THÔNG TIN HỆ THỐNG" } else { "SYSTEM INFORMATION" }).size(16.0).strong().color(accent));
                                ui.add_space(6.0);
                                let info: Vec<(String, String)> = vec![
                                    (if vi { "Tên máy".into() } else { "Computer".into() }, std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".into())),
                                    (if vi { "Hệ điều hành".into() } else { "Operating system".into() }, "Windows".into()),
                                    (if vi { "Kiến trúc".into() } else { "Architecture".into() }, std::env::consts::ARCH.into()),
                                    ("CPU".into(), win_utils::cpu_name()),
                                    (if vi { "Tổng RAM".into() } else { "Total RAM".into() }, ram.map(|(_, t)| format!("{:.1} GB", t as f64 / 1e9)).unwrap_or_else(|| "N/A".into())),
                                    (if vi { "Trạng thái mạng".into() } else { "Network status".into() }, self.net_latency_ms.map(|v| format!("{} ms", v)).unwrap_or_else(|| if vi { "Đang đo...".into() } else { "Measuring...".into() })),
                                ];
                                let info_cols = if width >= 900.0 { 3 } else { 2 };
                                let info_w = ((width - gap * (info_cols - 1) as f32) / info_cols as f32).max(200.0);
                                for chunk in info.chunks(info_cols) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for (label, value) in chunk {
                                            ui.allocate_ui_with_layout(egui::vec2(info_w, 72.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                                egui::Frame::none().fill(card_fill).stroke(Stroke::new(1.0_f32, accent)).rounding(12.0).inner_margin(12.0).show(ui, |ui| {
                                                    ui.set_width((info_w - 24.0).max(160.0));
                                                    ui.set_height(48.0);
                                                    ui.label(RichText::new(label).size(11.0).strong().color(accent));
                                                    ui.label(RichText::new(value).color(text));
                                                });
                                            });
                                        }
                                    });
                                    ui.add_space(gap);
                                }
                                // TANKA information
                                egui::Frame::none().fill(card_fill).stroke(Stroke::new(1.2_f32, accent)).rounding(14.0).inner_margin(16.0).show(ui, |ui| {
                                    ui.set_width((width - 32.0).max(240.0));
                                    ui.horizontal(|ui| {
                                        if let Some(logo) = &self.logo_texture {
                                            ui.add(egui::Image::new(logo).fit_to_exact_size(egui::vec2(72.0, 72.0)));
                                        }
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new("TANKA").size(26.0).strong().color(accent));
                                            ui.label(RichText::new(if vi { "Ứng dụng máy tính" } else { "Desktop Application" }).strong().color(text));
                                            ui.label(RichText::new(if vi { "Ứng dụng tiện ích và giám sát hệ thống." } else { "A personal utility and system monitoring application." }).color(text));
                                            ui.label(RichText::new("DEVELOPED BY  Yanfeii_9999").strong().color(text));
                                            ui.label(RichText::new(format!("Version: {}  ·  Windows {}  ·  {}: {}", env!("CARGO_PKG_VERSION"), std::env::consts::ARCH, if vi { "Bản quyền" } else { "License" }, self.license_remaining_secs.map(|secs| format_key_remaining(secs, vi)).unwrap_or_else(|| if vi { "Chưa kích hoạt".into() } else { "Not activated".into() }))).color(text));
                                            ui.label(RichText::new(if vi { "© 2026 Yanfeii_9999 · TANKA. Mọi quyền được bảo lưu." } else { "© 2026 Yanfeii_9999 · TANKA. All rights reserved." }).size(11.0).color(text));
                                        });
                                    });
                                });
                                ui.add_space(14.0);
                                ui.label(RichText::new(if vi { "TÍNH NĂNG TANKA" } else { "TANKA FEATURES" }).size(16.0).strong().color(accent));
                                ui.add_space(6.0);
                                let features: Vec<(&str, String, String, ActiveTab)> = vec![
                                    ("🎮", "Roblox".into(), if vi { "Quản lý và vào game".into() } else { "Manage and launch accounts".into() }, ActiveTab::Launcher),
                                    ("⚡", if vi { "Giảm lag".into() } else { "Reduce lag".into() }, if vi { "Tối ưu RAM và CPU".into() } else { "Optimize RAM and CPU".into() }, ActiveTab::Lag),
                                    ("🤖", "AI".into(), if vi { "Trợ lý trong ứng dụng".into() } else { "In-app assistant".into() }, ActiveTab::AiChat),
                                    ("♫", if vi { "Nghe nhạc".into() } else { "Music".into() }, if vi { "Danh sách và trình phát".into() } else { "Playlist and player".into() }, ActiveTab::MusicAfk),
                                    ("🎨", if vi { "Giao diện".into() } else { "Theme".into() }, if vi { "Theme và hiệu ứng".into() } else { "Themes and effects".into() }, ActiveTab::Theme),
                                    ("▶", if vi { "Xem Video".into() } else { "Video".into() }, "YouTube".into(), ActiveTab::YoutubeVideo),
                                    ("🌐", if vi { "Mạng xã hội & Web".into() } else { "Social & Web".into() }, if vi { "Truy cập nhanh".into() } else { "Quick access".into() }, ActiveTab::SocialWeb),
                                ];
                                let feat_cols = if width >= 900.0 { 4 } else if width >= 560.0 { 2 } else { 1 };
                                let feat_w = ((width - gap * (feat_cols - 1) as f32) / feat_cols as f32).max(200.0);
                                let mut chosen: Option<ActiveTab> = None;
                                for chunk in features.chunks(feat_cols) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for (icon, name, desc, tab) in chunk {
                                            ui.allocate_ui_with_layout(egui::vec2(feat_w, 86.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                                if ui.add_sized([feat_w, 74.0], egui::Button::new(RichText::new(format!("{}  {}\n{}", icon, name, desc)).color(text))).clicked() {
                                                    chosen = Some(match tab {
                                                        ActiveTab::Launcher => ActiveTab::Launcher,
                                                        ActiveTab::Lag => ActiveTab::Lag,
                                                        ActiveTab::AiChat => ActiveTab::AiChat,
                                                        ActiveTab::MusicAfk => ActiveTab::MusicAfk,
                                                        ActiveTab::Theme => ActiveTab::Theme,
                                                        ActiveTab::YoutubeVideo => ActiveTab::YoutubeVideo,
                                                        _ => ActiveTab::SocialWeb,
                                                    });
                                                }
                                            });
                                        }
                                    });
                                    ui.add_space(gap);
                                }
                                if let Some(tab) = chosen { self.active_tab = tab; }
                            });
                        },
                        ActiveTab::Lag => self.ui_lag(ui),
                        ActiveTab::Launcher => self.ui_launcher(ui, ctx),
                        ActiveTab::MusicAfk => self.ui_music_afk(ui),
                        ActiveTab::YoutubeVideo => self.ui_youtube_video(ui),
                        ActiveTab::SocialWeb => self.ui_social_web(ui),
                        ActiveTab::AntiAfk => self.ui_anti_afk(ui),
                        ActiveTab::AiChat => self.ui_ai_chat(ui, ctx),
                        ActiveTab::Theme => self.ui_theme(ui),
                        ActiveTab::Settings => self.ui_settings(ui),
                    }
                });
        });

        self.effect_state.update_and_draw(
            ctx,
            self.bg_effect,
            self.animate_effect,
            self.draw_border_decor,
            self.rgb_border,
            self.border_color,
        );
    }
}

impl LauncherApp {
    fn ui_lag(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(ui.available_width());
        let vi = self.app_lang_vi;
        ui.label(RichText::new(if vi { "Giảm lag" } else { "Reduce lag" }).size(20.0).strong().color(self.border_color));
        if ui.button(if vi { "Tối ưu treo máy (RAM/CPU)" } else { "Optimize RAM/CPU" }).clicked() { let c = optimize_roblox_processes(); self.push_log(format!("[TỐI ƯU] {} tiến trình", c)); }
        if ui.button(if vi { "Chống giật lag" } else { "Anti-lag" }).clicked() { let c = optimize_roblox_processes(); self.push_log(format!("[CHỐNG LAG] {} tiến trình", c)); }
        if ui.button(if vi { "Xoá tác vụ chạy ngầm" } else { "Kill background tasks" }).clicked() { let c = kill_background_tasks(); self.push_log(format!("[CHẠY NGẦM] Đã xoá {}", c)); }
        if ui.button(if vi { "Tối ưu tăng tốc game" } else { "Boost game speed" }).clicked() { let c = boost_game_speed(); self.push_log(format!("[TĂNG TỐC] {} tiến trình", c)); }
        if ui.button(if vi { "Làm sạch RAM" } else { "Clean RAM" }).clicked() { let c = clean_ram(); self.push_log(format!("[RAM] {} tiến trình", c)); }
        ui.add_space(12.0);
        ui.label(RichText::new(if vi { "NHẬT KÝ GIẢM LAG" } else { "LAG LOG" }).strong().color(self.border_color));
        egui::ScrollArea::vertical().max_height(220.0).stick_to_bottom(true).show(ui, |ui| {
            for line in self.logs.iter().filter(|l| l.contains("[TỐI ƯU]") || l.contains("[CHỐNG LAG]") || l.contains("[CHẠY NGẦM]") || l.contains("[TĂNG TỐC]") || l.contains("[RAM]")) { ui.label(line); }
        });
    }
    fn ui_launcher(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let vi = self.app_lang_vi;
        ui.label(RichText::new(if vi { "Khởi chạy nhiều cửa sổ Roblox" } else { "Launch Multiple Roblox Windows" }).size(14.0).strong());
        ui.separator();

        ui.horizontal(|ui| {
            ui.label(if vi { "ID địa điểm:" } else { "Place ID:" });
            ui.add(egui::TextEdit::singleline(&mut self.config.last_place_id).desired_width(120.0));
            ui.label(if vi { "ID máy chủ (tùy chọn):" } else { "Job ID (optional):" });
            ui.add(egui::TextEdit::singleline(&mut self.config.last_job_id).desired_width(180.0));
        });

        ui.add_space(8.0);

        ui.horizontal(|ui| {
            if ui.button(if vi { "Thêm tài khoản" } else { "Add Account" }).clicked() {
                self.push_log("[TANKA] Mở đăng nhập Roblox (nhớ bật Proton VPN trước)...");
                let tx = self.tx.clone();
                let ctx_clone = ctx.clone();
                std::thread::spawn(move || {
                    let result = login_webview::open_login_window(None)
                        .ok_or_else(|| "Cửa sổ đăng nhập đã đóng trước khi lấy được cookie.".to_string())
                        .and_then(|cookie| {
                            roblox_api::fetch_authenticated_user(&cookie, None)
                                .map(|user| (cookie, user))
                        })
                        .and_then(|(cookie, user)| {
                            dpapi_encrypt(&cookie).map(|encrypted_cookie| Account {
                                user_id: user.id,
                                username: user.name,
                                encrypted_cookie,
                            })
                        });
                    let _ = tx.send(UiMessage::AccountAdded(result));
                    ctx_clone.request_repaint();
                });
            }

            if ui.button(if vi { "Vào game" } else { "Play" }).clicked() {
                let targets: Vec<Account> = self
                    .config
                    .accounts
                    .iter()
                    .filter(|a| self.selected_ids.contains(&a.user_id))
                    .cloned()
                    .collect();

                if targets.is_empty() {
                    self.push_log("[CẢNH BÁO] Vui lòng tick chọn ít nhất một tài khoản!");
                } else {
                    let _ = save_config(&self.config);
                    let place_id = self.config.last_place_id.clone();
                    let job_id = self.config.last_job_id.clone();
                    let tx = self.tx.clone();
                    let ctx_clone = ctx.clone();

                    self.push_log(format!("[LAUNCH] Đang khởi chạy {} tài khoản...", targets.len()));
                    std::thread::spawn(move || {
                        for (i, acc) in targets.into_iter().enumerate() {
                            if i > 0 {
                                std::thread::sleep(std::time::Duration::from_secs(2));
                            }
                            let before: HashSet<u32> = roblox_pids().into_iter().collect();
                            let user_id = acc.user_id;
                            let res = dpapi_decrypt(&acc.encrypted_cookie).and_then(|cookie| {
                                roblox_api::launch_roblox(&cookie, &place_id, &job_id)
                                    .map(|_| acc.username)
                            });
                            if res.is_ok() {
                                for _ in 0..50 {
                                    if let Some(pid) = roblox_pids().into_iter().find(|pid| !before.contains(pid)) {
                                        let _ = tx.send(UiMessage::AccountPid(user_id, pid));
                                        break;
                                    }
                                    std::thread::sleep(std::time::Duration::from_millis(200));
                                }
                            }
                            let _ = tx.send(UiMessage::LaunchResult(res));
                            ctx_clone.request_repaint();
                        }
                    });
                }
            }

            if self.active_tab == ActiveTab::Lag && ui.button(if vi { "Tối ưu treo máy (RAM/CPU)" } else { "Optimize RAM/CPU" }).clicked() {
                let count = optimize_roblox_processes();
                self.push_log(format!("[TỐI ƯU] Đã tối ưu {} tiến trình RobloxPlayerBeta.exe", count));
            }
            if self.active_tab == ActiveTab::Lag && ui.button(if vi { "Chống gây lag" } else { "Anti-lag" }).clicked() {
                let count = optimize_roblox_processes();
                let cleaned = clean_ram();
                self.push_log(format!("[CHỐNG LAG] Đã tối ưu {} tiến trình, làm sạch RAM {} tiến trình", count, cleaned));
            }
            if self.active_tab == ActiveTab::Lag && ui.button(if vi { "Xoá tác vụ chạy ngầm" } else { "Kill background tasks" }).clicked() {
                let count = kill_background_tasks();
                self.push_log(format!("[CHẠY NGẦM] Đã xoá {} tác vụ chạy ngầm", count));
            }
            if self.active_tab == ActiveTab::Lag && ui.button(if vi { "Tối ưu tăng tốc game" } else { "Boost game speed" }).clicked() {
                let count = boost_game_speed();
                self.push_log(format!("[TĂNG TỐC] Đã tăng ưu tiên CPU cho {} tiến trình Roblox", count));
            }
            if self.active_tab == ActiveTab::Lag && ui.button(if vi { "Làm sạch RAM" } else { "Clean RAM" }).clicked() {
                let count = clean_ram();
                self.push_log(format!("[RAM] Đã làm sạch RAM {} tiến trình Roblox", count));
            }
        });

        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(if vi { "Danh sách tài khoản:" } else { "Account List:" }).strong());
            if ui.small_button(if vi { "Chọn tất cả" } else { "Select All" }).clicked() {
                for acc in &self.config.accounts {
                    self.selected_ids.insert(acc.user_id);
                }
            }
            if ui.small_button(if vi { "Bỏ chọn" } else { "Deselect" }).clicked() {
                self.selected_ids.clear();
            }
            let selected_count = self
                .config
                .accounts
                .iter()
                .filter(|account| self.selected_ids.contains(&account.user_id))
                .count();
            if ui
                .add_enabled(
                    selected_count > 0,
                    egui::Button::new(if vi { "Xóa đã chọn" } else { "Delete Selected" }),
                )
                .clicked()
            {
                self.confirm_delete_selected = true;
            }
        });

        ui.add_space(6.0);
        if self.last_stats_refresh.elapsed() >= Duration::from_secs(1) {
            self.last_stats_refresh = Instant::now();
            {
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let start = Instant::now();
                    let ms = std::net::TcpStream::connect_timeout(
                        &"1.1.1.1:443".parse().unwrap(),
                        Duration::from_millis(1500),
                    )
                    .ok()
                    .map(|_| start.elapsed().as_millis() as u64);
                    let _ = tx.send(UiMessage::Latency(ms));
                });
            }
            let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
            let mut rows = Vec::new();
            for acc in &self.config.accounts {
                if let Some(&pid) = self.account_pids.get(&acc.user_id) {
                    if let Some(st) = process_stats(pid) {
                        let (cpu_pct, disk_bps, net_bps) = match self.proc_prev.get(&pid) {
                            Some((prev, at)) => {
                                let secs = at.elapsed().as_secs_f64().max(0.001);
                                let cpu = (st.cpu_time_100ns.saturating_sub(prev.cpu_time_100ns) as f64 / 10_000_000.0) / secs / cores * 100.0;
                                let disk = st.disk_bytes.saturating_sub(prev.disk_bytes) as f64 / secs;
                                let net = st.net_bytes.saturating_sub(prev.net_bytes) as f64 / secs;
                                (cpu, disk, net)
                            }
                            None => (0.0, 0.0, 0.0),
                        };
                        self.proc_prev.insert(pid, (st.clone(), Instant::now()));
                        rows.push((acc.username.clone(), pid, st.ram_bytes, cpu_pct, st.disk_bytes, disk_bps, st.net_bytes, net_bps));
                    }
                }
            }
            self.proc_rows = rows;
        }
        {
            let border = self.border_color;
            let cell = |ui: &mut egui::Ui, width: f32, text: String, strong: bool| {
                egui::Frame::none()
                    .stroke(egui::Stroke::new(1.0_f32, border))
                    .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                    .show(ui, |ui| {
                        ui.set_min_width(width);
                        ui.set_min_height(18.0);
                        if strong { ui.strong(text); } else { ui.label(text); }
                    });
            };
            egui::Grid::new("account_stats_grid").spacing(egui::vec2(0.0, 0.0)).num_columns(7).show(ui, |ui| {
                cell(ui, 95.0, if vi { "Tick chọn acc".into() } else { "Select".into() }, true);
                cell(ui, 230.0, if vi { "Tài khoản".into() } else { "Account".into() }, true);
                cell(ui, 75.0, if vi { "Số CPU".into() } else { "CPU".into() }, true);
                cell(ui, 75.0, if vi { "Số RAM".into() } else { "RAM".into() }, true);
                cell(ui, 110.0, if vi { "Tốc độ ổ cứng".into() } else { "Disk speed".into() }, true);
                cell(ui, 110.0, if vi { "Tốc độ mạng".into() } else { "Network speed".into() }, true);
                cell(ui, 100.0, if vi { "Độ trễ mạng".into() } else { "Latency".into() }, true);
                ui.end_row();
                let accounts = self.config.accounts.clone();
                for acc in &accounts {
                    egui::Frame::none()
                        .stroke(egui::Stroke::new(1.0_f32, border))
                        .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                        .show(ui, |ui| {
                            ui.set_min_width(95.0);
                            ui.set_min_height(18.0);
                            let mut checked = self.selected_ids.contains(&acc.user_id);
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    self.selected_ids.insert(acc.user_id);
                                } else {
                                    self.selected_ids.remove(&acc.user_id);
                                }
                            }
                        });
                    cell(ui, 230.0, format!("{} (ID: {})", acc.username, acc.user_id), false);
                    match self.proc_rows.iter().find(|r| r.0 == acc.username) {
                        Some((_, _, ram, cpu, _, bps, _, net_bps)) => {
                            cell(ui, 75.0, format!("{:.1}%", cpu), false);
                            cell(ui, 75.0, format!("{:.2} GB", *ram as f64 / 1_073_741_824.0), false);
                            cell(ui, 110.0, format!("{:.2} MB/s", bps / 1_048_576.0), false);
                            cell(ui, 110.0, format!("{:.2} Mbps", net_bps * 8.0 / 1_000_000.0), false);
                            cell(ui, 100.0, match self.net_latency_ms { Some(ms) => format!("{} ms", ms), None => "-".into() }, false);
                        }
                        None => {
                            cell(ui, 75.0, "-".into(), false);
                            cell(ui, 75.0, "-".into(), false);
                            cell(ui, 110.0, "-".into(), false);
                            cell(ui, 110.0, "-".into(), false);
                            cell(ui, 100.0, "-".into(), false);
                        }
                    }
                    ui.end_row();
                }
            });
        }

        ui.add_space(6.0);
        egui::Frame::none()
            .fill(self.panel_background())
            .stroke(egui::Stroke::new(1.0_f32, self.border_color))
            .rounding(egui::Rounding::same(6.0))
            .inner_margin(egui::Margin::same(10.0))
            .show(ui, |ui| {
                ui.strong(if vi { "LƯU Ý KHI THÊM TÀI KHOẢN ROBLOX" } else { "NOTE BEFORE ADDING ROBLOX ACCOUNT" });
                ui.add_space(2.0);
                ui.label(if vi { "Trước khi nhấn Thêm tài khoản, vui lòng:" } else { "Before clicking Add Account, please:" });
                ui.label(if vi { "1. Mở Proton VPN, chọn máy chủ miễn phí nhanh nhất (Nhật Bản)." } else { "1. Open Proton VPN and pick the fastest free server (Japan)." });
                ui.label(if vi { "2. Vào Cài đặt > Giao thức > chọn Stealth (TCP)." } else { "2. Go to Settings > Protocol > choose Stealth (TCP)." });
                ui.label(if vi { "3. Bấm Kết nối lại, chờ hiện Được bảo vệ." } else { "3. Click Reconnect and wait until it shows Protected." });
                ui.label(if vi { "4. Sau đó nhấn Thêm tài khoản để đăng nhập Roblox." } else { "4. Then click Add Account to log in to Roblox." });
            });

        ui.add_space((ui.available_height() - 110.0).max(8.0));
        ui.label(RichText::new(if vi { "Nhật ký khởi động" } else { "Launch log" }).strong());
        egui::Frame::none()
            .fill(self.panel_background())
            .stroke(egui::Stroke::new(1.0_f32, self.border_color))
            .rounding(6.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                egui::ScrollArea::vertical().max_height(70.0).stick_to_bottom(true).show(ui, |ui| {
                    for log in &self.logs {
                        ui.label(RichText::new(log).size(12.0).color(self.text_color));
                    }
                });
            });

        if self.confirm_delete_selected {
            let mut open = true;
            let mut delete_selected = false;
            let mut cancel_delete = false;
            let selected_count = self
                .config
                .accounts
                .iter()
                .filter(|account| self.selected_ids.contains(&account.user_id))
                .count();
            egui::Window::new(if vi { "Xóa tài khoản đã chọn?" } else { "Delete selected accounts?" })
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(if vi {
                        format!("Xóa {} tài khoản khỏi danh sách đã lưu trên máy này?", selected_count)
                    } else {
                        format!("Remove {} account(s) from this device's saved list?", selected_count)
                    });
                    ui.horizontal(|ui| {
                        if ui.button(if vi { "Hủy" } else { "Cancel" }).clicked() {
                            cancel_delete = true;
                        }
                        if ui.button(if vi { "Xóa tài khoản" } else { "Delete Accounts" }).clicked() {
                            delete_selected = true;
                        }
                    });
                });

            if cancel_delete || delete_selected {
                open = false;
            }
            self.confirm_delete_selected = open;
            if delete_selected {
                let selected_ids = self.selected_ids.clone();
                self.config.accounts.retain(|account| !selected_ids.contains(&account.user_id));
                self.selected_ids.clear();
                self.confirm_delete_selected = false;
                match save_config(&self.config) {
                    Ok(()) => self.push_log(if vi {
                        format!("[TÀI KHOẢN] Đã xóa {} tài khoản khỏi danh sách.", selected_count)
                    } else {
                        format!("[ACCOUNT] Removed {} account(s) from the saved list.", selected_count)
                    }),
                    Err(error) => self.push_log(format!("[LỖI] Không lưu được danh sách tài khoản: {}", error)),
                }
            }
        }
    }

    fn ui_music_afk(&mut self, ui: &mut egui::Ui) {
        let vi = self.app_lang_vi;
        ui.add_space(6.0);
        egui::Frame::group(ui.style())
            .fill(self.panel_background())
            .stroke(Stroke::new(1.2_f32, self.border_color))
            .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.music_title_input).desired_width(260.0).hint_text(if vi { "Tên bài:" } else { "Title:" }));
                ui.add(egui::TextEdit::singleline(&mut self.music_input).desired_width(340.0).hint_text(if vi { "Link nhạc:" } else { "Music link:" }));
                if ui.button("📁").on_hover_text(if vi { "Chọn tệp" } else { "Browse" }).on_hover_text(if vi { "Chọn tệp nhạc trên máy hoặc kéo tệp vào cửa sổ" } else { "Select audio file or drag into window" }).clicked() {
                    if let Some(path) = win_utils::choose_music_file() {
                        self.music_input = path;
                        if self.music_title_input.is_empty() {
                            self.music_title_input = std::path::Path::new(&self.music_input)
                                .file_stem().unwrap_or_default().to_string_lossy().to_string();
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button(if vi { "Thêm vào danh sách" } else { "Add to list" }).clicked() {
                    if let Some(idx) = self.music.add_track(&self.music_title_input, &self.music_input) {
                        self.music.current_idx = idx;
                        self.music.selected_idx = Some(idx);
                        self.music.play_current();
                    }
                    self.music_title_input.clear();
                    self.music_input.clear();
                }
                let del_btn = egui::Button::new(RichText::new("🗑").color(self.text_color))
                    .stroke(Stroke::new(1.2_f32, Color32::from_rgb(239, 68, 68)));
                if ui.add(del_btn).clicked() {
                    if let Some(idx) = self.music.selected_idx {
                        if idx < self.music.playlist.len() {
                            if self.music.is_playing && self.music.current_idx == idx { self.music.stop(); }
                            self.music.playlist.remove(idx);
                            if self.music.current_idx > idx { self.music.current_idx -= 1; }
                            if self.music.current_idx >= self.music.playlist.len() {
                                self.music.current_idx = self.music.playlist.len().saturating_sub(1);
                            }
                            self.music.selected_idx = None;
                            self.music.save_playlist();
                        }
                    }
                }
                let mut auto_loop = self.music.auto_loop;
                if ui.checkbox(&mut auto_loop, "🔁").on_hover_text(if vi { "Tự lặp / chuyển bài" } else { "Repeat / next" }).changed() {
                    self.music.set_auto_loop(auto_loop);
                }
            });
            });

        ui.add_space(6.0);
        let mut remove_music_index: Option<usize> = None;
        let mut play_music_index: Option<usize> = None;
        let playlist_width = (ui.available_width() - 12.0).max(520.0);
        let row_gap = 0.0;
        let index_width = 95.0;
        let title_width = 210.0;
        let source_width = 132.0;
        let remove_width = 42.0;
        let link_width = (playlist_width - index_width - title_width - source_width - remove_width - row_gap * 4.0).max(120.0);
        egui::Frame::none()
            .fill(self.panel_background())
            .stroke(Stroke::new(1.0_f32, self.border_color))
            .rounding(6.0)
            .inner_margin(6.0)
            .show(ui, |ui| {
                ui.set_min_width(playlist_width);
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_sized([index_width, 24.0], egui::Label::new(RichText::new(if vi { "Tick chọn bài" } else { "Select" }).strong()));
                        ui.add_sized([title_width, 24.0], egui::Label::new(RichText::new(if vi { "Tên bài hát" } else { "Track title" }).strong()));
                        ui.add_sized([source_width, 24.0], egui::Label::new(RichText::new(if vi { "Nguồn phát" } else { "Source" }).strong()));
                        ui.add_sized([link_width, 24.0], egui::Label::new(RichText::new(if vi { "Link / Đường dẫn âm thanh" } else { "Link / Audio path" }).strong()));
                        ui.add_sized([remove_width, 24.0], egui::Label::new(RichText::new(if vi { "Xóa" } else { "Remove" }).strong()));
                    });
                    {
                        let top = ui.min_rect().top();
                        let mut x = ui.min_rect().left();
                        for w in [index_width, title_width, source_width, link_width, remove_width] {
                            ui.painter().rect_stroke(
                                egui::Rect::from_min_size(egui::pos2(x, top), egui::vec2(w, 24.0)),
                                egui::Rounding::ZERO,
                                Stroke::new(1.0_f32, self.border_color),
                            );
                            x += w + row_gap;
                        }
                    }

                    for i in 0..self.music.playlist.len() {
                        let track = &self.music.playlist[i];
                        let is_cur = self.music.is_playing && i == self.music.current_idx;
                        let is_sel = self.music.selected_idx == Some(i);
                        let idx_text = if is_cur { "▶".to_string() } else { (i + 1).to_string() };
                        let row_height = 30.0;
                        let (row_rect, row_response) = ui.allocate_exact_size(
                            egui::vec2(playlist_width, row_height),
                            egui::Sense::click(),
                        );
                        let row_tint = if is_sel {
                            0.24
                        } else if i % 2 == 0 {
                            0.10
                        } else {
                            0.04
                        };
                        ui.painter().rect_filled(
                            row_rect,
                            egui::Rounding::same(5.0),
                            self.border_color.linear_multiply(row_tint),
                        );
                        if is_sel {
                            ui.painter().rect_stroke(
                                row_rect,
                                egui::Rounding::same(5.0),
                                Stroke::new(1.0_f32, self.border_color),
                            );
                        }
                        let mut row_clicked = row_response.clicked();
                        if row_clicked {
                            self.music.selected_idx = Some(i);
                            play_music_index = Some(i);
                        }

                        {
                            let mut bx = row_rect.left();
                            for w in [index_width, title_width, source_width, link_width, remove_width] {
                                ui.painter().rect_stroke(
                                    egui::Rect::from_min_size(egui::pos2(bx, row_rect.top()), egui::vec2(w, row_height)),
                                    egui::Rounding::ZERO,
                                    Stroke::new(1.0_f32, self.border_color),
                                );
                                bx += w + row_gap;
                            }
                        }
                        let mut cell_x = row_rect.left();
                        let cell_rect = |x: f32, width: f32| {
                            egui::Rect::from_min_size(
                                egui::pos2(x, row_rect.top()),
                                egui::vec2(width, row_height),
                            )
                        };
                        let mut ticked = is_sel;
                        let response = ui.put(
                            cell_rect(cell_x, index_width),
                            egui::Checkbox::new(&mut ticked, idx_text),
                        );
                        if response.changed() && ticked {
                            self.music.selected_idx = Some(i);
                        }
                        row_clicked |= response.clicked();
                        cell_x += index_width + row_gap;

                        let title_rt = if is_cur {
                            RichText::new(&track.title).color(self.text_color).strong()
                        } else {
                            RichText::new(&track.title)
                        };
                        let response = ui.put(
                            cell_rect(cell_x, title_width),
                            egui::Label::new(title_rt)
                                .sense(egui::Sense::click())
                                .truncate(),
                        );
                        row_clicked |= response.clicked();
                        cell_x += title_width + row_gap;

                        let source = if !vi && track.source == "Tệp cục bộ" { "Local File" } else { &track.source };
                        let response = ui.put(
                            cell_rect(cell_x, source_width),
                            egui::Label::new(source)
                                .sense(egui::Sense::click())
                                .truncate(),
                        );
                        row_clicked |= response.clicked();
                        cell_x += source_width + row_gap;
                        let response = ui.put(
                            cell_rect(cell_x, link_width),
                            egui::Label::new(&track.raw_url)
                                .sense(egui::Sense::click())
                                .truncate(),
                        );
                        row_clicked |= response.clicked();
                        cell_x += link_width + row_gap;

                        let remove_rect = cell_rect(cell_x, remove_width);
                        let remove_button = ui.put(remove_rect, egui::Button::new(""));
                        let center = remove_button.rect.center();
                        let x_color = Color32::from_rgb(239, 68, 68);
                        let x_half = egui::vec2(4.0, 4.0);
                        ui.painter().line_segment(
                            [center - x_half, center + x_half],
                            Stroke::new(1.6_f32, x_color),
                        );
                        ui.painter().line_segment(
                            [center + egui::vec2(-x_half.x, x_half.y), center + egui::vec2(x_half.x, -x_half.y)],
                            Stroke::new(1.6_f32, x_color),
                        );
                        if remove_button.on_hover_text(if vi { "Xóa bài khỏi danh sách" } else { "Remove from playlist" }).clicked() {
                            remove_music_index = Some(i);
                        }
                        if row_clicked {
                            self.music.selected_idx = Some(i);
                            play_music_index = Some(i);
                        }
                    }
                });
                if let Some(index) = remove_music_index {
                    if index < self.music.playlist.len() {
                        if self.music.is_playing && self.music.current_idx == index { self.music.stop(); }
                        self.music.playlist.remove(index);
                        if self.music.current_idx > index { self.music.current_idx -= 1; }
                        if self.music.current_idx >= self.music.playlist.len() { self.music.current_idx = self.music.playlist.len().saturating_sub(1); }
                        self.music.selected_idx = None;
                        self.music.save_playlist();
                    }
                } else if let Some(index) = play_music_index {
                    if index < self.music.playlist.len() {
                        self.music.current_idx = index;
                        self.music.selected_idx = Some(index);
                        self.music.play_current();
                    }
                }
            });

        ui.add_space(4.0);
        egui::Frame::none()
            .fill(self.panel_background())
            .stroke(Stroke::new(1.2_f32, self.border_color))
            .rounding(12.0)
            .inner_margin(egui::Margin::symmetric(18.0, 12.0))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_max_height(110.0);
                let track_name = self.music.playlist.get(self.music.current_idx).map(|t| t.title.clone()).unwrap_or_else(|| if vi { "Chưa chọn bài".into() } else { "No track".into() });
                ui.vertical(|ui| {
                    ui.horizontal(|ui| { ui.add_space((ui.available_width() - 220.0).max(0.0) / 2.0); ui.label(RichText::new(track_name).strong().color(self.border_color)); });
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        ui.add_space((ui.available_width() - 560.0).max(0.0) / 2.0);
                        if ui.add_sized([36.0, 44.0], egui::Button::new(RichText::new("🔀").size(18.0).color(self.border_color))).on_hover_text(if vi { "Phát ngẫu nhiên" } else { "Shuffle" }).clicked() {
                            if !self.music.playlist.is_empty() {
                                self.music.current_idx = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize).unwrap_or(0)) % self.music.playlist.len();
                                self.music.play_current();
                            }
                        }
                        if ui.add_sized([36.0, 44.0], egui::Button::new(RichText::new("⏮").size(18.0).color(self.border_color))).clicked() { self.music.prev_track(); }
                        let icon = if self.music.is_playing && !self.music.is_paused { "⏸" } else { "▶" };
                        if ui.add_sized([44.0, 44.0], egui::Button::new(RichText::new(icon).size(20.0).color(Color32::BLACK)).fill(self.border_color).rounding(22.0)).clicked() {
                            if self.music.is_playing { self.music.toggle_pause(); } else { self.music.play_current(); }
                        }
                        if ui.add_sized([36.0, 44.0], egui::Button::new(RichText::new("⏭").size(18.0).color(self.border_color))).clicked() { self.music.next_track(); }
                        let mut auto_loop = self.music.auto_loop;
                        if ui.checkbox(&mut auto_loop, RichText::new("🔁").size(18.0).color(self.border_color)).changed() { self.music.set_auto_loop(auto_loop); }
                        ui.label(RichText::new("🔊").color(self.border_color));
                        let mut volume = self.music.volume;
                        ui.visuals_mut().selection.bg_fill = self.border_color;
                        ui.visuals_mut().widgets.inactive.bg_fill = self.border_color;
                        ui.visuals_mut().widgets.hovered.bg_fill = self.border_color;
                        ui.visuals_mut().widgets.active.bg_fill = self.text_color;
                        if ui.add(egui::Slider::new(&mut volume, 0..=100).show_value(true).suffix("%")).changed() {
                            self.music.set_volume(volume);
                        }
                        if ui.button("📂").clicked() { let _ = win_utils::open_uri(&music_player::music_dir().to_string_lossy()); }
                        if ui.button("🔄").clicked() { self.music.scan_local_music(); }
                    });
                    let elapsed = self.music.current_elapsed().as_secs();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}:{:02}", elapsed / 60, elapsed % 60)).color(self.border_color));
                        let duration_secs: u64 = std::fs::read_to_string(std::env::temp_dir().join("tanka_music_duration.txt")).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                        let fraction = if duration_secs > 0 { (elapsed as f32 / duration_secs as f32).clamp(0.0, 1.0) } else { 0.0 };
                        ui.add(egui::ProgressBar::new(fraction).fill(self.border_color).desired_width((ui.available_width() - 90.0).max(120.0)));
                        ui.label(RichText::new(if duration_secs > 0 { format!("{:02}:{:02}", duration_secs / 60, duration_secs % 60) } else { "--:--".into() }).color(self.border_color));
                    });

                });
            });
    }

    fn ui_youtube_video(&mut self, ui: &mut egui::Ui) {
        let title = if self.app_lang_vi {
            "Xem Video YouTube (WebView2 · Chặn quảng cáo)"
        } else {
            "YouTube Video Player (WebView2 · Ad-Free)"
        };
        ui.label(RichText::new(title).size(14.0).strong());
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(if self.app_lang_vi { "Link / Tìm kiếm:" } else { "Link / Search:" });
            ui.add(egui::TextEdit::singleline(&mut self.youtube_url_input).desired_width(340.0));
            if ui.button(if self.app_lang_vi { "Mở / Tìm (WebView2)" } else { "Open / Search (WebView2)" }).clicked() {
                let raw = self.youtube_url_input.trim();
                let (hl, gl, lang_arg) = if self.youtube_lang_vi {
                    ("vi", "VN", "vi")
                } else {
                    ("en", "US", "en")
                };
                let base_url = if raw.is_empty() {
                    format!("https://www.youtube.com/?hl={}&gl={}", hl, gl)
                } else if raw.starts_with("http://") || raw.starts_with("https://") {
                    let sep = if raw.contains('?') { '&' } else { '?' };
                    format!("{}{}hl={}&gl={}", raw, sep, hl, gl)
                } else {
                    format!(
                        "https://www.youtube.com/results?search_query={}&hl={}&gl={}",
                        urlencoding::encode(raw),
                        hl,
                        gl
                    )
                };
                login_webview::open_youtube_window(&base_url, lang_arg);
                self.push_log(format!("[YouTube] Đang mở WebView2 ({}): {}", lang_arg, base_url));
            }
        });
    }

    fn ui_social_web(&mut self, ui: &mut egui::Ui) {
        let vi = self.app_lang_vi;
        ui.label(RichText::new(if vi { "Mạng xã hội & Trình duyệt (WebView2 · Bảo mật Token/Cookie)" } else { "Social & Browser (WebView2 · Token/Cookie Safe)" }).size(14.0).strong());
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for (name, url) in [
                ("Discord", "https://discord.com/app"),
                ("Zalo", "https://chat.zalo.me"),
                ("Facebook", "https://www.facebook.com"),
                ("Telegram", "https://web.telegram.org"),
                ("Instagram", "https://www.instagram.com"),
                ("Snapchat", "https://web.snapchat.com"),
                ("X", "https://x.com"),
                ("WeChat", "https://wx.qq.com"),
                (if vi { "Trình duyệt" } else { "Browser" }, "https://www.google.com"),
            ] {
                if ui.button(name).clicked() {
                    login_webview::open_web_window(url, "vi", &format!("{} (WebView2)", name));
                    self.push_log(format!("[WebView2] Đã mở {} (không lộ token/cookie).", name));
                }
            }
        });

        ui.add_space(10.0);
        ui.label(RichText::new(if vi { "Thông báo qua Discord Webhook" } else { "Discord Webhook Notification" }).strong());
        ui.horizontal(|ui| {
            ui.label("Webhook URL:");
            ui.add(egui::TextEdit::singleline(&mut self.discord_webhook_url).password(true).desired_width(280.0));
        });
        ui.horizontal(|ui| {
            ui.label(if vi { "Nội dung:" } else { "Message:" });
            ui.add(egui::TextEdit::singleline(&mut self.discord_notify_msg).desired_width(240.0));
            if ui.button(if vi { "Gửi thông báo" } else { "Send" }).clicked() {
                let url = self.discord_webhook_url.trim().to_string();
                let content = self.discord_notify_msg.trim().to_string();
                if url.is_empty() || content.is_empty() {
                    self.push_log("[Discord] Vui lòng nhập Webhook URL và nội dung.");
                } else {
                    let tx = self.tx.clone();
                    std::thread::spawn(move || {
                        let res = reqwest::blocking::Client::new()
                            .post(&url)
                            .json(&serde_json::json!({ "content": content }))
                            .send();
                        match res {
                            Ok(r) if r.status().is_success() => {
                                let _ = tx.send(UiMessage::Log("[Discord] Đã gửi thông báo thành công.".into()));
                            }
                            Ok(r) => {
                                let _ = tx.send(UiMessage::Log(format!("[Discord LỖI] HTTP {}", r.status())));
                            }
                            Err(e) => {
                                let _ = tx.send(UiMessage::Log(format!("[Discord LỖI] {}", e)));
                            }
                        }
                    });
                }
            }
        });
    }

    fn ui_anti_afk(&mut self, ui: &mut egui::Ui) {
        let vi = self.app_lang_vi;
        ui.label(RichText::new(if vi { "Anti-AFK" } else { "Anti-AFK" }).size(14.0).strong());
        ui.separator();
        ui.add_space(6.0);
        ui.checkbox(&mut self.anti_afk_enabled, if vi { "Bật Anti-AFK" } else { "Enable Anti-AFK" });
        ui.add_space(6.0);
        if ui.button(if vi { "Gửi Anti-AFK ngay" } else { "Send Anti-AFK Now" }).clicked() {
            let count = send_anti_afk_to_roblox();
            self.push_log(format!("[ANTI-AFK] Đã gửi tín hiệu tới {} cửa sổ Roblox.", count));
        }
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        let vi = self.app_lang_vi;
        ui.label(RichText::new(if vi { "Cài đặt & Thông tin chìa khóa" } else { "Settings & License Key Info" }).size(14.0).strong());
        ui.separator();

        let rem = license::check_saved_license(&self.config.encrypted_license);
        self.license_remaining_secs = rem;

        if let Some(secs) = rem {
            let left = format_key_remaining(secs, vi);
            let lifetime = secs >= 10 * 365 * 86400;
            let msg = if vi {
                if lifetime { format!("Trạng thái chìa khóa: ĐANG HOẠT ĐỘNG — {}", left) }
                else { format!("Trạng thái chìa khóa: ĐANG HOẠT ĐỘNG — Còn lại: {}", left) }
            } else {
                if lifetime { format!("Key Status: ACTIVE — {}", left) }
                else { format!("Key Status: ACTIVE — Remaining: {}", left) }
            };
        ui.label(RichText::new(msg).color(self.text_color));
        } else {
            ui.label(RichText::new(if vi { "Trạng thái chìa khóa: ĐÃ HẾT HẠN hoặc CHƯA KÍCH HOẠT" } else { "Key Status: EXPIRED or NOT ACTIVATED" }).color(self.text_color));
        }

        let key_disp = if self.key_input.trim().is_empty() {
            if vi { "(Đã lưu trong cấu hình DPAPI)".to_string() } else { "(Saved in DPAPI config)".to_string() }
        } else {
            self.key_input.trim().to_string()
        };
        ui.label(format!("{}: {}", if vi { "Chìa khóa hiện tại" } else { "Current Key" }, key_disp));
        ui.add_space(10.0);

        ui.label(RichText::new(if vi { "Gia hạn hoặc đổi chìa khóa mới:" } else { "Renew or change key:" }).strong());
        ui.horizontal(|ui| {
            ui.label(if vi { "Nhập chìa khóa mới:" } else { "Enter New Key:" });
            ui.add(egui::TextEdit::singleline(&mut self.key_input).desired_width(240.0));
            if ui.button(if vi { "Kích hoạt" } else { "Activate" }).clicked() {
                match license::activate_key(&self.key_input) {
                    Ok((enc, secs)) => {
                        self.config.encrypted_license = enc;
                        let _ = save_config(&self.config);
                        self.license_remaining_secs = Some(secs);
                        self.key_status = if vi { "Kích hoạt chìa khóa thành công!".into() } else { "Key activated successfully!".into() };
                        self.push_log("[KEY] Đã kích hoạt Key mới.");
                    }
                    Err(e) => {
                        self.key_status = e.clone();
                        self.push_log(format!("[KEY LỖI] {}", e));
                    }
                }
            }
            if ui.button(if vi { "Lấy chìa khóa mới" } else { "Get New Key" }).clicked() {
                self.getkey_popup_open = true;
            }
            if ui.button("Discord").clicked() {
                let _ = win_utils::open_uri("https://discord.gg/EYa7xjFQ9Q");
                self.push_log("[Discord] Đã mở link tham gia Discord.");
            }
        });
        ui.add_space(6.0);
        let status_disp = if !vi && self.key_status == "Vui lòng nhập chìa khóa hoặc bấm Lấy chìa khóa để nhận key free 24 giờ." {
            "Please enter your Key or click Get New Key to get a free key valid for 24 hours."
        } else {
            self.key_status.as_str()
        };
        ui.label(status_disp);
        let ctx = ui.ctx().clone();
        self.ui_getkey_popup(&ctx);
    }

    fn ui_getkey_popup(&mut self, ctx: &egui::Context) {
        if !self.getkey_popup_open { return; }
        let vi = self.app_lang_vi;
        let mut open = true;
        egui::Window::new(if vi { "Lấy key free 24 giờ" } else { "Get free 24-hour key" })
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(if vi { "Chọn 1 trong 2 cách lấy key:" } else { "Choose one of the two ways:" });
                ui.add_space(10.0);
                if ui.add_sized([ui.available_width(), 52.0], egui::Button::new(RichText::new("Link4M").size(18.0).strong()).fill(Color32::from_rgb(249, 115, 22)).rounding(14.0)).clicked() {
                    license::open_get_key_provider("link4m");
                    self.getkey_popup_open = false;
                    self.key_status = if vi { "Đã mở Link4M, vượt xong quay lại dán key.".into() } else { "Link4M opened; finish it and paste your key.".into() };
                }
                ui.add_space(10.0);
                if ui.add_sized([ui.available_width(), 52.0], egui::Button::new(RichText::new("Linkvertise").size(18.0).strong()).fill(Color32::from_rgb(109, 92, 255)).rounding(14.0)).clicked() {
                    license::open_get_key_provider("linkvertise");
                    self.getkey_popup_open = false;
                    self.key_status = if vi { "Đã mở Linkvertise, vượt xong quay lại dán key.".into() } else { "Linkvertise opened; finish it and paste your key.".into() };
                }
            });
        if !open { self.getkey_popup_open = false; }
    }

    fn ui_ai_chat(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let vi = self.app_lang_vi;
        // Sidebar kieu ChatGPT: thu gon duoc, menu thay bang Cai dat AI + MCP
        let collapsed = self.ai_sidebar_collapsed;
        egui::SidePanel::left("ai_history_sidebar").exact_width(if collapsed { 72.0 } else { 260.0 }).resizable(false)
            .frame(egui::Frame::none().fill(Color32::from_rgb(249, 249, 249)).inner_margin(egui::Margin::same(10.0)))
            .show_inside(ui, |ui| {
                if collapsed {
                    ui.vertical_centered(|ui| {
                        if ui.add_sized([40.0, 40.0], egui::Button::new(RichText::new("≡").size(18.0)).rounding(20.0)).on_hover_text(if vi { "Mở sidebar" } else { "Open sidebar" }).clicked() {
                            self.ai_sidebar_collapsed = false;
                        }
                        ui.add_space(8.0);
                        if ui.add_sized([40.0, 40.0], egui::Button::new(RichText::new("🔍").size(15.0)).rounding(20.0)).on_hover_text(if vi { "Tìm đoạn chat" } else { "Search chats" }).clicked() {
                            self.ai_search_open = true;
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("TANKA AI").size(17.0).strong().color(Color32::from_rgb(35, 25, 60)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_sized([34.0, 34.0], egui::Button::new(RichText::new("≡").size(18.0))).on_hover_text(if vi { "Thu gọn sidebar" } else { "Collapse sidebar" }).clicked() {
                                self.ai_sidebar_collapsed = true;
                            }
                            if ui.add_sized([34.0, 34.0], egui::Button::new(RichText::new("🔍").size(15.0))).on_hover_text(if vi { "Tìm đoạn chat" } else { "Search chats" }).clicked() {
                                self.ai_search_open = true;
                            }
                        });
                    });
                }
                ui.add_space(14.0);
                let menu = |ui: &mut egui::Ui, icon: &str, label: &str, active: bool| -> bool {
                    let text = if collapsed { icon.to_string() } else { format!("{icon}  {label}") };
                    let width = if collapsed { 40.0 } else { ui.available_width() };
                    let mut clicked = false;
                    ui.vertical_centered(|ui| {
                        clicked = ui.add_sized([width, 40.0], egui::Button::new(RichText::new(text).size(15.0).color(Color32::from_rgb(35, 25, 60))).fill(if active { Color32::from_rgb(237, 233, 254) } else { Color32::TRANSPARENT }).rounding(if collapsed { 20.0 } else { 10.0 })).on_hover_text(label).clicked();
                    });
                    clicked
                };
                if menu(ui, "✎", if vi { "Trò chuyện mới" } else { "New chat" }, false) {
                    self.ai_history.clear();
                    self.ai_input.clear();
                    self.ai_show_settings = false;
                    self.ai_show_mcp = false;
                }
                if menu(ui, "⚙", if vi { "Cài đặt AI" } else { "AI settings" }, self.ai_show_settings) {
                    self.ai_show_settings = !self.ai_show_settings;
                }
                if menu(ui, "⛓", "MCP", self.ai_show_mcp) {
                    self.ai_show_mcp = !self.ai_show_mcp;
                }
                if !collapsed {
                    ui.add_space(16.0);
                    ui.label(RichText::new(if vi { "Gần đây" } else { "Recent" }).size(13.0).strong().color(Color32::from_rgb(120, 113, 140)));
                    ui.add_space(8.0);

                    let title = self.ai_history.iter().find(|m| m.role == "user").map(|m| m.content.clone());
                    match title {
                        Some(t) if self.ai_search.trim().is_empty() || t.to_lowercase().contains(&self.ai_search.trim().to_lowercase()) => {
                            let short: String = t.chars().take(42).collect();
                            ui.add_sized([ui.available_width(), 38.0], egui::Button::new(short).fill(Color32::from_rgb(237, 233, 254)).rounding(10.0));
                        }
                        _ => {
                            ui.label(RichText::new(if vi { "Chưa có đoạn chat nào." } else { "No chats yet." }).size(13.0).color(Color32::from_rgb(120, 113, 140)));
                        }
                    }
                }
            });
        if self.ai_search_open {
            let mut open = true;
            egui::Window::new(if vi { "🔍 Tìm đoạn chat" } else { "🔍 Search chats" })
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(420.0)
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 90.0))
                .show(ctx, |ui| {
                    let resp = ui.add_sized([ui.available_width(), 42.0], egui::TextEdit::singleline(&mut self.ai_search).hint_text(if vi { "🔍  Tìm đoạn chat..." } else { "🔍  Search chats..." }));
                    resp.request_focus();
                    ui.add_space(10.0);
                    let title = self.ai_history.iter().find(|m| m.role == "user").map(|m| m.content.clone());
                    match title {
                        Some(t) if self.ai_search.trim().is_empty() || t.to_lowercase().contains(&self.ai_search.trim().to_lowercase()) => {
                            let short: String = t.chars().take(60).collect();
                            if ui.add_sized([ui.available_width(), 40.0], egui::Button::new(short).rounding(10.0)).clicked() {
                                self.ai_search_open = false;
                            }
                        }
                        _ => {
                            ui.label(RichText::new(if vi { "Không tìm thấy đoạn chat nào." } else { "No chats found." }).color(Color32::from_rgb(120, 113, 140)));
                        }
                    }
                });
            if !open { self.ai_search_open = false; }
        }
        let providers = [
            ("OpenAI", "https://api.openai.com/v1/chat/completions", "gpt-6.2-sol"),
            ("DeepSeek", "https://api.deepseek.com/chat/completions", "deepseek-chat"),
            ("Gemini (AI Studio)", "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions", "gemini-3.8-flash"),
            ("Groq", "https://api.groq.com/openai/v1/chat/completions", "openai/gpt-oss-120b"),
            ("Grok", "https://api.x.ai/v1/chat/completions", "grok-3-mini"),
            ("NVIDIA NIM", "https://integrate.api.nvidia.com/v1/chat/completions", "meta/llama-3.3-70b-instruct"),
            ("Claude (Anthropic)", "https://api.anthropic.com/v1/messages", "claude-opus-5-5"),
            ("OpenRouter", "https://openrouter.ai/api/v1/chat/completions", "openai/gpt-6.2-sol"),
            ("ZenMux", "https://zenmux.ai/api/v1/chat/completions", "openai/chat-latest"),
            ("Z.AI (GLM)", "https://api.z.ai/api/paas/v4/chat/completions", "glm-5.3"),
            ("Mistral", "https://api.mistral.ai/v1/chat/completions", "mistral-large-latest"),
            ("Cloudflare Workers AI", "https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/v1/chat/completions", "@cf/meta/llama-3.1-8b-instruct"),
        ];
        let mut provider_idx = providers.iter().position(|(_, url, _)| *url == self.ai_cfg.base_url).unwrap_or(0);
        let mut selected_profile = self.ai_selected_profile;
        let mut check_key = false;
        let mut load_models = false;

        if self.ai_show_settings {
            egui::Frame::group(ui.style()).fill(Color32::WHITE).stroke(Stroke::new(1.0_f32, Color32::from_rgb(229, 224, 245))).rounding(14.0).inner_margin(14.0).show(ui, |ui| {
                ui.label(RichText::new(if vi { "Cài đặt AI" } else { "AI settings" }).size(16.0).strong());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(if vi { "Nhà cung cấp:" } else { "Provider:" });
                    egui::ComboBox::from_id_salt("ai_provider_select")
                        .selected_text(providers[provider_idx].0)
                        .show_ui(ui, |ui| {
                            for (index, (name, _, default_model)) in providers.iter().enumerate() {
                                if ui.selectable_value(&mut provider_idx, index, *name).clicked() {
                                    self.ai_cfg.base_url = providers[index].1.to_string();
                                    self.ai_cfg.model = (*default_model).to_string();
                                    self.ai_selected_profile = None;
                                    selected_profile = None;
                                    self.ai_models.clear();
                                }
                            }
                        });
                    ui.label(if vi { "Model:" } else { "Model:" });
                    ui.add(egui::TextEdit::singleline(&mut self.ai_cfg.model).desired_width(200.0).hint_text("model id"));
                    if ui.add_enabled(!self.ai_models_loading, egui::Button::new(if self.ai_models_loading { "Đang tải…" } else if vi { "Tải model mới" } else { "Load latest models" })).clicked() {
                        load_models = true;
                    }
                    ui.checkbox(&mut self.ai_cfg.mcp_enabled, if vi { "Bật MCP" } else { "Enable MCP" });
                });
                ui.horizontal(|ui| {
                    ui.label(if vi { "API Key:" } else { "API key:" });
                    ui.add(egui::TextEdit::singleline(&mut self.ai_cfg.api_key).password(true).desired_width(280.0));
                    if ui.add_enabled(!self.ai_key_check_busy, egui::Button::new(if self.ai_key_check_busy { "Đang kiểm tra…" } else if vi { "Kiểm tra API Key" } else { "Check API key" })).clicked() {
                        check_key = true;
                    }
                    if ui.button(if vi { "Lưu model + key" } else { "Save model + key" }).clicked() {
                        if self.ai_cfg.api_key.trim().is_empty() {
                            self.ai_profile_status = if vi { "Nhập API key trước khi lưu." } else { "Enter an API key before saving." }.to_string();
                        } else {
                            match dpapi_encrypt(self.ai_cfg.api_key.trim()) {
                                Ok(encrypted_api_key) => {
                                    let profile = ai_chat::AiProfile {
                                        name: format!("{} · {}", providers[provider_idx].0, self.ai_cfg.model.trim()),
                                        base_url: self.ai_cfg.base_url.clone(),
                                        model: self.ai_cfg.model.trim().to_string(),
                                        encrypted_api_key,
                                        account_id: self.ai_cfg.account_id.clone(),
                                    };
                                    if let Some(index) = self.ai_profiles.iter().position(|p| p.base_url == profile.base_url && p.model == profile.model && p.account_id == profile.account_id) {
                                        self.ai_profiles[index] = profile;
                                        self.ai_selected_profile = Some(index);
                                    } else {
                                        self.ai_profiles.push(profile);
                                        self.ai_selected_profile = Some(self.ai_profiles.len() - 1);
                                    }
                                    selected_profile = self.ai_selected_profile;
                                    self.ai_profile_status = match ai_chat::save_profiles(&self.ai_profiles) {
                                        Ok(()) => if vi { "Đã lưu key mã hóa theo model trên máy này." } else { "Key saved encrypted per model on this PC." }.to_string(),
                                        Err(error) => format!("Lưu thất bại: {error}"),
                                    };
                                }
                                Err(error) => self.ai_profile_status = format!("Mã hóa key thất bại: {error}"),
                            }
                        }
                    }
                });
                if provider_idx == 11 {
                    ui.horizontal(|ui| {
                        ui.label("Cloudflare Account ID:");
                        ui.add(egui::TextEdit::singleline(&mut self.ai_cfg.account_id).desired_width(280.0).hint_text("Account ID"));
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(if vi { "Key đã lưu:" } else { "Saved keys:" });
                    egui::ComboBox::from_id_salt("ai_saved_profiles")
                        .selected_text(selected_profile.and_then(|i| self.ai_profiles.get(i)).map(|p| p.name.as_str()).unwrap_or(if vi { "Chọn model đã lưu" } else { "Select saved model" }))
                        .show_ui(ui, |ui| {
                            for (index, profile) in self.ai_profiles.iter().enumerate() {
                                ui.selectable_value(&mut selected_profile, Some(index), &profile.name);
                            }
                        });
                    if selected_profile != self.ai_selected_profile {
                        if let Some(profile) = selected_profile.and_then(|i| self.ai_profiles.get(i)) {
                            match ai_chat::decrypt_profile_key(profile) {
                                Ok(key) => {
                                    self.ai_cfg.api_key = key;
                                    self.ai_cfg.base_url = profile.base_url.clone();
                                    self.ai_cfg.model = profile.model.clone();
                                    self.ai_cfg.account_id = profile.account_id.clone();
                                    self.ai_models.clear();
                                    self.ai_profile_status.clear();
                                }
                                Err(error) => self.ai_profile_status = format!("Không mở được key đã lưu: {error}"),
                            }
                        }
                        self.ai_selected_profile = selected_profile;
                    }
                    if ui.add_enabled(selected_profile.is_some(), egui::Button::new(if vi { "Xóa model/key" } else { "Delete model/key" })).clicked() {
                        if let Some(index) = selected_profile.filter(|i| *i < self.ai_profiles.len()) {
                            self.ai_profiles.remove(index);
                            self.ai_selected_profile = None;
                            selected_profile = None;
                            let _ = ai_chat::save_profiles(&self.ai_profiles);
                            self.ai_profile_status = if vi { "Đã xóa cấu hình model và key." } else { "Model/key profile deleted." }.to_string();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(if vi { "Endpoint:" } else { "Endpoint:" });
                    ui.add(egui::TextEdit::singleline(&mut self.ai_cfg.base_url).desired_width(460.0));
                });
                if !self.ai_profile_status.is_empty() {
                    ui.label(RichText::new(&self.ai_profile_status).color(self.text_color));
                }
            });
        }

        if check_key {
            if self.ai_cfg.api_key.trim().is_empty() {
                self.ai_profile_status = if vi { "Nhập API key trước khi kiểm tra." } else { "Enter an API key before checking." }.to_string();
            } else {
                self.ai_key_check_busy = true;
                self.ai_profile_status = if vi { "Đang kiểm tra key với nhà cung cấp…" } else { "Checking key with provider…" }.to_string();
                let cfg = self.ai_cfg.clone();
                let tx = self.tx.clone();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let result = ai_chat::check_api_key(&cfg);
                    let _ = tx.send(UiMessage::AiKeyCheck(result));
                    ctx.request_repaint();
                });
            }
        }

        if load_models {
            if self.ai_cfg.api_key.trim().is_empty() {
                self.ai_profile_status = if vi { "Nhập API key để tải model khả dụng." } else { "Enter an API key to load available models." }.to_string();
            } else {
                self.ai_models_loading = true;
                self.ai_profile_status = if vi { "Đang lấy model mới nhất từ API…" } else { "Fetching current models from API…" }.to_string();
                let cfg = self.ai_cfg.clone();
                let tx = self.tx.clone();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let result = ai_chat::list_models(&cfg);
                    let _ = tx.send(UiMessage::AiModelsLoaded(result));
                    ctx.request_repaint();
                });
            }
        }

        if self.ai_cfg.mcp_enabled {
            let agents = ["Codex", "Cursor", "Gemini CLI", "VS Code", "Claude Desktop", "Claude Code", "Antigravity"];
            let mut config = embedded_mcp_client_config(self.mcp_agent);
            if self.ai_show_mcp {
            egui::Frame::group(ui.style()).fill(Color32::WHITE).stroke(Stroke::new(1.0_f32, Color32::from_rgb(229, 224, 245))).rounding(14.0).inner_margin(14.0).show(ui, |ui| {
                ui.label(RichText::new(if vi { "MCP tích hợp · cấu hình cho từng Agent" } else { "Built-in MCP · per-agent setup" }).size(16.0).strong());
                ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(if vi { "Agent:" } else { "Agent:" });
                        egui::ComboBox::from_id_salt("mcp_agent_select").selected_text(agents[self.mcp_agent])
                            .show_ui(ui, |ui| for (i, agent) in agents.iter().enumerate() { ui.selectable_value(&mut self.mcp_agent, i, *agent); });
                        if ui.button(if vi { "Sao chép cấu hình" } else { "Copy config" }).clicked() { ui.ctx().copy_text(config.clone()); }
                        if ui.button(if vi { "Kiểm tra MCP tích hợp" } else { "Test embedded MCP" }).clicked() {
                            match ai_chat::probe_embedded_mcp() {
                                Ok(tools) => self.push_log(format!("[MCP] Tanka embedded · {}", tools.join(", "))),
                                Err(error) => self.push_log(format!("[MCP ERROR] {error}")),
                            }
                        }
                    });
                    ui.add(egui::TextEdit::multiline(&mut config).desired_rows(4).desired_width(f32::INFINITY).code_editor());
                    ui.label(RichText::new(embedded_mcp_client_location(self.mcp_agent)).size(11.0).color(self.text_color));
                    ui.label(if vi { "Agent sẽ khởi chạy chính EXE này ở chế độ MCP stdio; không cần Python/server riêng. Mỗi Agent lưu cấu hình ở vị trí và định dạng riêng." } else { "The agent launches this same EXE in MCP stdio mode; no Python or sidecar server is needed. Each agent stores configuration in its own location and format." });
                });
            }

        }

        egui::Frame::none()
            .fill(Color32::WHITE)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("ai_chat_scroll").max_height(360.0).stick_to_bottom(true).show(ui, |ui| {
                    if self.ai_history.is_empty() {
                        ui.add_space(120.0);
                        ui.vertical_centered(|ui| {
                            let hour = local_hour();
                            let greeting = match (vi, hour) {
                                (true, 5..=10) => "Chào buổi sáng, bạn muốn hỏi gì?",
                                (true, 11..=13) => "Chào buổi trưa, bạn muốn hỏi gì?",
                                (true, 14..=17) => "Chào buổi chiều, bạn muốn hỏi gì?",
                                (true, _) => "Chào buổi tối, bạn muốn hỏi gì?",
                                (false, 5..=10) => "Good morning, what would you like to ask?",
                                (false, 11..=17) => "Good afternoon, what would you like to ask?",
                                (false, _) => "Good evening, what would you like to ask?",
                            };
                            ui.label(RichText::new(greeting).size(34.0).strong().color(Color32::from_rgb(35, 25, 60)));
                        });
                        ui.add_space(120.0);
                    } else {
                        for msg in &self.ai_history {
                            let is_user = msg.role == "user";
                            ui.with_layout(egui::Layout::top_down(if is_user { egui::Align::Max } else { egui::Align::Min }), |ui| {
                                egui::Frame::none()
                                    .fill(if is_user { Color32::from_rgb(20, 184, 166) } else { Color32::from_rgb(241, 245, 249) })
                                    .rounding(18.0)
                                    .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                                    .show(ui, |ui| {
                                        ui.set_max_width(520.0);
                                        ui.label(RichText::new(msg.content.replace("### ","").replace("## ","").replace("# ","").replace("> ","").replace("---","")).color(if is_user { Color32::WHITE } else { self.text_color }));
                                    });
                            });
                            ui.add_space(8.0);
                        }
                    }
                    if self.ai_busy { ui.label(if vi { "AI đang trả lời…" } else { "AI is responding…" }); }
                });
            });

        ui.add_space(5.0);
        ui.horizontal(|ui| {
            let mut model_options = if self.ai_models.is_empty() {
                match provider_idx {
                    0 => ["gpt-6.2-sol", "gpt-6-sol", "gpt-5.6-terra", "gpt-5.6-luna", "gpt-5.4-mini"].as_slice(),
                    1 => ["deepseek-chat", "deepseek-reasoner"].as_slice(),
                    2 => ["gemini-4-hydrogen", "gemini-4-neon", "gemini-4-carbon", "gemini-3.8-flash", "gemini-3.1-pro-preview", "gemini-3.7-flash", "gemini-3.6-flash", "gemini-3.5-flash", "gemini-3.5-flash-lite", "gemini-3.1-flash-lite", "gemini-3-flash-preview"].as_slice(),
                    3 => ["openai/gpt-oss-120b", "openai/gpt-oss-20b", "qwen/qwen3.8-27b", "llama-3.3-70b-versatile"].as_slice(),
                    4 => ["grok-4.7", "grok-4.3", "grok-3-mini"].as_slice(),
                    5 => ["meta/llama-3.3-70b-instruct", "nvidia/llama-3.1-nemotron-ultra-253b-v1"].as_slice(),
                    6 => ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5", "claude-fable-5-2"].as_slice(),
                    7 => ["anthropic/claude-opus-5.5", "google/gemini-3.8-flash", "openai/gpt-6.2-sol", "deepseek/deepseek-chat"].as_slice(),
                    8 => ["openai/chat-latest", "anthropic/claude-opus-5.5", "deepseek/deepseek-v4-flash"].as_slice(),
                    9 => ["glm-5.3", "glm-5.3-flash", "glm-5.2"].as_slice(),
                    10 => ["mistral-large-latest", "mistral-medium-latest", "codestral-latest", "devstral-latest"].as_slice(),
                    _ => ["@cf/meta/llama-3.1-8b-instruct", "@cf/meta/llama-3.3-70b-instruct-fp8-fast", "@cf/qwen/qwen3-30b-a3b-fp8"].as_slice(),
                }.iter().map(|m| (*m).to_string()).collect()
            } else { self.ai_models.clone() };
            if !model_options.iter().any(|m| m == &self.ai_cfg.model) { model_options.insert(0, self.ai_cfg.model.clone()); }
            egui::ComboBox::from_id_salt("ai_model_bottom")
                .selected_text(&self.ai_cfg.model)
                .show_ui(ui, |ui| {
                    for model in &model_options {
                        ui.selectable_value(&mut self.ai_cfg.model, model.clone(), model);
                    }
                });
            let input_response = ui.add(egui::TextEdit::singleline(&mut self.ai_input).desired_width(ui.available_width() - 120.0).hint_text(if vi { "Hỏi AI..." } else { "Ask AI..." }));
            let enter_pressed = input_response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let send_clicked = ui.add_enabled(!self.ai_busy, egui::Button::new("↑")).clicked();
            if (send_clicked || enter_pressed) && !self.ai_busy && !self.ai_input.trim().is_empty() {
                let prompt = self.ai_input.trim().to_string();
                self.ai_input.clear();
                self.ai_history.push(ai_chat::ChatMessage { role: "user".to_string(), content: prompt.clone() });
                if self.ai_cfg.api_key.trim().is_empty() {
                    let reply = local_ai_reply(&prompt, vi);
                    self.ai_history.push(ai_chat::ChatMessage { role: "assistant".to_string(), content: reply });
                } else {
                    self.ai_busy = true;
                    let cfg = self.ai_cfg.clone();
                    let history = self.ai_history.clone();
                    let base_ctx = format!("Viết tiếng Việt tự nhiên đúng chính tả, tiêu đề phân cấp rõ, bảng Markdown hợp lệ, danh sách thống nhất, thuật ngữ game nhất quán, giữ nguyên nguồn 【1】, không bịa URL. Chỉ trả lời dựa trên dữ liệu mới nhất đã kiểm chứng, ưu tiên nguồn cập nhật gần nhất và ghi rõ thời điểm, không bịa thông tin, không chắc thì nói chưa chắc và nêu nguồn kiểm chứng. Accounts: {} | Selected: {} | Anti-AFK: {}", self.config.accounts.len(), self.selected_ids.len(), self.anti_afk_enabled);
                    let search_prompt = prompt.clone();
                    let tx = self.tx.clone();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let grounding = if web_search::needs_web_search(&search_prompt) {
                            let sources = web_search::search_fresh_sources(&search_prompt);
                            web_search::grounding_block(&sources, vi)
                        } else {
                            String::new()
                        };
                        let mcp_ctx = if grounding.is_empty() {
                            base_ctx
                        } else {
                            format!("{base_ctx}\n{grounding}")
                        };
                        let result = ai_chat::send_chat(&cfg, &history, Some(&mcp_ctx));
                        let _ = tx.send(UiMessage::AiReply(result));
                        ctx.request_repaint();
                    });
                }
            }
            if ui.button(if vi { "Xóa chat" } else { "Clear chat" }).clicked() { self.ai_history.clear(); }
        });
    }

    fn ui_theme(&mut self, ui: &mut egui::Ui) {
        let vi = self.app_lang_vi;
        ui.visuals_mut().selection.bg_fill = Color32::from_rgb(236, 72, 153);
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.2_f32, Color32::from_rgb(244, 114, 182));
        ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::new(1.5_f32, Color32::from_rgb(249, 115, 22));
        let old_effect = self.bg_effect;
        let old_overlay = self.overlay_percent;
        let old_border = self.draw_border_decor;
        let old_animate = self.animate_effect;
        let old_rgb = self.rgb_border;
        let old_dark = self.dark_mode;
        let old_bg = self.bg_color;
        let old_text = self.text_color;
        let old_border_color = self.border_color;
        let old_active = self.active_theme_name.clone();

        ui.label(RichText::new(if vi { "🌸 Quản lý Theme (Động: MP4 / GIF • Thường: JPG / PNG)" } else { "Theme Library, Wallpaper & Border" }).size(14.0).strong().color(Color32::from_rgb(219,39,119)));
        ui.separator();
        ui.label(if vi {
            format!("Theme hiện tại: {}  |  Thư mục: {}", self.active_theme_name, theme_dir().display())
        } else {
            format!("Current theme: {}  |  Folder: {}", self.active_theme_name, theme_dir().display())
        });
        if self.theme_mp4_notice {
            ui.label(RichText::new(if vi { "Tệp MP4 được liệt kê, nhưng hình nền động hiện chỉ phát GIF." } else { "MP4 files are listed, but animated wallpaper playback currently supports GIF." }).color(self.text_color));
        }
        ui.horizontal(|ui| {
            ui.label(if vi { "Danh sách:" } else { "Library:" });
            egui::ComboBox::from_id_salt("theme_filter")
                .selected_text(match (vi, self.theme_filter) {
                    (true, 1) => "Theme động",
                    (true, 2) => "Ảnh tĩnh",
                    (false, 1) => "Dynamic themes",
                    (false, 2) => "Static images",
                    (true, _) => "Tất cả theme",
                    (false, _) => "All themes",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.theme_filter, 0, if vi { "Tất cả theme" } else { "All themes" });
                    ui.selectable_value(&mut self.theme_filter, 1, if vi { "Theme động" } else { "Dynamic themes" });
                    ui.selectable_value(&mut self.theme_filter, 2, if vi { "Ảnh tĩnh" } else { "Static images" });
                });
            if ui.button(if vi { "Quét lại" } else { "Rescan" }).clicked() {
                install_default_theme();
                self.theme_files = scan_theme_files();
            }
            if ui.button(if vi { "Mở thư mục Theme" } else { "Open Theme Folder" }).clicked() {
                let _ = win_utils::open_uri(&theme_dir().to_string_lossy());
            }
        });

        egui::Frame::group(ui.style())
            .fill(self.panel_background())
            .stroke(Stroke::new(1.2_f32, self.border_color))
            .show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                egui::Grid::new("theme_catalog").striped(true).num_columns(5).min_col_width(150.0).show(ui, |ui| {
                    for title in [
                        if vi { "Tên Theme" } else { "Theme Name" },
                        if vi { "Loại" } else { "Type" },
                        if vi { "Kích thước ảnh" } else { "Dimensions" },
                        if vi { "Dung lượng" } else { "Size" },
                        if vi { "Vị trí" } else { "Location" },
                    ] {
                        ui.label(RichText::new(title).strong());
                    }
                    ui.end_row();

                    if self.theme_filter != 1 {
                        if ui.selectable_label(self.active_theme_name == "(Default White)", if vi { "(Mặc định — Nền trắng)" } else { "(Default — White background)" }).clicked() {
                            self.selected_theme_name = "(Default White)".into();
                            self.active_theme_name = "(Default White)".into();
                            self.bg_texture = None;
                            self.bg_frames.clear();
                            self.dark_mode = false;
                            self.bg_color = Color32::from_rgb(255, 245, 249);
                            self.text_color = Color32::from_rgb(15, 23, 42);
                            self.border_color = Color32::from_rgb(231, 123, 169);
                            self.overlay_percent = 20;
                            self.rgb_border = false;
                            self.draw_border_decor = true;
                        }
                        ui.label(if vi { "Nền trắng" } else { "White background" });
                        ui.label("—");
                        ui.label("—");
                        ui.label(if vi { "Hệ thống" } else { "System" });
                        ui.end_row();
                    }

                    for path in self.theme_files.clone() {
                        let Some(ext) = path.extension().and_then(|ext| ext.to_str()).map(str::to_ascii_lowercase) else { continue };
                        let is_dynamic = ext == "gif" || ext == "mp4";
                        if (self.theme_filter == 1 && !is_dynamic) || (self.theme_filter == 2 && is_dynamic) { continue; }
                        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                        let kind = match ext.as_str() {
                            "gif" => if vi { "Động (GIF)" } else { "Animated (GIF)" },
                            "mp4" => if vi { "Động (MP4)" } else { "Animated (MP4)" },
                            _ => if vi { "Ảnh tĩnh" } else { "Static image" },
                        };
                        let dimensions = image::image_dimensions(&path)
                            .map(|(w, h)| format!("{} × {}", w, h))
                            .unwrap_or_else(|_| "—".into());
                        let size = std::fs::metadata(&path).map(|m| format_theme_size(m.len())).unwrap_or_else(|_| "—".into());
                        let location = if path.parent() == Some(theme_dir().as_path()) { "Theme\\".to_string() } else {
                            format!("Theme\\{}", path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy())
                        };
                        if ui.selectable_label(self.active_theme_name.eq_ignore_ascii_case(&name), name.clone()).clicked() {
                            self.selected_theme_name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                            if !self.load_theme_asset(ui.ctx(), &path) {
                                self.theme_mp4_notice = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"));
                            }
                        }
                        ui.label(kind);
                        ui.label(dimensions);
                        ui.label(size);
                        ui.label(location);
                        ui.end_row();
                    }
                });
            });
        });

        ui.add_space(6.0);
        ui.label(RichText::new(if vi { "Tùy chỉnh nổi bật chữ & giao diện theo mùa:" } else { "Seasonal theme customization:" }).strong());
        ui.horizontal(|ui| {
            ui.label(if vi { "Độ tối lớp phủ nền:" } else { "Background overlay:" });
            ui.add(egui::Slider::new(&mut self.overlay_percent, 0..=100).suffix("%"));
        });
        ui.horizontal(|ui| {
            ui.label(if vi { "Tốc độ hiệu ứng:" } else { "Effect speed:" });
            ui.add(egui::Slider::new(&mut self.overlay_percent, 0..=100).suffix("%"));
            ui.label(if vi { "Mật độ họa tiết:" } else { "Density:" });
            ui.add(egui::Slider::new(&mut self.overlay_percent, 0..=100).suffix("%"));
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.draw_border_decor, if vi { "Viền & bóng chữ siêu nổi bật (chống chói khi nền video/ảnh sáng)" } else { "Border & glow highlight" });
            ui.checkbox(&mut self.animate_effect, if vi { "Bật họa tiết" } else { "Seasonal ornaments" });
        });
        ui.horizontal(|ui| {
            ui.label(if vi { "Họa tiết & viền mùa:" } else { "Season & ornaments:" });
            egui::ComboBox::from_id_salt("effect_combo")
                .selected_text(self.bg_effect.label_lang(vi))
                .show_ui(ui, |ui| {
                    for eff in [
                        BgEffect::Sakura,
                        BgEffect::Rain,
                        BgEffect::Autumn,
                        BgEffect::Snow,
                    ] {
                        ui.selectable_value(&mut self.bg_effect, eff, eff.label_lang(vi));
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label(if vi { "Chế độ nền:" } else { "Background mode:" });
            if ui.radio_value(&mut self.dark_mode, false, if vi { "Sáng" } else { "Light" }).clicked() {
                self.bg_color = Color32::from_rgb(255, 245, 249);
                self.text_color = Color32::from_rgb(15, 23, 42);
            }
            if ui.radio_value(&mut self.dark_mode, true, if vi { "Tối" } else { "Dark" }).clicked() {
                self.bg_color = Color32::from_rgb(20, 22, 30);
                self.text_color = Color32::from_rgb(235, 240, 250);
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(if vi { "Màu nền:" } else { "Background:" });
            let bg_changed = color_preset_picker(ui, "theme_bg_color", &mut self.bg_color, vi, &[
                ("Trắng", "White", Color32::from_rgb(255, 245, 249)),
                ("Xám sáng", "Light gray", Color32::from_rgb(226, 232, 240)),
                ("Xanh đêm", "Navy", Color32::from_rgb(12, 18, 32)),
                ("Tím đêm", "Night purple", Color32::from_rgb(34, 20, 42)),
                ("Xanh than", "Blue charcoal", Color32::from_rgb(24, 44, 66)),
                ("Xanh ngọc", "Teal", Color32::from_rgb(20, 83, 85)),
                ("Đỏ rượu", "Burgundy", Color32::from_rgb(92, 30, 53)),
                ("Nâu ấm", "Warm brown", Color32::from_rgb(91, 62, 42)),
                ("Tím khói", "Smoky violet", Color32::from_rgb(73, 58, 99)),
                ("Hồng phấn", "Soft rose", Color32::from_rgb(255, 228, 238)),
                ("Xanh băng", "Ice blue", Color32::from_rgb(219, 238, 250)),
                ("Kem", "Cream", Color32::from_rgb(255, 244, 220)),
                ("Đen", "Black", Color32::from_rgb(10, 10, 14)),
            ]);
            if bg_changed {
                self.dark_mode = self.bg_color.r() as u32 * 299
                    + self.bg_color.g() as u32 * 587
                    + self.bg_color.b() as u32 * 114 < 128_000;
                self.text_color = if self.dark_mode {
                    Color32::from_rgb(241, 245, 249)
                } else {
                    Color32::from_rgb(15, 23, 42)
                };
            }
            ui.label(if vi { "Màu chữ nổi bật:" } else { "Text:" });
            color_preset_picker(ui, "theme_text_color", &mut self.text_color, vi, &[
                ("Trắng tinh khiết + Viền đen (Khuyên dùng)", "Pure white + Black outline", Color32::from_rgb(255,255,255)),
                ("Vàng kim nổi bật + Trắng sáng", "Gold + Bright white", Color32::from_rgb(250,204,21)),
                ("Xanh Neon Cyan + Trắng sáng", "Neon cyan + Bright white", Color32::from_rgb(34,211,238)),
                ("Kem", "Ivory", Color32::from_rgb(255, 239, 205)),
                ("Vàng", "Gold", Color32::from_rgb(250, 204, 21)),
                ("Hồng", "Pink", Color32::from_rgb(244, 114, 182)),
                ("Xanh da trời", "Sky blue", Color32::from_rgb(231, 123, 169)),
                ("Xanh ngọc", "Mint", Color32::from_rgb(110, 231, 183)),
                ("Tím nhạt", "Lavender", Color32::from_rgb(196, 181, 253)),
                ("Cam", "Orange", Color32::from_rgb(251, 146, 60)),
                ("Đỏ", "Red", Color32::from_rgb(248, 113, 113)),
                ("Xanh biển", "Ocean blue", Color32::from_rgb(96, 165, 250)),
                ("Xám sáng", "Light gray", Color32::from_rgb(203, 213, 225)),
                ("Xanh lá", "Green", Color32::from_rgb(74, 222, 128)),
            ]);
            ui.label(if vi { "Viền:" } else { "Border:" });
            color_preset_picker(ui, "theme_border_color", &mut self.border_color, vi, &[
                ("Xanh", "Blue", Color32::from_rgb(59, 130, 246)),
                ("Xanh cyan", "Cyan", Color32::from_rgb(231, 123, 169)),
                ("Hồng", "Pink", Color32::from_rgb(244, 114, 182)),
                ("Vàng", "Gold", Color32::from_rgb(245, 190, 70)),
                ("Tím", "Violet", Color32::from_rgb(168, 85, 247)),
                ("Xanh lá", "Green", Color32::from_rgb(34, 197, 94)),
                ("Cam", "Orange", Color32::from_rgb(249, 115, 22)),
                ("Đỏ", "Red", Color32::from_rgb(239, 68, 68)),
                ("Trắng", "White", Color32::from_rgb(241, 245, 249)),
                ("Bạc", "Silver", Color32::from_rgb(148, 163, 184)),
                ("Ngọc lam", "Turquoise", Color32::from_rgb(20, 184, 166)),
                ("Hồng đào", "Coral pink", Color32::from_rgb(251, 113, 133)),
                ("Chàm", "Indigo", Color32::from_rgb(99, 102, 241)),
            ]);
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(if vi { "Áp dụng Theme" } else { "Apply Theme" }).clicked() {
                if self.selected_theme_name == "(Default White)" {
                    self.dark_mode = false;
                    self.bg_color = Color32::from_rgb(255, 245, 249);
                    self.text_color = Color32::from_rgb(15, 23, 42);
                    self.border_color = Color32::from_rgb(231, 123, 169);
                    self.bg_effect = BgEffect::Snow;
                    self.overlay_percent = 20;
                    self.rgb_border = false;
                    self.draw_border_decor = true;
                    self.animate_effect = true;
                    self.bg_texture = None;
                    self.bg_frames.clear();
                    self.active_theme_name = "(Default White)".into();
                    self.theme_mp4_notice = false;
                } else if let Some(path) = self.theme_files.iter().find(|path| path.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(&self.selected_theme_name))).cloned() {
                    if !self.load_theme_asset(ui.ctx(), &path) {
                        self.theme_mp4_notice = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"));
                    }
                }
            }
            if ui.button(if self.animate_effect { if vi { "Tạm dừng động" } else { "Pause dynamic" } } else { if vi { "Tiếp tục động" } else { "Resume dynamic" } }).clicked() {
                self.animate_effect = !self.animate_effect;
            }
            if ui.button(if vi { "Về mặc định" } else { "Reset Default" }).clicked() {
                self.dark_mode = false;
                self.bg_color = Color32::from_rgb(255, 245, 249);
                self.text_color = Color32::from_rgb(15, 23, 42);
                self.bg_effect = BgEffect::Snow;
                self.border_color = Color32::from_rgb(231, 123, 169);
                self.rgb_border = false;
                self.draw_border_decor = true;
                self.animate_effect = true;
                self.overlay_percent = 20;
                self.selected_theme_name = "(Default White)".into();
                self.bg_texture = None;
                self.bg_frames.clear();
                self.active_theme_name = "(Default White)".into();
                self.theme_mp4_notice = false;
            }
        });
        ui.label(RichText::new(if vi { "Theme được lưu và khôi phục tự động khi mở ứng dụng." } else { "Theme settings save and restore automatically when the app starts." }).size(11.0).color(self.text_color));

        if self.active_theme_name != old_active || self.bg_effect != old_effect || self.overlay_percent != old_overlay
            || self.draw_border_decor != old_border || self.animate_effect != old_animate || self.rgb_border != old_rgb
            || self.dark_mode != old_dark || self.bg_color != old_bg || self.text_color != old_text || self.border_color != old_border_color {
            self.save_theme_settings();
        }
    }
}

fn theme_dir() -> PathBuf {
    let dir = app_data::theme_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn embedded_mcp_client_config(agent: usize) -> String {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("Tanka.exe"));
    let command = exe.to_string_lossy().to_string();
    if agent == 0 {
        let toml_path = command.replace('\\', "\\\\").replace('"', "\\\"");
        format!("[mcp_servers.tanka]\ncommand = \"{toml_path}\"\nargs = [\"--mcp-server\"]\n")
    } else {
        let mut server = serde_json::json!({"command": command, "args": ["--mcp-server"]});
        if matches!(agent, 1 | 3 | 5) { server["type"] = serde_json::Value::String("stdio".into()); }
        let root_key = if agent == 3 { "servers" } else { "mcpServers" };
        serde_json::to_string_pretty(&serde_json::json!({root_key: {"tanka": server}})).unwrap_or_default()
    }
}

fn embedded_mcp_client_location(agent: usize) -> &'static str {
    match agent {
        0 => "Codex · %USERPROFILE%\\.codex\\config.toml",
        1 => "Cursor · %USERPROFILE%\\.cursor\\mcp.json",
        2 => "Gemini CLI · %USERPROFILE%\\.gemini\\settings.json",
        3 => "VS Code · .vscode\\mcp.json",
        4 => "Claude Desktop · %APPDATA%\\Claude\\claude_desktop_config.json",
        5 => "Claude Code · .mcp.json",
        _ => "Antigravity CLI · %USERPROFILE%\\.gemini\\config\\mcp_config.json · App/IDE: chọn Copy Config File Path trong MCP Servers",
    }
}

fn install_default_theme() {
    let target = theme_dir().join("Winter Snow Maiden.gif");
    if !target.exists() {
        const WINTER_THEME: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/Theme/Winter Snow Maiden.gif"));
        let _ = std::fs::write(target, WINTER_THEME);
    }
}

fn theme_prefs_path() -> PathBuf {
    theme_dir().join("theme-config.json")
}

fn load_theme_prefs() -> ThemePrefs {
    let Ok(bytes) = std::fs::read(theme_prefs_path()) else {
        return ThemePrefs::default();
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return ThemePrefs::default();
    };
    // Older builds stored a selected filename but couldn't distinguish a chosen wallpaper
    // from the default startup state. Treat that legacy state as the clean default theme.
    if value.get("wallpaper_active").is_none() {
        return ThemePrefs::default();
    }
    let mut prefs: ThemePrefs = serde_json::from_value(value.clone()).unwrap_or_default();
    let version = value.get("version").and_then(serde_json::Value::as_u64).unwrap_or(0);
    if version < 2 {
        // Remove the old default snowfall once while preserving future user selections.
        prefs.version = 2;
        prefs.effect_index = 0;
        prefs.animate = false;
        save_theme_prefs(&prefs);
    }
    prefs
}

fn save_theme_prefs(prefs: &ThemePrefs) {
    if let Ok(bytes) = serde_json::to_vec_pretty(prefs) {
        let _ = std::fs::write(theme_prefs_path(), bytes);
    }
}

fn color_preset_picker(
    ui: &mut egui::Ui,
    id: &'static str,
    color: &mut Color32,
    vi: bool,
    choices: &[(&str, &str, Color32)],
) -> bool {
    let selected = choices
        .iter()
        .find(|(_, _, candidate)| candidate == color)
        .map(|(vi_name, en_name, _)| if vi { *vi_name } else { *en_name })
        .unwrap_or(if vi { "Tùy chỉnh" } else { "Custom" });
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .width(112.0)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for (vi_name, en_name, value) in choices {
                changed |= ui
                    .selectable_value(color, *value, if vi { *vi_name } else { *en_name })
                    .changed();
            }
        });
    changed
}

fn format_theme_size(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1_024 {
        format!("{:.0} KB", bytes as f64 / 1_024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn effect_from_index(index: u8) -> BgEffect {
    match index {
        1 => BgEffect::Sakura,
        2 => BgEffect::Rain,
        3 => BgEffect::Tsunami,
        4 => BgEffect::Snow,
        5 => BgEffect::Autumn,
        _ => BgEffect::None,
    }
}

fn effect_index(effect: BgEffect) -> u8 {
    match effect {
        BgEffect::None => 0,
        BgEffect::Sakura => 1,
        BgEffect::Rain => 2,
        BgEffect::Tsunami => 3,
        BgEffect::Snow => 4,
        BgEffect::Autumn => 5,
    }
}

fn scan_theme_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![theme_dir()];
    while let Some(dir) = pending.pop() {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.extension().and_then(|e| e.to_str()).is_some_and(|ext| {
                    ["png", "jpg", "jpeg", "bmp", "gif", "mp4"].iter().any(|candidate| ext.eq_ignore_ascii_case(candidate))
                }) {
                    files.push(path);
                }
            }
        }
    }
    files.sort_by_key(|path| path.to_string_lossy().to_lowercase());
    files
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|arg| arg == "--mcp-server") {
        ai_chat::run_embedded_mcp();
        return Ok(());
    }
    if args.iter().any(|a| a == "--login") {
        let result_file = args
            .windows(2)
            .find(|pair| pair[0] == "--result-file")
            .map(|pair| PathBuf::from(&pair[1]));
        login_webview::run_login_process(result_file);
        return Ok(());
    }
    if let Some(pos) = args.iter().position(|a| a == "--youtube") {
        let url = args.get(pos + 1).map(|s| s.as_str()).unwrap_or("https://www.youtube.com");
        let title = args
            .windows(2)
            .find(|pair| pair[0] == "--title")
            .map(|pair| pair[1].as_str())
            .unwrap_or("YouTube Player (WebView2)");
        login_webview::run_youtube_process(url, title);
        return Ok(());
    }

    if let Some(pos) = args.iter().position(|a| a == "--music") {
        let vid = args.get(pos + 1).map(|s| s.as_str()).unwrap_or("");
        let vol = args.get(pos + 2).and_then(|s| s.parse().ok()).unwrap_or(50);
        let auto_loop = args.get(pos + 3).map(|s| s == "1").unwrap_or(true);
        if !vid.is_empty() {
            music_player::run_music_process(vid, vol, auto_loop);
        }
        return Ok(());
    }

    let mutex = SingletonMutex::acquire();
    let has_license = license::check_saved_license(&load_config().encrypted_license).is_some();

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(if has_license { [1180.0, 740.0] } else { [1096.0, 457.0] })
        .with_min_inner_size(if has_license { [940.0, 620.0] } else { [1096.0, 457.0] })
        .with_decorations(has_license)
        .with_resizable(has_license);
    if let Some((rgba, width, height)) = load_tanka_logo_rgba() {
        viewport = viewport.with_icon(std::sync::Arc::new(egui::IconData {
            rgba,
            width,
            height,
        }));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Tanka",
        options,
        Box::new(|cc| Ok(Box::new(LauncherApp::new(cc, mutex)))),
    )
}

fn load_tanka_logo_rgba() -> Option<(Vec<u8>, u32, u32)> {
    const LOGO_BYTES: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/TankaAnimated.gif"));
    use image::AnimationDecoder;
    let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(LOGO_BYTES)).ok()?;
    let img = decoder.into_frames().next()?.ok()?.into_buffer();
    let side = img.width().min(img.height());
    let x0 = (img.width() - side) / 2;
    let y0 = (img.height() - side) / 2;
    let mut rgba = image::imageops::crop_imm(&img, x0, y0, side, side).to_image();
    let (w, h) = rgba.dimensions();
    let cx = w as f32 / 2.0;
    let cy = h as f32 / 2.0;
    let r = cx.min(cy) - 2.0;
    let r2 = r * r;
    for (x, y, px) in rgba.enumerate_pixels_mut() {
        let dx = x as f32 - cx;
        let dy = y as f32 - cy;
        if dx * dx + dy * dy > r2 {
            px[3] = 0;
        }
    }
    Some((rgba.into_raw(), w, h))
}

fn load_tanka_logo_frames() -> Vec<(egui::ColorImage, Duration)> {
    const LOGO_BYTES: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/TankaAnimated.gif"));
    use image::AnimationDecoder;
    let Ok(decoder) = image::codecs::gif::GifDecoder::new(Cursor::new(LOGO_BYTES)) else { return Vec::new() };
    decoder.into_frames().filter_map(Result::ok).map(|frame| {
        let (numer, denom) = frame.delay().numer_denom_ms();
        let delay = Duration::from_millis((numer / denom.max(1)).max(30) as u64);
        let rgba = frame.into_buffer();
        let side = rgba.width().min(rgba.height());
        let x0 = (rgba.width() - side) / 2;
        let y0 = (rgba.height() - side) / 2;
        let mut rgba = image::imageops::crop_imm(&rgba, x0, y0, side, side).to_image();
        let cx = side as f32 / 2.0;
        let cy = side as f32 / 2.0;
        let radius2 = (cx - 1.0) * (cy - 1.0);
        for (x, y, pixel) in rgba.enumerate_pixels_mut() {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            if dx * dx + dy * dy > radius2 { pixel[3] = 0; }
        }
        let size = [rgba.width() as usize, rgba.height() as usize];
        (egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()), delay)
    }).collect()
}

fn setup_vietnamese_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let font_paths = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
    ];

    for path in font_paths {
        if let Ok(font_data) = std::fs::read(path) {
            fonts.font_data.insert(
                "vietnamese_font".to_owned(),
                egui::FontData::from_owned(font_data),
            );
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.insert(0, "vietnamese_font".to_owned());
            }
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.push("vietnamese_font".to_owned());
            }
            break;
        }
    }

    // Make sure the requested maple-leaf ornament has a glyph on Windows.
    if let Ok(font_data) = std::fs::read(r"C:\Windows\Fonts\seguiemj.ttf") {
        fonts.font_data.insert(
            "emoji_font".to_owned(),
            egui::FontData::from_owned(font_data),
        );
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            family.push("emoji_font".to_owned());
        }
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            family.push("emoji_font".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

fn local_hour() -> u16 {
    unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }.wHour
}
