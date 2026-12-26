use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStderr, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::WindowBuilderExtWindows;
use tao::window::WindowBuilder;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
    TH32CS_SNAPPROCESS,
};
use wry::{WebContext, WebViewBuilder};

pub fn music_dir() -> PathBuf {
    let dir = crate::app_data::music_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn playlist_file() -> PathBuf {
    music_dir().join("playlist.json")
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MusicTrack {
    pub title: String,
    pub source: String,
    pub target: String,
    pub raw_url: String,
}

#[derive(Clone)]
enum MusicCommand {
    Pause,
    Resume,
    Volume(u32),
    Loop(bool),
    Stop,
}

pub struct MusicPlayer {
    pub playlist: Vec<MusicTrack>,
    pub current_idx: usize,
    pub selected_idx: Option<usize>,
    pub volume: u32,
    pub is_playing: bool,
    pub is_paused: bool,
    pub auto_loop: bool,
    pub last_error: Option<String>,
    started_at: Option<Instant>,
    elapsed_before_pause: Duration,
    child: Option<Child>,
    child_stdin: Option<ChildStdin>,
    child_stderr: Option<ChildStderr>,
}

impl Default for MusicPlayer {
    fn default() -> Self {
        let mut player = Self {
            playlist: std::fs::read(playlist_file())
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default(),
            current_idx: 0,
            selected_idx: None,
            volume: 100,
            is_playing: false,
            is_paused: false,
            auto_loop: true,
            last_error: None,
            started_at: None,
            elapsed_before_pause: Duration::ZERO,
            child: None,
            child_stdin: None,
            child_stderr: None,
        };
        player.scan_local_music();
        player
    }
}

impl Drop for MusicPlayer {
    fn drop(&mut self) {
        self.stop();
        self.save_playlist();
    }
}

impl MusicPlayer {
    pub fn save_playlist(&self) {
        if let Ok(data) = serde_json::to_vec_pretty(&self.playlist) {
            let _ = std::fs::write(playlist_file(), data);
        }
    }

    pub fn scan_local_music(&mut self) {
        let dir = music_dir();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    if ["mp3", "wav", "ogg", "m4a", "flac"]
                        .iter()
                        .any(|supported| ext.eq_ignore_ascii_case(supported))
                    {
                        self.add_local_file(&path.to_string_lossy());
                    }
                }
            }
        }
    }

    pub fn add_local_file(&mut self, path: &str) -> bool {
        let path = PathBuf::from(path.trim());
        if !path.is_file() {
            return false;
        }
        let supported = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| ["mp3", "wav", "ogg", "m4a", "flac"].iter().any(|v| e.eq_ignore_ascii_case(v)))
            .unwrap_or(false);
        if !supported {
            return false;
        }
        let target = path.to_string_lossy().to_string();
        if self.playlist.iter().any(|track| track.target.eq_ignore_ascii_case(&target)) {
            return false;
        }
        let title = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        self.playlist.push(MusicTrack {
            title,
            source: "Tệp cục bộ".into(),
            target: target.clone(),
            raw_url: target,
        });
        self.save_playlist();
        true
    }

    pub fn add_track(&mut self, title: &str, url: &str) -> Option<usize> {
        let input = url.trim();
        if let Some(path) = local_path_from_input(input) {
            if let Some(index) = self.playlist.iter().position(|track| track.target.eq_ignore_ascii_case(&path)) {
                return Some(index);
            }
            let added = self.add_local_file(&path);
            if added && !title.trim().is_empty() {
                if let Some(track) = self.playlist.last_mut() {
                    track.title = title.trim().to_string();
                    self.save_playlist();
                }
            }
            return added.then_some(self.playlist.len().saturating_sub(1));
        }
        let (target, source, default_title) = if let Some(vid) = extract_youtube_id(input) {
            (vid.clone(), "YouTube Audio".to_string(), format!("YouTube ({})", vid))
        } else if input.starts_with("https://") || input.starts_with("http://") {
            let source = if input.contains("spotify.com") { "Spotify" }
                else if input.contains("music.apple.com") { "Apple Music" }
                else if input.contains("zingmp3.vn") { "Zing MP3" }
                else if input.contains("soundcloud.com") { "SoundCloud" }
                else { "Web" };
            (input.to_string(), source.to_string(), source.to_string())
        } else {
            return None;
        };
        if let Some(index) = self.playlist.iter().position(|track| track.target == target) {
            return Some(index);
        }
        self.playlist.push(MusicTrack {
            title: if title.trim().is_empty() { default_title } else { title.trim().to_string() },
            source,
            target,
            raw_url: input.to_string(),
        });
        self.save_playlist();
        Some(self.playlist.len() - 1)
    }

    pub fn play_current(&mut self) {
        self.stop();
        self.last_error = None;
        let Some(target) = self.playlist.get(self.current_idx).map(|track| track.target.clone()) else {
            self.last_error = Some("Không có bài nhạc để phát.".into());
            return;
        };
        let _ = std::fs::remove_file(std::env::temp_dir().join("tanka_music_duration.txt"));
        if let Some(id) = extract_youtube_id(&target) {
            std::thread::spawn(move || {
                if let Ok(body) = reqwest::blocking::get(format!("https://www.youtube.com/watch?v={}", id)).and_then(|r| r.text()) {
                    if let Some(pos) = body.find("\"lengthSeconds\":\"") {
                        let rest = &body[pos + 17..];
                        let secs: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                        if !secs.is_empty() {
                            let _ = std::fs::write(std::env::temp_dir().join("tanka_music_duration.txt"), secs);
                        }
                    }
                }
            });
        }
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => {
                self.last_error = Some(format!("Không tìm thấy ứng dụng phát nhạc: {}", error));
                return;
            }
        };
        match Command::new(exe)
            .arg("--music")
            .arg(&target)
            .arg(self.volume.to_string())
            .arg(if self.auto_loop { "1" } else { "0" })
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(mut child) => {
                self.child_stdin = child.stdin.take();
                self.child_stderr = child.stderr.take();
                self.child = Some(child);
                self.is_playing = true;
                self.is_paused = false;
                self.started_at = Some(Instant::now());
                self.elapsed_before_pause = Duration::ZERO;
            }
            Err(error) => {
                self.last_error = Some(format!("Không mở được trình phát nhạc: {}", error));
            }
        }
    }

    fn send_command(&mut self, command: &str) {
        if let Some(stdin) = self.child_stdin.as_mut() {
            let _ = writeln!(stdin, "{}", command);
            let _ = stdin.flush();
        }
    }

    pub fn toggle_pause(&mut self) {
        if !self.is_playing {
            return;
        }
        self.is_paused = !self.is_paused;
        if self.is_paused {
            self.elapsed_before_pause = self.current_elapsed();
            self.started_at = None;
        } else {
            self.started_at = Some(Instant::now());
        }
        self.send_command(if self.is_paused { "pause" } else { "resume" });
        if let Some(child) = &self.child {
            suspend_process(child.id(), self.is_paused);
        }
    }

    pub fn current_elapsed(&self) -> Duration {
        self.elapsed_before_pause + self.started_at.map(|started| started.elapsed()).unwrap_or_default()
    }

    pub fn set_volume(&mut self, volume: u32) {
        self.volume = volume.min(100);
        self.send_command(&format!("volume:{}", self.volume));
    }

    pub fn set_auto_loop(&mut self, enabled: bool) {
        self.auto_loop = enabled;
        self.send_command(if enabled { "loop:1" } else { "loop:0" });
    }

    pub fn prev_track(&mut self) {
        if self.playlist.is_empty() { return; }
        self.current_idx = if self.current_idx == 0 { self.playlist.len() - 1 } else { self.current_idx - 1 };
        self.play_current();
    }

    pub fn next_track(&mut self) {
        if self.playlist.is_empty() { return; }
        self.current_idx = (self.current_idx + 1) % self.playlist.len();
        self.play_current();
    }

    pub fn stop(&mut self) {
        self.send_command("stop");
        self.child_stdin.take();
        self.child_stderr.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.is_playing = false;
        self.is_paused = false;
        self.started_at = None;
        self.elapsed_before_pause = Duration::ZERO;
    }

    pub fn refresh_process_state(&mut self) {
        let exit_status = self.child.as_mut().and_then(|child| child.try_wait().ok()).flatten();
        if let Some(status) = exit_status {
            let mut details = String::new();
            if let Some(mut stderr) = self.child_stderr.take() {
                let _ = stderr.read_to_string(&mut details);
            }
            self.last_error = Some(if details.trim().is_empty() {
                format!("Trình phát nhạc đã thoát sớm ({})", status)
            } else {
                details.trim().to_string()
            });
            self.child.take();
            self.child_stdin.take();
            self.is_playing = false;
            self.is_paused = false;
            self.started_at = None;
            self.elapsed_before_pause = Duration::ZERO;
        }
    }
}

