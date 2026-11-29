/*! GitHub 仓库检索：直连 api.github.com 失败时自动改走 gh-proxy 镜像 */

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

/// 0 = 未探测，1 = 直连可用，2 = 只走镜像
static MODE: AtomicU8 = AtomicU8::new(0);

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("bili-lite/0.1")
            .timeout(Duration::from_secs(15))
            .build()
            .expect("build github client")
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    pub full_name: String,
    pub name: String,
    pub owner_login: String,
    pub html_url: String,
    pub description: String,
    pub stars: i64,
    pub forks: i64,
    pub language: String,
    pub pushed_at: String,
    pub branch: String,
    pub clone_cmd: String,
    pub releases_url: String,
    pub archive_url: String,
    pub proxy_clone_cmd: String,
    pub proxy_archive_url: String,
    pub proxy_page_url: String,
    pub proxy_readme_url: String,
}

fn text_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn int_of(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or(0)
}

async fn fetch_json(path: &str) -> Result<Value, String> {
    let mut last = String::from("请求失败");
    let modes: Vec<u8> = match MODE.load(Ordering::Relaxed) {
        1 => vec![1],
        2 => vec![2],
        _ => vec![1, 2],
    };
    for mode in modes {
        let base = if mode == 1 {
            "https://api.github.com"
        } else {
            "https://gh-proxy.com/https://api.github.com"
        };
        let url = format!("{}{}", base, path);
        let response = client()
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await;
        let response = match response {
            Ok(r) => r,
            Err(e) => {
                last = format!("网络错误：{}", e);
                continue;
            }
        };
        let status = response.status();
        if status.as_u16() == 403 || status.as_u16() == 429 {
            return Err("GitHub 接口限流（未登录每分钟约 10 次搜索），等一分钟再试".to_string());
        }
        if status.as_u16() == 404 {
            return Err("仓库不存在（或名字拼错）".to_string());
        }
        let body = response.text().await.unwrap_or_default();
        if !status.is_success() {
            last = format!("HTTP {}：{}", status.as_u16(), body.chars().take(120).collect::<String>());
            continue;
        }
        match serde_json::from_str::<Value>(&body) {
            Ok(v) => {
                MODE.store(mode, Ordering::Relaxed);
                return Ok(v);
            }
            Err(e) => last = format!("响应解析失败：{}", e),
        }
    }
    Err(last)
}

fn build_repo(v: &Value) -> Repo {
    let full = text_of(v, "full_name");
    let branch = {
        let b = text_of(v, "default_branch");
        if b.is_empty() {
            "HEAD".to_string()
        } else {
            b
        }
    };
    let html = {
        let h = text_of(v, "html_url");
        if h.is_empty() {
            format!("https://github.com/{}", full)
        } else {
            h
        }
    };
    let pushed = text_of(v, "pushed_at");
    let pushed = pushed.chars().take(10).collect::<String>();
    Repo {
        name: text_of(v, "name"),
        owner_login: text_of(&v["owner"], "login"),
        description: text_of(v, "description"),
        stars: int_of(v, "stargazers_count"),
        forks: int_of(v, "forks_count"),
        language: text_of(v, "language"),
        pushed_at: pushed,
        clone_cmd: format!("git clone https://github.com/{}.git", full),
        releases_url: format!("https://github.com/{}/releases", full),
        archive_url: format!("https://github.com/{}/archive/refs/heads/{}.zip", full, branch),
        proxy_clone_cmd: format!("git clone https://gh-proxy.com/https://github.com/{}.git", full),
        proxy_archive_url: format!(
            "https://gh-proxy.com/https://github.com/{}/archive/refs/heads/{}.zip",
            full, branch
        ),
        proxy_page_url: format!("https://gh-proxy.com/https://github.com/{}", full),
        proxy_readme_url: format!(
            "https://gh-proxy.com/https://raw.githubusercontent.com/{}/{}/README.md",
            full, branch
        ),
        html_url: html,
        branch,
        full_name: full,
    }
}

pub async fn search_repos(query: &str, limit: usize) -> Result<Vec<Repo>, String> {
    let q = query.trim().to_string();
    if q.is_empty() {
        return Err("请输入 GitHub 仓库名、owner/repo 或关键词".to_string());
    }
    let path = format!(
        "/search/repositories?q={}&sort=stars&order=desc&per_page={}",
        urlencode(&q),
        limit.clamp(1, 20)
    );
    let value = fetch_json(&path).await?;
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(items.iter().map(build_repo).collect())
}

pub async fn get_repo(owner: &str, name: &str) -> Result<Repo, String> {
    let path = format!("/repos/{}/{}", urlencode(owner), urlencode(name));
    let value = fetch_json(&path).await?;
    Ok(build_repo(&value))
}

fn urlencode(raw: &str) -> String {
    let mut out = String::new();
    for byte in raw.as_bytes() {
        let b = *byte;
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b':' | b'/');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}
