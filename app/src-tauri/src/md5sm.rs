/*! 神马中间页 id 推导：id = "26_" + md5("https://www.bilibili.com/video/<BV>") */

use md5::{Digest, Md5};

pub fn md5_hex(input: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect()
}

pub fn video_url(bvid: &str) -> String {
    format!("https://www.bilibili.com/video/{}", bvid)
}

pub fn sm_id(bvid: &str) -> String {
    format!("26_{}", md5_hex(&video_url(bvid)))
}

pub fn sm_link(bvid: &str) -> String {
    format!(
        "https://page.sm.cn/blm/node-page-new-995/index?h=www.bilibili.com&id={}&from=kkframenew_resultsearch",
        sm_id(bvid)
    )
}

pub fn sm_link_part(bvid: &str, part: i64) -> String {
    if part <= 1 {
        return sm_link(bvid);
    }
    let url = format!("{}?p={}", video_url(bvid), part);
    format!(
        "https://page.sm.cn/blm/node-page-new-995/index?h=www.bilibili.com&id=26_{}&from=kkframenew_resultsearch",
        md5_hex(&url)
    )
}
