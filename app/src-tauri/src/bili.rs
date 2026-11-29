/*! B 站接口：全部走 https 直连（无需登录/Cookie），未登录单文件直链固定 360P */

use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const REFERER: &str = "https://www.bilibili.com/";

static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

pub fn client() -> &'static reqwest::Client {
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(UA)
            .timeout(Duration::from_secs(12))
            .cookie_store(true)
            .build()
            .expect("build http client")
    })
}

#[derive(Debug, Clone)]
pub enum BiliError {
    Risk,
    NotFound,
    Net(String),
    Api(String),
}

impl std::fmt::Display for BiliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BiliError::Risk => write!(f, "B站风控校验，请稍后重试"),
            BiliError::NotFound => write!(f, "视频不存在或已删除"),
            BiliError::Net(e) => write!(f, "网络错误：{}", e),
            BiliError::Api(e) => write!(f, "接口错误：{}", e),
        }
    }
}

impl From<BiliError> for String {
    fn from(value: BiliError) -> Self {
        value.to_string()
    }
}

async fn fetch_json(build: impl Fn() -> reqwest::RequestBuilder) -> Result<Value, BiliError> {
    let mut last = BiliError::Net("请求失败".to_string());
    for attempt in 1..=3u64 {
        if attempt > 1 {
            tokio::time::sleep(Duration::from_millis(350 * attempt * attempt)).await;
        }
        let response = match build()
            .header("Referer", REFERER)
            .header("Accept", "application/json, text/plain, */*")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last = BiliError::Net(e.to_string());
                continue;
            }
        };
        let status = response.status();
        let text = match response.text().await {
            Ok(t) => t,
            Err(e) => {
                last = BiliError::Net(e.to_string());
                continue;
            }
        };
        if status.as_u16() == 412 || text.trim_start().starts_with('<') {
            last = BiliError::Risk;
            continue;
        }
        let value: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                last = BiliError::Net(format!("响应解析失败：{}", e));
                continue;
            }
        };
        let code = value.get("code").and_then(Value::as_i64).unwrap_or(0);
        if code == 0 {
            return Ok(value);
        }
        let message = value
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        match code {
            -352 | -412 | -799 => {
                last = BiliError::Risk;
                continue;
            }
            -404 => return Err(BiliError::NotFound),
            _ => return Err(BiliError::Api(format!("{} ({})", message, code))),
        }
    }
    Err(last)
}

