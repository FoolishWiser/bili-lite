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
/// 名字完全相同的可能是个没有投稿的小号（实测输入「子文」会撞上粉丝 5 的同名号），
/// 所以第一个候选没有稿件时继续试下一个，最多试 3 个。
async fn resolve_up_candidates(
    candidates: &[bili::User],
    query: &str,
    limit: usize,
    cache: &Cache,
) -> Result<Value, String> {
    let mut tried: Vec<String> = Vec::new();
    for user in candidates.iter().take(3) {
        tried.push(format!("「{}」（mid {}，粉丝 {}）", user.name, user.mid, user.fans));
        let items = bili::up_videos(&user.name, limit)
            .await
            .map_err(|e| e.to_string())?;
        if items.is_empty() {
            continue;
        }
        let cards = build_cards(items, limit, cache).await;
        return Ok(json!({
            "mode": "up",
            "keyword": user.name,
            "user": user_json(user),
            "cards": cards,
            "repos": Vec::<Value>::new(),
            "errors": Vec::<String>::new(),
        }));
    }
    let head = candidates.first();
    Ok(json!({
        "mode": "up",
        "keyword": head.map(|u| u.name.clone()).unwrap_or_else(|| query.to_string()),
        "user": head.map(user_json).unwrap_or(Value::Null),
        "cards": Vec::<Value>::new(),
        "repos": Vec::<Value>::new(),
        "errors": [format!(
            "{}名下都没搜到视频投稿：可能只发动态/专栏，或者把输入改成关键词（前面加 kw:）",
            if tried.is_empty() { format!("「{}」", query) } else { tried.join("、") }
        )],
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
    // 名字分 + 人气分：只看名字会被「同名小号」骗（实测「子文」排第一的是粉丝 5、0 视频的同名号），
    // 叠加粉丝量级（每 10 倍 +10 分，上限 +60）之后大 UP 主才能排上来。
    let adjust = |score: i32, fans: i64| -> i32 {
        let decades = ((fans.max(0) as f64 + 1.0).log10() * 10.0) as i32;
        score + decades.clamp(0, 60)
    };
    let mut ranked: Vec<(i32, bili::User)> = users
        .into_iter()
        .filter(|user| user.videos > 0)
        .map(|user| (adjust(bili::name_score(&query, &user.name), user.fans), user))
        .filter(|(score, _)| *score >= 500)
        .collect();
    // 同分时粉丝多的优先（同名小号 vs 大 UP 主），再往后依次尝试
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.fans.cmp(&a.1.fans)));
    ranked.truncate(4);
    let best = ranked.first().cloned();

    if force_up {
        let strong: Vec<bili::User> = ranked
            .iter()
            .filter(|(score, _)| *score >= 600)
            .map(|(_, user)| user.clone())
            .collect();
        if strong.is_empty() {
            return Err(format!(
                "没找到叫「{}」的 UP 主（B 站用户搜索没有结果），可以去掉 up: 按关键词搜",
                query
            ));
        }
        return resolve_up_candidates(&strong, &query, limit, &cache).await;
    }

    let strong: Vec<bili::User> = ranked
        .iter()
        .filter(|(score, _)| *score >= 720)
        .map(|(_, user)| user.clone())
        .collect();
    if !strong.is_empty() {
        // 名字能对上不等于用户想找 UP 主：「盒饭」会匹配到「小马盒饭」，但用户显然是想搜视频。
        // 这里用一次「最热」视频搜索做判定：UP 主的名字搜出来几乎全是 TA 自己的稿件
        // （实测 小潮院长 41/42、子文 40/42），而「盒饭」这种关键词的作者五花八门（最高 12/42 且不是候选）。
        let normalized = bili::normalize_name(&query);
        let exact = strong
            .iter()
            .any(|user| bili::normalize_name(&user.name) == normalized);
        let mut pick: Option<bili::User> = if exact { Some(strong[0].clone()) } else { None };
        if pick.is_none() {
            if let Ok(items) = bili::search_videos_page(&query, "click", 1, 42).await {
                let total = items.len();
                let mut counts: Vec<(usize, bili::User)> = strong
                    .iter()
                    .map(|user| {
                        let target = bili::normalize_name(&user.name);
                        let hits = items
                            .iter()
                            .filter(|item| bili::normalize_name(&item.author) == target)
                            .count();
                        (hits, user.clone())
                    })
                    .collect();
                counts.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.fans.cmp(&a.1.fans)));
                if let Some((hits, user)) = counts.into_iter().next() {
                    // 一半以上的结果都是同一个候选 UP 主 → 认为这是 UP 主的名字
                    if total >= 6 && hits * 2 >= total {
                        pick = Some(user);
                    }
                }
            }
        }
        if let Some(user) = pick {
            let ordered: Vec<bili::User> = std::iter::once(user)
                .chain(strong.into_iter())
                .collect();
            let mut dedup: Vec<bili::User> = Vec::new();
            for candidate in ordered {
                if dedup.iter().all(|u| u.mid != candidate.mid) {
                    dedup.push(candidate);
                }
            }
            return resolve_up_candidates(&dedup, &query, limit, &cache).await;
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
        // 关键词搜出来时顺手提一句同名 UP 主，但只对「名字对得上且不是小号」的候选提示，
        // 免得「盒饭」这种词被一个叫「小马盒饭」的 UP 主刷屏。
        if *score >= 800 && user.fans >= 10000 {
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
