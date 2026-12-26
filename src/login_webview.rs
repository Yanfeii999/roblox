use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::window::WindowBuilder;
use wry::{WebContext, WebViewBuilder};

enum UserEvent {
    CheckCookie,
}

/// Chạy cửa sổ WebView2 trên main thread của subprocess `--login`.
/// Dùng `ControlFlow::Wait` + `EventLoopProxy` để không làm đơ giao diện WebView2.
pub fn run_login_process(result_file: Option<PathBuf>) {

    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let Ok(window) = WindowBuilder::new()
        .with_title("Đăng nhập Roblox (WebView2)")
        .with_inner_size(tao::dpi::LogicalSize::new(520.0, 720.0))
        .build(&event_loop)
    else {
        return;
    };

    let user_data_dir = std::env::temp_dir().join(format!("rbx_login_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&user_data_dir);
    let _ = std::fs::create_dir_all(&user_data_dir);

    let mut web_context = WebContext::new(Some(user_data_dir.clone()));
    let Ok(webview) = WebViewBuilder::with_web_context(&mut web_context)
        .with_url("https://www.roblox.com/login")
        .build(&window)
    else {
        return;
    };

    // Thread nền gửi tín hiệu kiểm tra cookie mỗi 300ms, giữ UI thread hoàn toàn mượt
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(100));
        if proxy.send_event(UserEvent::CheckCookie).is_err() {
            break;
        }
    });

    let captured_cookie = Arc::new(Mutex::new(None::<String>));
    let cookie_clone = Arc::clone(&captured_cookie);
    let load_failed = Arc::new(Mutex::new(false));
    let load_failed_clone = Arc::clone(&load_failed);
    let load_ok = Arc::new(Mutex::new(false));
    let load_ok_clone = Arc::clone(&load_ok);

    event_loop.run_return(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::CheckCookie) => {
                if load_failed_clone.lock().map(|g| *g).unwrap_or(false) {
                    *control_flow = ControlFlow::Exit;
                }
                let ok = Arc::clone(&load_ok_clone);
                let _ = webview.evaluate_script_with_callback(
                    "document.body ? document.body.innerText.slice(0,1000) : ''",
                    move |result| {
                        if result.contains("Sign in") || result.contains("ROBLOX") || result.contains("Username") {
                            if let Ok(mut g) = ok.lock() { *g = true; }
                        }
                    },
                );
                if let Ok(cookies) = webview.cookies_for_url("https://www.roblox.com/") {
                    for cookie in cookies {
                        if cookie.name() == ".ROBLOSECURITY" && !cookie.value().is_empty() {
                            if let Ok(mut guard) = cookie_clone.lock() {
                                *guard = Some(cookie.value().to_string());
                            }
                            *control_flow = ControlFlow::Exit;
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
    });

    if let Some(path) = result_file {
        if load_failed.lock().map(|g| *g).unwrap_or(false) {
            let _ = std::fs::write(&path, "TANKA_LOAD_FAILED");
        } else if let Ok(guard) = captured_cookie.lock() {
            if let Some(cookie) = guard.as_ref() {
                if let Ok(mut file) = std::fs::File::create(path) {
                    let _ = file.write_all(cookie.as_bytes());
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&user_data_dir);
}

/// Gọi chính file .exe hiện tại với tham số `--login` để mở cửa sổ đăng nhập an toàn.
pub fn open_login_window(proxy: Option<&str>) -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let result_file = std::env::temp_dir().join(format!(
        "rbx_login_result_{}_{}.txt",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
    ));
    let _ = std::fs::remove_file(&result_file);
    let browser_args = match proxy {
        Some(p) => format!("--proxy-server={}", p),
        None => String::from("--no-proxy-server"),
    };
    let mut child = Command::new(exe)
        .arg("--login")
        .arg("--result-file")
        .arg(&result_file)
        .env("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", &browser_args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => thread::sleep(Duration::from_millis(200)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&result_file);
                return None;
            }
        }
    }

    let cookie = std::fs::read_to_string(&result_file).ok();
    let _ = std::fs::remove_file(result_file);
    cookie.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty())
}

pub fn run_youtube_process(url: &str, title: &str) {
    let event_loop = EventLoopBuilder::<()>::with_user_event().build();
    let Ok(window) = WindowBuilder::new()
        .with_title(title)
        .with_inner_size(tao::dpi::LogicalSize::new(960.0, 600.0))
        .build(&event_loop)
    else {
        return;
    };

    let user_data_dir = std::env::temp_dir().join(format!("rbx_yt_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&user_data_dir);
    let mut web_context = WebContext::new(Some(user_data_dir.clone()));
    let adblock_js = r#"
        (function() {
            const style = document.createElement('style');
            style.textContent = 'ytd-ad-slot-renderer, ytd-banner-promo-renderer, #masthead-ad, .ytp-ad-overlay-container, .ytp-ad-message-container, ytd-promoted-sparkles-web-renderer { display: none !important; }';
            (document.head || document.documentElement).appendChild(style);
            setInterval(() => {
                const skips = document.querySelectorAll('.ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button, [id^="skip-button"] button, .ytp-ad-skip-button-container, [class*="skip-ad"] button, [class*="skip-button"]');
                skips.forEach(b => {
                    try {
                        b.click();
                        b.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
                    } catch(e) {}
                });
                document.querySelectorAll('button, [role="button"]').forEach(b => {
                    const txt = (b.textContent || '').trim().toLowerCase();
                    const aria = (b.getAttribute('aria-label') || '').toLowerCase();
                    if (txt === 'bỏ qua' || txt === 'skip' || txt === 'skip ad' || txt === 'skip ads' || aria.includes('bỏ qua') || aria.includes('skip')) {
                        try {
                            b.click();
                            b.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
                        } catch(e) {}
                    }
                });
                const adVideo = document.querySelector('.ad-showing video, .ad-interrupting video');
                if (adVideo) {
                    adVideo.muted = true;
                    adVideo.playbackRate = 16;
                    if (isFinite(adVideo.duration) && adVideo.duration > 0) {
                        adVideo.currentTime = adVideo.duration;
                    }
                }
                const player = document.getElementById('movie_player');
                if (player && typeof player.getAvailableQualityLevels === 'function' && !window.__maxQSet) {
                    const levels = player.getAvailableQualityLevels();
                    if (levels && levels.length > 0 && levels[0] !== 'auto') {
                        try {
                            player.setPlaybackQualityRange(levels[0], levels[0]);
                            player.setPlaybackQuality(levels[0]);
                            window.__maxQSet = true;
                        } catch(e) {}
                    }
                }
            }, 150);
        })();
    "#;
    let Ok(_webview) = WebViewBuilder::with_web_context(&mut web_context)
        .with_initialization_script(adblock_js)
        .with_url(url)
        .build(&window)
    else {
        return;
    };

    let mut el = event_loop;
    el.run_return(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
    let _ = std::fs::remove_dir_all(&user_data_dir);
}

pub fn open_youtube_window(url: &str, lang: &str) {
    open_web_window(url, lang, "YouTube Player (WebView2)");
}

pub fn open_web_window(url: &str, lang: &str, title: &str) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe)
            .arg("--youtube")
            .arg(url)
            .arg("--title")
            .arg(title)
            .env(
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                format!("--lang={} --enable-gpu-rasterization --enable-zero-copy --ignore-gpu-blocklist", lang),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}