fn text_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn int_of(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn clean_title(raw: &str) -> String {
    raw.replace("<em class=\"keyword\">", "")
        .replace("</em>", "")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .trim()
        .to_string()
}

fn fix_pic(raw: &str) -> String {
    if raw.starts_with("//") {
        format!("https:{}", raw)
    } else if let Some(rest) = raw.strip_prefix("http://") {
        // WebView2 里 http 图片会被混合内容/CSP 拦掉，统一升级到 https
        format!("https://{}", rest)
    } else {
        raw.to_string()
    }
}

fn parse_duration(raw: &str) -> i64 {
    if let Ok(v) = raw.parse::<i64>() {
        return v;
    }
    let parts: Vec<i64> = raw
        .split(':')
        .map(|p| p.trim().parse::<i64>().unwrap_or(0))
        .collect();
    match parts.len() {
        2 => parts[0] * 60 + parts[1],
        3 => parts[0] * 3600 + parts[1] * 60 + parts[2],
        _ => 0,
    }
}

fn approx_duration(item: &Value) -> i64 {
    if item.get("duration").map(|d| d.is_number()).unwrap_or(false) {
        return int_of(item, "duration");
    }
    let raw = text_of(item, "duration");
    if raw.contains(':') {
        parse_duration(&raw)
    } else {
        int_of(item, "duration")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub cid: i64,
    pub page: i64,
    pub part: String,
    pub duration: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub bvid: String,
    pub title: String,
    pub duration: i64,
    pub pic: String,
    pub author: String,
    pub owner_mid: i64,
    pub pubdate: i64,
    pub videos: i64,
    pub desc: String,
    pub pages: Vec<PageInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Play {
    pub available: bool,
    pub url: Option<String>,
    pub size: Option<i64>,
    pub quality: i64,
    pub reason: Option<String>,
}

impl Play {
    pub fn unavailable(reason: &str) -> Self {
        Play {
            available: false,
            url: None,
            size: None,
            quality: 0,
            reason: Some(reason.to_string()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchItem {
    pub bvid: String,
    pub title: String,
    pub pic: String,
    pub author: String,
    pub duration: i64,
    pub pubdate: i64,
    pub description: String,
    pub play_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub mid: i64,
    pub name: String,
    pub fans: i64,
    pub videos: i64,
    pub sign: String,
}

pub async fn detail(bvid: &str) -> Result<Detail, BiliError> {
    let bvid_owned = bvid.to_string();
    let value = fetch_json(|| {
        client()
            .get("https://api.bilibili.com/x/web-interface/view")
            .query(&[("bvid", bvid_owned.clone())])
    })
    .await?;
    let data = &value["data"];
    let pages_value = data.get("pages").and_then(Value::as_array);
    let mut pages = Vec::new();
    if let Some(list) = pages_value {
        for p in list {
            pages.push(PageInfo {
                cid: int_of(p, "cid"),
                page: int_of(p, "page"),
                part: text_of(p, "part"),
                duration: int_of(p, "duration"),
            });
        }
    }
    if pages.is_empty() {
        pages.push(PageInfo {
            cid: int_of(data, "cid"),
            page: 1,
            part: String::new(),
            duration: int_of(data, "duration"),
        });
    }
    Ok(Detail {
        bvid: {
            let b = text_of(data, "bvid");
            if b.is_empty() {
                bvid.to_string()
            } else {
                b
            }
        },
        title: text_of(data, "title"),
        duration: int_of(data, "duration"),
        pic: fix_pic(&text_of(data, "pic")),
        author: text_of(&data["owner"], "name"),
        owner_mid: int_of(&data["owner"], "mid"),
        pubdate: int_of(data, "pubdate"),
        videos: int_of(data, "videos").max(pages.len() as i64),
        desc: text_of(data, "desc"),
        pages,
    })
}

pub async fn search_videos(
    keyword: &str,
    order: &str,
    limit: usize,
) -> Result<Vec<SearchItem>, BiliError> {
    search_videos_page(keyword, order, 1, limit).await
}

pub async fn search_videos_page(
    keyword: &str,
    order: &str,
    page: u32,
    limit: usize,
) -> Result<Vec<SearchItem>, BiliError> {
    let kw = keyword.to_string();
    let ord = order.to_string();
    let page_text = page.to_string();
    let value = fetch_json(|| {
        client()
            .get("https://api.bilibili.com/x/web-interface/wbi/search/type")
            .query(&[
                ("search_type", "video".to_string()),
                ("keyword", kw.clone()),
                ("page", page_text.clone()),
                ("page_size", "42".to_string()),
                ("order", ord.clone()),
            ])
    })
    .await?;
    let mut items = Vec::new();
    if let Some(list) = value["data"].get("result").and_then(Value::as_array) {
        for item in list {
            let bvid = text_of(item, "bvid");
            if bvid.is_empty() {
                continue;
            }
            items.push(SearchItem {
                bvid,
                title: clean_title(&text_of(item, "title")),
                pic: fix_pic(&text_of(item, "pic")),
                author: text_of(item, "author"),
                duration: approx_duration(item),
                pubdate: int_of(item, "pubdate"),
                description: text_of(item, "description"),
                play_count: int_of(item, "play"),
            });
            if items.len() >= limit {
                break;
            }
        }
    }
    Ok(items)
}

pub async fn search_user(name: &str) -> Result<Option<User>, BiliError> {
    let kw = name.to_string();
    let value = fetch_json(|| {
        client()
            .get("https://api.bilibili.com/x/web-interface/wbi/search/type")
            .query(&[
                ("search_type", "bili_user".to_string()),
                ("keyword", kw.clone()),
                ("page", "1".to_string()),
                ("page_size", "10".to_string()),
            ])
    })
    .await?;
    let Some(list) = value["data"].get("result").and_then(Value::as_array) else {
        return Ok(None);
    };
    let mut exact: Option<User> = None;
    let mut first: Option<User> = None;
    for item in list {
        let user = User {
            mid: int_of(item, "mid"),
            name: text_of(item, "uname"),
            fans: int_of(item, "fans"),
            videos: int_of(item, "videos"),
            sign: text_of(item, "usign"),
        };
        if user.name == name {
            exact = Some(user.clone());
            break;
        }
        if first.is_none() {
            first = Some(user);
        }
    }
    Ok(exact.or(first))
}

pub async fn play(bvid: &str, cid: i64, qn: i64) -> Result<Play, BiliError> {
    let bvid_owned = bvid.to_string();
    let cid_text = cid.to_string();
    let qn_text = qn.to_string();
    let value = fetch_json(|| {
        client()
            .get("https://api.bilibili.com/x/player/playurl")
            .query(&[
                ("bvid", bvid_owned.clone()),
                ("cid", cid_text.clone()),
                ("qn", qn_text.clone()),
                ("fnval", "0".to_string()),
                ("platform", "html5".to_string()),
                ("high_quality", "1".to_string()),
            ])
    })
    .await?;
    let data = &value["data"];
    let quality = int_of(data, "quality");
    let durl = data.get("durl").and_then(Value::as_array);
    if let Some(list) = durl {
        if let Some(first) = list.first() {
            let url = text_of(first, "url");
            if !url.is_empty() {
                return Ok(Play {
                    available: true,
                    url: Some(url),
                    size: Some(int_of(first, "size")),
                    quality,
                    reason: None,
                });
            }
        }
    }
    let reason = if quality > 0 {
        "仅提供 DASH 分片，未登录无法取单文件直链"
    } else {
        "需登录或该视频不支持直接播放"
    };
    Ok(Play::unavailable(reason))
}

/// 用户搜索：返回全部候选（按 B 站自己的相关度排序），由调用方打分挑选。
pub async fn search_users(name: &str) -> Result<Vec<User>, BiliError> {
    let kw = name.to_string();
    let value = fetch_json(|| {
        client()
            .get("https://api.bilibili.com/x/web-interface/wbi/search/type")
            .query(&[
                ("search_type", "bili_user".to_string()),
                ("keyword", kw.clone()),
                ("page", "1".to_string()),
                ("page_size", "20".to_string()),
            ])
    })
    .await?;
    let Some(list) = value["data"].get("result").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    Ok(list
        .iter()
        .map(|item| User {
            mid: int_of(item, "mid"),
            name: clean_title(&text_of(item, "uname")),
            fans: int_of(item, "fans"),
            videos: int_of(item, "videos"),
            sign: text_of(item, "usign"),
        })
        .filter(|u| !u.name.is_empty())
        .collect())
}

/// 名字归一化：去空白、去常见分隔符、转小写，用来做宽松比较。
pub fn normalize_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(c, '·' | '・' | '.' | '_' | '-' | '—' | '|' | '｜')
        })
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// 输入与 UP 名的匹配分：1000 完全相同，860~720 互相包含，600+ 字符高度重合，0 无关。
pub fn name_score(query: &str, name: &str) -> i32 {
    let q = normalize_name(query);
    let n = normalize_name(name);
    if q.is_empty() || n.is_empty() {
        return 0;
    }
    if q == n {
        return 1000;
    }
    let qlen = q.chars().count() as i32;
    let nlen = n.chars().count() as i32;
    // 太长的输入不像 UP 名字，交给关键词搜索
    if qlen > 20 || nlen > 40 {
        return 0;
    }
    if n.contains(q.as_str()) {
        let extra = nlen - qlen;
        return (860 - extra * 4).max(720);
    }
    if q.contains(n.as_str()) {
        let extra = qlen - nlen;
        return (820 - extra * 4).max(700);
    }
    let common = q.chars().filter(|c| n.contains(*c)).count() as i32;
    let ratio = common as f64 / qlen as f64;
    if ratio >= 0.8 {
        (600.0 + ratio * 100.0) as i32
    } else {
        0
    }
}

/// 取某个 UP 的投稿：B 站 space 接口有风控（412 / -352），这里用「搜视频 + 按作者过滤」。
/// 排序按 click(最热) → totalrank(综合) → pubdate(最新) 依次尝试：
/// 热门 UP 的稿件在 pubdate 下会被「提到 TA 的小号」挤出前几页（实测 小潮院长 pubdate 前 4 页 0 条命中、click 第 1 页 41/42 命中）。
pub async fn up_videos(name: &str, limit: usize) -> Result<Vec<SearchItem>, BiliError> {
    let mut out: Vec<SearchItem> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let target = normalize_name(name);
    for order in ["click", "totalrank", "pubdate"] {
        let mut blank_pages = 0u32;
        for page in 1..=3u32 {
            let items = search_videos_page(name, order, page, 42).await?;
            if items.is_empty() {
                break;
            }
            let mut added = 0usize;
            for item in items {
                if normalize_name(&item.author) != target {
                    continue;
                }
                if !seen.insert(item.bvid.clone()) {
                    continue;
                }
                out.push(item);
                added += 1;
                if out.len() >= limit {
                    out.truncate(limit);
                    return Ok(out);
                }
            }
            if added == 0 {
                blank_pages += 1;
                // 连续两页都没有 TA 的稿件，这个排序下已经没有更多了
                if blank_pages >= 2 {
                    break;
                }
            } else {
                blank_pages = 0;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }
    out.truncate(limit);
    Ok(out)
}