fn local_path_from_input(input: &str) -> Option<String> {
    let path = input.strip_prefix("file:///").unwrap_or(input);
    if PathBuf::from(path).is_file() { Some(path.to_string()) } else { None }
}

fn extract_youtube_id(url: &str) -> Option<String> {
    let u = url.trim();
    if let Some(pos) = u.find("v=") {
        let id: String = u[pos + 2..].chars().take_while(|&c| c != '&' && c != '#').collect();
        if !id.is_empty() { return Some(id); }
    }
    if let Some(pos) = u.find("youtu.be/") {
        let id: String = u[pos + 9..].chars().take_while(|&c| c != '?' && c != '/').collect();
        if !id.is_empty() { return Some(id); }
    }
    if u.len() == 11 && !u.contains('/') { return Some(u.to_string()); }
    None
}

fn set_webview_volume(script_target: &str, volume: u32) -> String {
    let muted = volume == 0;
    if script_target == "local" {
        format!(
            "const a=document.querySelector('audio');if(a){{a.muted={muted};a.volume=1.0;}}"
        )
    } else {
        format!(
            "window.__rbxMuted={muted};const p=document.getElementById('movie_player');if(p){{if(window.__rbxMuted)p.mute();else{{p.unMute();p.setVolume(100);}}}}const v=document.querySelector('video');if(v){{v.muted=window.__rbxMuted;v.volume=1.0;}}"
        )
    }
}

