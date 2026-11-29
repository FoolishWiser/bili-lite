/*! Tauri 命令层：BV/UP/关键词入口、并发编排、缓存 */

use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::State;

use crate::bili::{self, BiliError, PageInfo, Play};
use crate::github;
use crate::md5sm;
use crate::state::Cache;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub bvid: String,
    pub title: String,
    pub pic: String,
    pub author: String,
    pub duration: i64,
    pub pubdate: i64,
    pub pages: Vec<PageInfo>,
    pub play: Play,
    pub sm_url: String,
    pub sm_p1_only: bool,
    pub errors: Vec<String>,
}

fn is_bvid(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 12
        && value.starts_with("BV")
        && bytes[2..].iter().all(|b| b.is_ascii_alphanumeric())
}

fn empty_card(bvid: &str, message: &str) -> Card {
    Card {
        bvid: bvid.to_string(),
        title: message.to_string(),
        pic: String::new(),
        author: String::new(),
        duration: 0,
        pubdate: 0,
        pages: Vec::new(),
        play: Play::unavailable(message),
        sm_url: md5sm::sm_link(bvid),
        sm_p1_only: false,
        errors: vec![message.to_string()],
    }
}

async fn build_card(bvid: &str, cache: &Cache) -> Card {
    let mut errors: Vec<String> = Vec::new();

    let cached = cache
        .get(&format!("d:{}", bvid))
        .and_then(|raw| serde_json::from_str::<bili::Detail>(&raw).ok());
    let detail = match cached {
        Some(d) => Some(d),
        None => match bili::detail(bvid).await {
            Ok(d) => {
                if let Ok(raw) = serde_json::to_string(&d) {
                    cache.put(format!("d:{}", bvid), raw);
                }
                Some(d)
            }
            Err(BiliError::NotFound) => return empty_card(bvid, "视频不存在或已删除"),
            Err(e) => {
                errors.push(e.to_string());
                None
            }
        },
    };

    let (title, pic, author, duration, pubdate, pages) = match detail {
        Some(d) => (d.title, d.pic, d.author, d.duration, d.pubdate, d.pages),
        None => (String::new(), String::new(), String::new(), 0, 0, Vec::new()),
    };

    let cid = pages.first().map(|p| p.cid).unwrap_or(0);
    let mut play = Play::unavailable("未取到直链");
    if cid > 0 {
        let key = format!("p:{}:{}", bvid, cid);
        let cached_play = cache
            .get(&key)
            .and_then(|raw| serde_json::from_str::<Play>(&raw).ok());
        play = match cached_play {
            Some(p) => p,
            None => match bili::play(bvid, cid, 16).await {
                Ok(p) => {
                    if let Ok(raw) = serde_json::to_string(&p) {
                        cache.put(key, raw);
                    }
                    p
                }
                Err(e) => {
                    errors.push(e.to_string());
                    Play::unavailable(&e.to_string())
                }
            },
        };
    }

    Card {
        bvid: bvid.to_string(),
        title: if title.is_empty() {
            format!("（信息获取失败）{}", bvid)
        } else {
            title
        },
        pic,
        author,
        duration,
        pubdate,
        pages: pages.clone(),
        play,
        sm_url: md5sm::sm_link(bvid),
        sm_p1_only: pages.len() > 1,
        errors,
    }
}

