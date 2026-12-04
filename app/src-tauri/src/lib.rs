/*! bili-lite 核心：Tauri 命令、窗口、缓存
 *
 * 设计约束（0.2.0）：
 * - 业务数据不落盘：缓存只在内存；运行期唯一会写的地方是 WebView2 的用户数据目录，
 *   且固定放在 %TEMP%\\bili-lite\\EBWebView（可用 BILI_LITE_DATA_DIR 覆盖，排障用）。
 * - 不读本地配置、不写日志文件、不留历史。
 */

pub mod bili;
pub mod commands;
pub mod md5sm;
pub mod state;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use state::Cache;
use std::sync::atomic::Ordering;
use tauri::Manager;

/// 「神马」窗口是否还在：用户关掉后要重建，不能对已销毁的窗口 navigate。
pub static SM_ALIVE: AtomicBool = AtomicBool::new(false);

/// 运行期上下文：本次实际使用的 WebView2 数据目录（「神马」窗口要复用同一个）。
pub struct WebData {
    pub dir: Mutex<Option<PathBuf>>,
}

/// 数据目录候选：默认只有 %TEMP% 一处；BILI_LITE_DATA_DIR 仅作排障逃生门。
fn data_dir_candidates() -> Vec<PathBuf> {
    if let Some(v) = std::env::var_os("BILI_LITE_DATA_DIR") {
        if !v.is_empty() {
            return vec![PathBuf::from(v)];
        }
    }
    vec![std::env::temp_dir().join("bili-lite").join("EBWebView")]
}

fn writable(dir: &PathBuf) -> bool {
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!("[bili-lite] create_dir_all({:?}) failed: {:?}", dir, e);
        return false;
    }
    let probe = dir.join(".bili-lite-write-test");
    match std::fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(e) => {
            eprintln!("[bili-lite] write({:?}) failed: {:?}", probe, e);
            false
        }
    }
}

/// 自带 WebView2 固定版：exe 同目录 runtime/WebView2/msedgewebview2.exe 存在时优先用它。
fn setup_bundled_webview2() {
    if std::env::var_os("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER").is_some() {
        return;
    }
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    else {
        return;
    };
    let runtime = dir.join("runtime").join("WebView2");
    if runtime.join("msedgewebview2.exe").exists() {
        std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", &runtime);
    }
}

pub fn run() {
    setup_bundled_webview2();

    // cookie.txt 只在启动时读一次；界面可热重载
    let (loaded, items) = bili::load_cookie();
    if loaded {
        eprintln!("[bili-lite] cookie.txt: {} 项", items);
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .on_window_event(|window, event| {
            if window.label() == "sm" && matches!(event, tauri::WindowEvent::Destroyed) {
                SM_ALIVE.store(false, Ordering::Relaxed);
            }
        })
        .manage(Cache::new())
        .manage(WebData {
            dir: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            commands::search,
            commands::search_up,
            commands::up_videos_by,
            commands::prepare_play,
            commands::open_window,
            commands::cookie_status,
            commands::reload_cookie,
            commands::copy_text,
            commands::sm_url
        ])
        .setup(|app| {
            let cfg = app.config().app.windows.first().cloned();
            let title = cfg
                .as_ref()
                .map(|c| c.title.clone())
                .unwrap_or_else(|| "bili-lite".into());
            let (w, h) = cfg
                .as_ref()
                .map(|c| (c.width, c.height))
                .unwrap_or((1180.0, 820.0));
            let (minw, minh) = cfg
                .as_ref()
                .map(|c| (c.min_width.unwrap_or(900.0), c.min_height.unwrap_or(620.0)))
                .unwrap_or((900.0, 620.0));

            let mut last_err = String::new();
            for dir in data_dir_candidates() {
                if !writable(&dir) {
                    eprintln!("[bili-lite] data dir not writable: {:?}", dir);
                    last_err = format!("目录不可写：{}", dir.display());
                    continue;
                }
                let res = tauri::WebviewWindowBuilder::new(
                    app,
                    "main",
                    tauri::WebviewUrl::App("index.html".into()),
                )
                .title(title.clone())
                .inner_size(w, h)
                .min_inner_size(minw, minh)
                .center()
                .visible(true)
                .zoom_hotkeys_enabled(false)
                .data_directory(dir.clone())
                .build();
                match res {
                    Ok(_) => {
                        eprintln!("[bili-lite] webview data dir: {:?}", dir);
                        if let Ok(mut slot) = app.state::<WebData>().dir.lock() {
                            *slot = Some(dir.clone());
                        }
                        return Ok(());
                    }
                    Err(e) => {
                        eprintln!("[bili-lite] webview failed at {:?}: {e}", dir);
                        last_err = e.to_string();
                    }
                }
            }
            Err(format!(
                "无法创建窗口（WebView2 初始化失败）：{last_err}\n试试设置环境变量 BILI_LITE_DATA_DIR 指向可写目录；自带版请确认 runtime/WebView2 目录完整。"
            )
            .into())
        })
        .run(tauri::generate_context!())
        .expect("error while running bili-lite");
}