fn apply_command(webview: &wry::WebView, target_kind: &str, command: MusicCommand) {
    match &command {
        MusicCommand::Pause => { let _ = set_process_audio_volume(std::process::id(), 0); }
        MusicCommand::Resume => { let _ = set_process_audio_volume(std::process::id(), 100); }
        _ => {}
    }
    let script = match command {
        MusicCommand::Pause => "window.__rbxPaused=true;const p=document.getElementById('movie_player');if(p&&p.pauseVideo)p.pauseVideo();const m=document.querySelector('audio,video');if(m)m.pause();".to_string(),
        MusicCommand::Resume => "window.__rbxPaused=false;const p=document.getElementById('movie_player');if(p&&p.playVideo)p.playVideo();const m=document.querySelector('audio,video');if(m)m.play().catch(()=>{});".to_string(),
        MusicCommand::Volume(volume) => {
            let _ = set_process_audio_volume(std::process::id(), volume);
            set_webview_volume(target_kind, volume)
        }
        MusicCommand::Loop(enabled) if target_kind == "local" => format!("const a=document.querySelector('audio');if(a)a.loop={};", enabled),
        MusicCommand::Loop(enabled) => format!("window.__rbxAutoLoop={};", enabled),
        MusicCommand::Stop => "const m=document.querySelector('audio,video');if(m){m.pause();m.currentTime=0;}".to_string(),
    };
    let _ = webview.evaluate_script(&script);
}

