/*! Tauri 命令：三栏搜索、只校验直链、应用内播放 / 神马窗口 */

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::bili::{self, BiliError};
use crate::{md5sm, state::Cache, WebData, SM_ALIVE};
use std::sync::atomic::Ordering;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub bvid: String,
    pub title: String,
    pub pic: String,
    pub author: String,
    pub duration: i64,
    pub pubdate: i64,
    pub play_count: i64,
    pub sm_url: String,
}

impl Item {
    fn from_search(s: bili::SearchItem) -> Self {
        Item {
            sm_url: md5sm::sm_link(&s.bvid),
            bvid: s.bvid,
            title: s.title,
            pic: s.pic,
            author: s.author,
            duration: s.duration,
            pubdate: s.pubdate,
            play_count: s.play_count,
        }
    }
}

fn norm_limit(limit: u32) -> usize {
    limit.clamp(1, 20) as usize
}

fn is_bvid(raw: &str) -> bool {
    let t = raw.trim();
    t.len() == 12 && t.starts_with("BV") && t[2..].chars().all(|c| c.is_ascii_alphanumeric())
}

fn adjust(score: i32, fans: i64) -> i32 {
    let decades = ((fans.max(0) as f64 + 1.0).log10() * 10.0) as i32;
    score + decades.clamp(0, 60)
}

async fn bv_item(bvid: &str) -> Result<Item, String> {
    let d = bili::detail(bvid).await.map_err(|e| e.to_string())?;
    Ok(Item {
        title: d.title,
        pic: d.pic,
        author: d.author,
        duration: d.duration,
        pubdate: d.pubdate,
        bvid: d.bvid,
        play_count: 0,
        sm_url: md5sm::sm_link(bvid),
    })
}

/// 第一栏：B 站默认搜索（综合排序，1 次请求，不做任何校验）。
#[tauri::command]
pub async fn search(
    keyword: String,
    limit: u32,
    order: Option<String>,
) -> Result<Value, String> {
    let query = keyword.trim().to_string();
    if query.is_empty() {
        return Err("先输入要搜的内容".to_string());
    }
    let limit = norm_limit(limit);

    if is_bvid(&query) {
        let item = bv_item(&query).await?;
        return Ok(json!({
            "mode": "bv",
            "keyword": query,
            "items": [item],
            "errors": [],
        }));
    }

    let order = match order.as_deref() {
        Some("pubdate") => "pubdate",
        Some("click") => "click",
        _ => "totalrank",
    };
    let list = bili::search_videos_page(&query, order, 1, limit)
        .await
        .map_err(|e| e.to_string())?;
    let items: Vec<Item> = list.into_iter().map(Item::from_search).collect();
    let mut errors: Vec<String> = Vec::new();
    if items.is_empty() {
        errors.push(format!("没搜到「{}」相关的视频，换个词再试", query));
    }
    Ok(json!({
        "mode": "keyword",
        "keyword": query,
        "items": items,
        "errors": errors,
    }))
}

/// 第三栏：找 UP 主（1 次 bili_user + 最多 3 次视频搜索），带候选芯片。
#[tauri::command]
pub async fn search_up(name: String, limit: u32) -> Result<Value, String> {
    let query = name.trim().to_string();
    if query.is_empty() {
        return Err("先输入 UP 主名字".to_string());
    }
    let limit = norm_limit(limit);

    if is_bvid(&query) {
        let item = bv_item(&query).await?;
        return Ok(json!({
            "mode": "bv",
            "keyword": query,
            "user": Value::Null,
            "candidates": [],
            "items": [item],
            "errors": [],
        }));
    }

    let users = bili::search_users(&query).await.map_err(|e| e.to_string())?;
    let mut ranked: Vec<(i32, bili::User)> = users
        .into_iter()
        .map(|user| (adjust(bili::name_score(&query, &user.name), user.fans), user))
        .filter(|(score, user)| *score >= 400 && user.videos > 0)
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.fans.cmp(&a.1.fans)));

    let candidates: Vec<Value> = ranked
        .iter()
        .take(4)
        .map(|(score, user)| {
            json!({
                "mid": user.mid,
                "name": user.name,
                "fans": user.fans,
                "videos": user.videos,
                "score": score,
            })
        })
        .collect();

    if ranked.is_empty() {
        return Ok(json!({
            "mode": "up",
            "keyword": query,
            "user": Value::Null,
            "candidates": [],
            "items": [],
            "errors": [format!("没找到叫「{}」的 UP 主：可以换个名字，或去「找关键词」栏搜内容", query)],
        }));
    }

    let mut errors: Vec<String> = Vec::new();
    let mut items: Vec<Item> = Vec::new();
    let mut picked: Option<&bili::User> = None;
    for (_, user) in ranked.iter().take(3) {
        match bili::up_videos(&user.name, limit).await {
            Ok(list) if !list.is_empty() => {
                items = list.into_iter().map(Item::from_search).collect();
                picked = Some(user);
                break;
            }
            Ok(_) => continue,
            Err(BiliError::Risk) => {
                errors.push("B站风控，歇几秒再试".to_string());
                break;
            }
            Err(e) => {
                errors.push(e.to_string());
                break;
            }
        }
    }

    let user = picked.or_else(|| ranked.first().map(|(_, u)| u)).unwrap();
    if items.is_empty() && errors.is_empty() {
        errors.push(format!(
            "「{}」（mid {}）名下没搜到视频投稿：可能只发动态/专栏，换个 UP 或去「找关键词」栏",
            user.name, user.mid
        ));
    }

    Ok(json!({
        "mode": "up",
        "keyword": query,
        "user": {
            "mid": user.mid,
            "name": user.name,
            "fans": user.fans,
            "videos": user.videos,
        },
        "candidates": candidates,
        "items": items,
        "errors": errors,
    }))
}

