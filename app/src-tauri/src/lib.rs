/*! bili-lite 核心：Tauri 命令、并发编排、缓存 */

pub mod bili;
pub mod commands;
pub mod github;
pub mod md5sm;
pub mod state;

use state::Cache;
use std::path::PathBuf;

/// WebView2 用户数据目录候选（按优先级）。
///
/// 背景：tauri 在 Windows 上强制把 data_directory 设为 app_local_data_dir()
/// （见 tauri-2.13.0/src/manager/webview.rs:592-596），并在目录不存在时 create_dir_all。
/// 若该目录不可写（受限账户/沙箱/杀软拦截），tauri 直接报 "拒绝访问 (os error 5)"，
/// 或者 WebView2 创建环境时报 0x8000FFFF（灾难性故障）。这里改成多个候选依次尝试。
fn data_dir_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(v) = std::env::var_os("BILI_LITE_DATA_DIR") {
        if !v.is_empty() {
            out.push(PathBuf::from(v));
        }
    }
    if let Ok(p) = std::env::var("LOCALAPPDATA") {
        out.push(PathBuf::from(p).join("bili-lite").join("EBWebView"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("bili-lite-data"));
        }
    }
    out.push(std::env::temp_dir().join("bili-lite-data"));
    out
}

fn writable(dir: &PathBuf) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".bili-lite-write-test");
    match std::fs::write(&probe, b"ok") {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(Cache::new())
        .invoke_handler(tauri::generate_handler![
            commands::resolve,
            commands::copy_text,
            commands::sm_url,
            commands::play_url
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
            let mut opened = false;
            for dir in data_dir_candidates() {
                if !writable(&dir) {
                    eprintln!("[bili-lite] data dir not writable: {:?}", dir);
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
                        opened = true;
                        break;
                    }
                    Err(e) => {
                        eprintln!("[bili-lite] webview failed at {:?}: {e}", dir);
                        last_err = e.to_string();
                    }
                }
            }
            if !opened {
                return Err(format!("无法创建窗口（WebView2 初始化失败）：{last_err}").into());
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running bili-lite");
}