/// Hidden WebView2 music worker. The parent controls playback over the child stdin pipe.
pub fn run_music_process(item: &str, volume: u32, auto_loop: bool) {
    std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--autoplay-policy=no-user-gesture-required");
    let event_loop = EventLoopBuilder::<MusicCommand>::with_user_event().build();
    let proxy: EventLoopProxy<MusicCommand> = event_loop.create_proxy();
    let window = match WindowBuilder::new()
        .with_position(LogicalPosition::new(-32000.0, -32000.0))
        .with_inner_size(LogicalSize::new(320.0, 240.0))
        .with_decorations(false)
        .with_skip_taskbar(true)
        .build(&event_loop)
    {
        Ok(window) => window,
        Err(error) => {
            eprintln!("Không tạo được cửa sổ trình phát nhạc: {}", error);
            return;
        }
    };

    let is_local = PathBuf::from(item).is_file();
    let target_kind = if is_local { "local" } else { "youtube" };
    let user_data_dir = std::env::temp_dir().join(format!("rbx_music_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&user_data_dir);
    let mut web_context = WebContext::new(Some(user_data_dir));
    let initially_muted = volume == 0;

    let webview = if is_local {
        let encoded = urlencoding::encode(&item.replace('\\', "/"))
            .replace("%2F", "/")
            .replace("%3A", ":");
        let file_url = format!("file:///{}", encoded.trim_start_matches('/'));
        let loop_attr = if auto_loop { " loop" } else { "" };
        let html = format!(
            r#"<!doctype html><html><body><audio id="audio" src="{}" autoplay{}></audio><script>const a=document.getElementById('audio');a.volume=1.0;a.muted={};a.play().catch(()=>{{}});</script></body></html>"#,
            file_url, loop_attr, initially_muted
        );
        WebViewBuilder::with_web_context(&mut web_context)
            .with_html(html)
            .with_autoplay(true)
            .build(&window)
    } else {
        let yt_url = if item.contains("spotify.com/") {
            item.replacen("open.spotify.com/", "open.spotify.com/embed/", 1)
        } else if item.contains("music.apple.com/") {
            item.replacen("music.apple.com/", "embed.music.apple.com/", 1)
        } else if item.starts_with("http://") || item.starts_with("https://") {
            item.to_string()
        } else {
            format!("https://www.youtube.com/watch?v={}&autoplay=1", item)
        };
        let init_js = format!(
            r#"window.__rbxAutoLoop={};window.__rbxMuted={};setInterval(()=>{{const muted=window.__rbxMuted;const p=document.getElementById('movie_player');if(p){{if(muted)p.mute();else{{p.unMute();p.setVolume(100);}}}}const v=document.querySelector('video,audio');if(v){{v.muted=muted;v.volume=1.0;if(v.paused&&!window.__rbxPaused){{const b=document.querySelector('.ytp-play-button');if(b)b.click();v.play().catch(()=>{{}});}}if(window.__rbxAutoLoop&&v.ended){{v.currentTime=0;v.play().catch(()=>{{}});}}}}}},300);"#,
            auto_loop, initially_muted
        );
        WebViewBuilder::with_web_context(&mut web_context)
            .with_url(&yt_url)
            .with_initialization_script(&init_js)
            .with_autoplay(true)
            .build(&window)
    };
    let webview = match webview {
        Ok(webview) => webview,
        Err(error) => {
            eprintln!("Không khởi tạo được WebView phát nhạc: {}", error);
            return;
        }
    };

    let audio_pid = std::process::id();
    let desired_volume = Arc::new(AtomicU32::new(volume.min(100)));
    let startup_volume = Arc::clone(&desired_volume);
    std::thread::spawn(move || {
        for _ in 0..40 {
            let volume = startup_volume.load(Ordering::Relaxed);
            if set_process_audio_volume(audio_pid, volume) {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    });

    let reader_volume = Arc::clone(&desired_volume);
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in BufReader::new(stdin.lock()).lines().flatten() {
            let command = match line.trim() {
                "pause" => Some(MusicCommand::Pause),
                "resume" => Some(MusicCommand::Resume),
                "stop" => Some(MusicCommand::Stop),
                "loop:1" => Some(MusicCommand::Loop(true)),
                "loop:0" => Some(MusicCommand::Loop(false)),
                value if value.starts_with("volume:") => value[7..].parse().ok().map(MusicCommand::Volume),
                _ => None,
            };
            if let Some(command) = command {
                if let MusicCommand::Volume(volume) = &command {
                    reader_volume.store((*volume).min(100), Ordering::Relaxed);
                }
                let _ = proxy.send_event(command);
            }
        }
    });

    let mut last_duration_check = std::time::Instant::now() - Duration::from_secs(2);
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(std::time::Instant::now() + Duration::from_millis(500));
        if last_duration_check.elapsed() >= Duration::from_secs(1) {
            last_duration_check = std::time::Instant::now();
            let _ = webview.evaluate_script_with_callback(
                "(()=>{const v=document.querySelector('video,audio');return v&&isFinite(v.duration)?String(Math.floor(v.duration)):'';})()",
                |result| {
                    let secs = result.trim().trim_matches('"');
                    if !secs.is_empty() {
                        let _ = std::fs::write(std::env::temp_dir().join("tanka_music_duration.txt"), secs);
                    }
                },
            );
        }
        match event {
            Event::UserEvent(command) => apply_command(&webview, target_kind, command),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
}

/// Adjust only this music worker's Windows audio session, leaving system volume untouched.
fn set_process_audio_volume(process_id: u32, volume: u32) -> bool {
    use windows::core::{GUID, HRESULT, Interface};

    let audio_processes = process_family_ids(process_id);
    if audio_processes.is_empty() {
        return false;
    }

    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let changed_mode = HRESULT(0x80010106u32 as i32);
    if init.is_err() && init != changed_mode {
        return false;
    }

    let result = unsafe {
        (|| -> windows::core::Result<bool> {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            let count = sessions.GetCount()?;
            for index in 0..count {
                let control = sessions.GetSession(index)?;
                let control2: IAudioSessionControl2 = control.cast()?;
                if !audio_processes.contains(&control2.GetProcessId()?) {
                    continue;
                }
                let volume_control: ISimpleAudioVolume = control.cast()?;
                volume_control.SetMasterVolume((volume.min(100) as f32) / 100.0, &GUID::zeroed())?;
                volume_control.SetMute(volume == 0, &GUID::zeroed())?;
                return Ok(true);
            }
            Ok(false)
        })()
    };

    if init.is_ok() {
        unsafe { CoUninitialize() };
    }
    result.unwrap_or(false)
}

fn process_family_ids(root_process_id: u32) -> Vec<u32> {
    let mut entries = Vec::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return vec![root_process_id];
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                entries.push((entry.th32ProcessID, entry.th32ParentProcessID));
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }

    let mut family = vec![root_process_id];
    loop {
        let previous_len = family.len();
        for (pid, parent_pid) in &entries {
            if family.contains(parent_pid) && !family.contains(pid) {
                family.push(*pid);
            }
        }
        if family.len() == previous_len {
            break;
        }
    }
    family
}

fn suspend_process(pid: u32, suspend: bool) {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SUSPEND_RESUME};
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SUSPEND_RESUME, false, pid) {
            #[link(name = "ntdll")]
            extern "system" { fn NtSuspendProcess(handle: windows::Win32::Foundation::HANDLE) -> i32; fn NtResumeProcess(handle: windows::Win32::Foundation::HANDLE) -> i32; }
            if suspend { NtSuspendProcess(handle); } else { NtResumeProcess(handle); }
            let _ = windows::Win32::Foundation::CloseHandle(handle);
        }
    }
}
