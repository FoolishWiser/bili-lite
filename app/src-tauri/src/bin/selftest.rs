/*! 控制台自检：cargo run --bin bili-lite-selftest */

use bili_lite_lib::{bili, md5sm};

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

    let (loaded, items) = bili::load_cookie();
    let detail = if loaded {
        format!("已加载 {} 项（{}）", items, bili::cookie_path().map(|p| p.display().to_string()).unwrap_or_default())
    } else {
        "未提供 cookie.txt（纯游客模式，360P）".to_string()
    };
    line(true, "cookie 状态", &detail);

    match bili::detail(bv).await {
        Ok(d) => {
            let ok = d.title.contains("盒饭") && !d.pages.is_empty();
            line(ok, "视频详情 view", &format!("{} / {}s", d.title, d.duration));
            failed += (!ok) as i32;
        }
        Err(e) => {
            line(false, "视频详情 view", &e.to_string());
            failed += 1;
        }
    }

    match bili::pagelist(bv).await {
        Ok(pages) => {
            let ok = !pages.is_empty() && pages[0].cid > 0;
            line(ok, "分P列表 pagelist", &format!("{} P / cid {}", pages.len(), pages[0].cid));
            failed += (!ok) as i32;
        }
        Err(e) => {
            line(false, "分P列表 pagelist", &e.to_string());
            failed += 1;
        }
    }

    match bili::probe_play(bv).await {
        Ok(p) => {
            let ok = p.available;
            let size = p.size.unwrap_or(0) / 1024 / 1024;
            line(ok, "直链校验 probe_play", &format!("quality={} {}MB {:?}", p.quality, size, p.reason));
            failed += (!ok) as i32;
        }
        Err(e) => {
            line(false, "直链校验 probe_play", &e.to_string());
            failed += 1;
        }
    }

    match bili::search_videos("子文又饿了", "totalrank", 8).await {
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
            line(ok, "UP 投稿 up_videos", &format!("{} 条 / 作者 {}", items.len(), first.map(|i| i.author.clone()).unwrap_or_default()));
            failed += (!ok) as i32;
        }
        Err(e) => {
            line(false, "UP 投稿 up_videos", &e.to_string());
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