/// 点候选芯片：按名字取稿（不重复查用户表）。
#[tauri::command]
pub async fn up_videos_by(name: String, limit: u32) -> Result<Value, String> {
    let query = name.trim().to_string();
    if query.is_empty() {
        return Err("UP 主名字为空".to_string());
    }
    let limit = norm_limit(limit);
    let items: Vec<Item> = bili::up_videos(&query, limit)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(Item::from_search)
        .collect();
    let mut errors: Vec<String> = Vec::new();
    if items.is_empty() {
        errors.push(format!("「{}」名下没搜到视频投稿", query));
    }
    Ok(json!({ "mode": "up", "keyword": query, "items": items, "errors": errors }))
}

/// 点 ▶ / 校验徽章：只发 pagelist + playurl，两次请求。
#[tauri::command]
pub async fn prepare_play(
    bvid: String,
    page: Option<u32>,
    force: Option<bool>,
    cache: State<'_, Cache>,
) -> Result<Value, String> {
    let bvid = bvid.trim().to_string();
    if !is_bvid(&bvid) {
        return Err("不是有效的 BV 号".to_string());
    }
    let pages = bili::pagelist(&bvid).await.map_err(|e| e.to_string())?;
    if pages.is_empty() {
        return Err("拿不到分P信息".to_string());
    }
    let want = page.unwrap_or(1).max(1);
    let current = pages
        .iter()
        .find(|p| p.page == want as i64)
        .or_else(|| pages.first())
        .unwrap()
        .clone();
    let current_page = current.page.max(1) as u32;

    let key = format!("pp:{}:{}", bvid, current_page);
    let mut cached = false;
    let play = if !force.unwrap_or(false) {
        match cache.get(&key).and_then(|raw| serde_json::from_str::<bili::Play>(&raw).ok()) {
            Some(play) => {
                cached = true;
                play
            }
            None => {
                let play = bili::play(&bvid, current.cid, bili::preferred_qn())
                    .await
                    .map_err(|e| e.to_string())?;
                if let Ok(raw) = serde_json::to_string(&play) {
                    cache.put(key, raw);
                }
                play
            }
        }
    } else {
        let play = bili::play(&bvid, current.cid, bili::preferred_qn())
            .await
            .map_err(|e| e.to_string())?;
        if let Ok(raw) = serde_json::to_string(&play) {
            cache.put(key, raw);
        }
        play
    };

    let page_list: Vec<Value> = pages
        .iter()
        .map(|p| {
            json!({
                "page": p.page,
                "part": p.part,
                "cid": p.cid,
                "duration": p.duration,
            })
        })
        .collect();

    Ok(json!({
        "bvid": bvid,
        "pages": page_list,
        "currentPage": current_page,
        "part": current.part,
        "play": play,
        "smUrl": md5sm::sm_link_part(&bvid, current_page as i64),
        "cached": cached,
    }))
}

/// 在应用内第二个窗口打开神马中间页（失败时退回系统默认浏览器）。
#[tauri::command]
pub async fn open_window(app: AppHandle, url: String, title: String) -> Result<(), String> {
    let parsed = tauri::Url::parse(url.trim()).map_err(|e| format!("链接无效：{e}"))?;
    let host = parsed.host_str().unwrap_or("");
    let allowed = host == "page.sm.cn"
        || host == "www.bilibili.com"
        || host == "player.bilibili.com"
        || host.ends_with(".bilivideo.com");
    if parsed.scheme() != "https" || !allowed {
        return Err("只允许打开 B 站 / 神马 / 哔哩哔哩 CDN 的 https 链接".to_string());
    }

    let dir = app
        .state::<WebData>()
        .dir
        .lock()
        .ok()
        .and_then(|guard| guard.clone());

    if SM_ALIVE.load(Ordering::Relaxed) {
        if let Some(window) = app.get_webview_window("sm") {
            if window.navigate(parsed.clone()).is_ok() {
                let _ = window.set_title(&title);
                let _ = window.show();
                let _ = window.set_focus();
                return Ok(());
            }
            let _ = window.close();
        }
        SM_ALIVE.store(false, Ordering::Relaxed);
    }

    let mut builder = WebviewWindowBuilder::new(&app, "sm", WebviewUrl::External(parsed))
        .title(title)
        .inner_size(1000.0, 780.0)
        .min_inner_size(680.0, 500.0)
        .center()
        .visible(true)
        .zoom_hotkeys_enabled(true);
    if let Some(dir) = dir {
        builder = builder.data_directory(dir);
    }
    match builder.build() {
        Ok(_) => {
            SM_ALIVE.store(true, Ordering::Relaxed);
            Ok(())
        }
        Err(e) => {
            // 兜底：交给系统默认浏览器
            match std::process::Command::new("cmd")
                .args(["/C", "start", ""])
                .arg(url.trim())
                .spawn()
            {
                Ok(_) => Ok(()),
                Err(_) => Err(format!("应用内窗口失败（{}），也打不开默认浏览器", e)),
            }
        }
    }
}

#[tauri::command]
pub fn cookie_status() -> Value {
    let (loaded, items) = bili::load_cookie();
    let path = bili::cookie_path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    json!({ "loaded": loaded, "items": items, "path": path })
}

#[tauri::command]
pub fn reload_cookie() -> Value {
    let (loaded, items) = bili::load_cookie();
    json!({ "loaded": loaded, "items": items })
}

#[tauri::command]
pub fn copy_text(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard()
        .write_text(text)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn sm_url(bvid: String, part: Option<i64>) -> String {
    md5sm::sm_link_part(bvid.trim(), part.unwrap_or(1))
}