async fn search_item_card(item: bili::SearchItem, cache: &Cache) -> Card {
    let mut card = build_card(&item.bvid, cache).await;
    if card.title.starts_with("（信息获取失败）") || card.title.is_empty() {
        card.title = item.title;
    }
    if card.pic.is_empty() {
        card.pic = item.pic;
    }
    if card.author.is_empty() {
        card.author = item.author;
    }
    if card.duration == 0 {
        card.duration = item.duration;
    }
    if card.pubdate == 0 {
        card.pubdate = item.pubdate;
    }
    card
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

/// 从 "owner/repo"、"https://github.com/owner/repo" 等写法里取 owner 和 repo。
fn parse_owner_repo(input: &str) -> Option<(String, String)> {
    let mut rest = input.trim().to_string();
    for prefix in [
        "https://gh-proxy.com/https://github.com/",
        "https://github.com/",
        "http://github.com/",
        "https://www.github.com/",
        "github.com/",
    ] {
        if let Some(r) = strip_prefix_ci(&rest, prefix) {
            rest = r.to_string();
            break;
        }
    }
    let trimmed = rest.trim_matches('/');
    let trimmed = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    let mut parts = trimmed.split('/');
    let owner = parts.next()?;
    let name = parts.next()?;
    if parts.next().is_some() || owner.is_empty() || name.is_empty() {
        return None;
    }
    let ok = |p: &str| {
        p.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !ok(owner) || !ok(name) {
        return None;
    }
    Some((owner.to_string(), name.to_string()))
}

fn looks_like_github(q: &str) -> bool {
    if q.to_lowercase().contains("github.com") {
        return true;
    }
    !q.contains(char::is_whitespace)
        && q.chars().filter(|c| *c == '/').count() == 1
        && parse_owner_repo(q).is_some()
}

fn user_json(user: &bili::User) -> Value {
    json!({
        "mid": user.mid,
        "name": user.name,
        "fans": user.fans,
        "videos": user.videos,
        "sign": user.sign,
    })
}

async fn build_cards(items: Vec<bili::SearchItem>, limit: usize, cache: &Cache) -> Vec<Card> {
    let total = items.len().min(limit);
    let mut cards = Vec::new();
    for chunk in items.chunks(3) {
        let futs = chunk.iter().map(|item| search_item_card(item.clone(), cache));
        let batch = futures::future::join_all(futs).await;
        cards.extend(batch);
        if cards.len() < total {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
    cards.truncate(limit);
    cards
}

async fn resolve_github(query: &str, limit: usize) -> Result<Value, String> {
    let repos = match parse_owner_repo(query) {
        Some((owner, name)) => vec![github::get_repo(&owner, &name).await?],
        None => github::search_repos(query, limit).await?,
    };
    let mut errors: Vec<String> = Vec::new();
    if repos.is_empty() {
        errors.push(format!("GitHub 没搜到和「{}」相关的仓库", query));
    }
    Ok(json!({
        "mode": "gh",
        "keyword": query,
        "user": Value::Null,
        "cards": Vec::<Value>::new(),
        "repos": repos,
        "errors": errors,
    }))
}

/// 找到 UP 主后：只给 TA 的投稿，不再偷偷退化成关键词搜索。
async fn resolve_up(user: &bili::User, limit: usize, cache: &Cache) -> Result<Value, String> {
    let items = bili::up_videos(&user.name, limit)
        .await
        .map_err(|e| e.to_string())?;
    if items.is_empty() {
        return Ok(json!({
            "mode": "up",
            "keyword": user.name,
            "user": user_json(user),
            "cards": Vec::<Value>::new(),
            "repos": Vec::<Value>::new(),
            "errors": [format!(
                "「{}」（mid {}）名下没搜到视频投稿：可能只发动态/专栏，或者把输入改成关键词（前面加 kw:）",
                user.name, user.mid
            )],
        }));
    }
    let cards = build_cards(items, limit, cache).await;
    Ok(json!({
        "mode": "up",
        "keyword": user.name,
        "user": user_json(user),
        "cards": cards,
        "repos": Vec::<Value>::new(),
        "errors": Vec::<String>::new(),
    }))
}

#[tauri::command]
pub async fn resolve(
    entry: String,
    limit: u32,
    source: Option<String>,
    cache: State<'_, Cache>,
) -> Result<Value, String> {
    let limit = limit.clamp(1, 20) as usize;
    let source = source.unwrap_or_else(|| "auto".to_string()).to_lowercase();

    let mut raw = entry.trim().to_string();
    let mut force_up = false;
    let mut force_kw = false;
    if let Some(rest) = strip_prefix_ci(&raw, "up:") {
        force_up = true;
        raw = rest.trim().to_string();
    } else if let Some(rest) = strip_prefix_ci(&raw, "kw:") {
        force_kw = true;
        raw = rest.trim().to_string();
    } else if raw.ends_with('!') || raw.ends_with('！') {
        force_up = true;
        raw = raw
            .trim_end_matches('!')
            .trim_end_matches('！')
            .trim()
            .to_string();
    }
    let query = raw;
    if query.is_empty() {
        return Err("请输入 BV 号、UP 主名字、关键词或 GitHub 仓库".to_string());
    }

    if is_bvid(&query) {
        let card = build_card(&query, &cache).await;
        let failed = !card.errors.is_empty() && card.pages.is_empty();
        let errors: Vec<String> = if failed { card.errors.clone() } else { Vec::new() };
        return Ok(json!({
            "mode": "bv",
            "keyword": query,
            "user": Value::Null,
            "cards": [card],
            "repos": Value::Null,
            "errors": errors,
        }));
    }

    if source == "gh" || (source == "auto" && !force_up && !force_kw && looks_like_github(&query)) {
        match resolve_github(&query, limit).await {
            Ok(value) => return Ok(value),
            Err(e) => {
                // 显式指定 GitHub、或明确是 owner/repo 写法时直接报错；
                // 自动模式下像仓库名但并不存在时，退回去当 B 站关键词用。
                if source == "gh" || parse_owner_repo(&query).is_none() {
                    return Err(e);
                }
            }
        }
    }

    if query.chars().all(|c| c.is_ascii_digit()) {
        return Err("暂不支持直接输入 mid：B 站 space 接口有风控，请输入 up:名字 或 BV 号".to_string());
    }

    let users = bili::search_users(&query).await.map_err(|e| e.to_string())?;
    let mut best: Option<(i32, bili::User)> = None;
    for user in users {
        let score = bili::name_score(&query, &user.name);
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            best = Some((score, user));
        }
    }

    if force_up {
        match best.as_ref().filter(|(s, _)| *s >= 600) {
            Some((_, user)) => return resolve_up(user, limit, &cache).await,
            None => {
                return Err(format!(
                    "没找到叫「{}」的 UP 主（B 站用户搜索没有结果），可以去掉 up: 按关键词搜",
                    query
                ))
            }
        }
    }

    if let Some((score, user)) = best.as_ref() {
        // 名字能对上（完全相同或互相包含）就直接按 UP 主处理
        if *score >= 720 {
            return resolve_up(user, limit, &cache).await;
        }
    }

    let mut items = bili::search_videos(&query, "pubdate", 42)
        .await
        .map_err(|e| e.to_string())?;
    items.truncate(limit);
    let cards = build_cards(items, limit, &cache).await;

    let mut errors: Vec<String> = Vec::new();
    if cards.is_empty() {
        errors.push("没有搜到视频，换个关键词试试".to_string());
    }
    if let Some((score, user)) = best.as_ref() {
        if *score >= 500 {
            errors.push(format!(
                "提示：B 站有个 UP 主叫「{}」（mid {}，粉丝 {}）—— 想只看 TA 的投稿就输入 up:{}",
                user.name, user.mid, user.fans, user.name
            ));
        }
    }

    Ok(json!({
        "mode": "keyword",
        "keyword": query,
        "user": Value::Null,
        "cards": cards,
        "repos": Vec::<Value>::new(),
        "errors": errors,
    }))
}

#[tauri::command]
pub fn copy_text(app: tauri::AppHandle, text: String) -> Result<(), String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    app.clipboard().write_text(text).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn sm_url(bvid: String, part: i64) -> String {
    md5sm::sm_link_part(&bvid, part)
}

#[tauri::command]
pub async fn play_url(bvid: String, cid: i64) -> Result<Play, String> {
    bili::play(&bvid, cid, 16).await.map_err(|e| e.to_string())
}
