/*! 控制台自检：cargo run --bin bili-lite-selftest */

use bili_lite_lib::{bili, github, md5sm};

fn line(pass: bool, name: &str, detail: &str) {
    println!(
        " [{}] {:<26} {}",
        if pass { "PASS" } else { "FAIL" },
        name,
        detail
    );
}

#[tokio::main]
async fn main() {
    let mut failed = 0;

    let bv = "BV1YPgh6TEWH";
    let id = md5sm::sm_id(bv);
    let ok = id == "26_873c1c14c7d7a740f3ae04e83cef3ab8";
    line(ok, "神马 id 推导", &id);
    failed += (!ok) as i32;

    match bili::detail(bv).await {
        Ok(d) => {
            let ok = d.title.contains("盒饭") && d.pages.len() >= 1;
            line(ok, "视频详情 view", &format!("{} / {}s", d.title, d.duration));
            failed += (!ok) as i32;

            match bili::play(bv, d.pages[0].cid, 16).await {
                Ok(p) => {
                    let ok = p.available && p.url.is_some();
                    let size = p.size.unwrap_or(0) / 1024 / 1024;
                    line(ok, "直链 playurl", &format!("quality={} {}MB", p.quality, size));
                    failed += (!ok) as i32;
                }
                Err(e) => {
                    line(false, "直链 playurl", &e.to_string());
                    failed += 1;
                }
            }
        }
        Err(e) => {
            line(false, "视频详情 view", &e.to_string());
            failed += 1;
        }
    }

    match bili::search_videos("子文又饿了", "pubdate", 8).await {
        Ok(items) => {
            let ok = items.len() >= 5;
            line(ok, "视频搜索 search", &format!("{} 条 / 首条 {}", items.len(), items.first().map(|i| i.title.clone()).unwrap_or_default()));
            failed += (!ok) as i32;
        }
        Err(e) => {
            line(false, "视频搜索 search", &e.to_string());
            failed += 1;
        }
    }

    match bili::search_user("子文又饿了").await {
        Ok(Some(u)) => {
            let ok = u.mid == 8894411;
            line(ok, "UP 主搜索 bili_user", &format!("{} mid={} 粉丝={}", u.name, u.mid, u.fans));
            failed += (!ok) as i32;
        }
        Ok(None) => {
            line(false, "UP 主搜索 bili_user", "无结果");
            failed += 1;
        }
        Err(e) => {
            line(false, "UP 主搜索 bili_user", &e.to_string());
            failed += 1;
        }
    }

    match bili::up_videos("子文又饿了", 3).await {
        Ok(items) => {
            let ok = !items.is_empty();
            let first = items.first();
            let score = first
                .map(|i| bili::name_score("子文", &i.author))
                .unwrap_or(0);
            line(
                ok && score >= 720,
                "UP 投稿 up_videos",
                &format!(
                    "{} 条 / 作者 {} / 「子文」匹配分 {}",
                    items.len(),
                    first.map(|i| i.author.clone()).unwrap_or_default(),
                    score
                ),
            );
            failed += (!(ok && score >= 720)) as i32;
        }
        Err(e) => {
            line(false, "UP 投稿 up_videos", &e.to_string());
            failed += 1;
        }
    }

    match github::search_repos("tauri", 3).await {
        Ok(repos) => {
            let ok = !repos.is_empty();
            let head = repos
                .first()
                .map(|r| format!("{} ★{}", r.full_name, r.stars))
                .unwrap_or_default();
            line(ok, "GitHub 仓库搜索", &format!("{} 个 / {}", repos.len(), head));
            failed += (!ok) as i32;
        }
        Err(e) => {
            line(false, "GitHub 仓库搜索", &e);
            failed += 1;
        }
    }

    match github::get_repo("tauri-apps", "tauri").await {
        Ok(repo) => {
            let ok = repo.stars > 1000;
            line(ok, "GitHub 单仓库", &format!("{} ★{} 分支 {}", repo.full_name, repo.stars, repo.branch));
            failed += (!ok) as i32;
        }
        Err(e) => {
            line(false, "GitHub 单仓库", &e);
            failed += 1;
        }
    }

    println!();
    if failed == 0 {
        println!(" 全部通过。");
    } else {
        println!(" {} 项失败。", failed);
        std::process::exit(1);
    }
}
