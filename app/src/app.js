/* bili-lite 前端：三栏搜索 + 懒校验 + 应用内播放（所有按钮只复制） */
const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

const els = {
  tabs: $("tabs"),
  entry: $("entry"),
  order: $("order"),
  limit: $("limit"),
  go: $("go"),
  meta: $("meta"),
  errors: $("errors"),
  cands: $("cands"),
  grid: $("grid"),
  cookie: $("cookie"),
  refreshCookie: $("refresh-cookie"),
  player: $("player"),
  video: $("video"),
  page: $("page"),
  ptitle: document.querySelector("#player .ptitle"),
  pmeta: document.querySelector("#player .pmeta"),
  pHint: $("p-hint"),
  pClose: $("p-close"),
  pSm: $("p-sm"),
  pCopyDurl: $("p-copy-durl"),
  pCopySm: $("p-copy-sm"),
  pReload: $("p-reload"),
  fallback: $("fallback"),
  fallbackText: $("fallback-text"),
  fallbackClose: $("fallback-close"),
};

const QUALITY = { 16: "360P", 32: "480P", 64: "720P", 74: "720P60", 80: "1080P", 112: "1080P+", 116: "1080P60", 120: "4K", 125: "HDR", 126: "杜比", 127: "8K" };

const state = {
  tab: "default",
  busy: false,
  mode: "",
  items: [],
  cards: new Map(),
  player: { bvid: "", title: "", author: "", smUrl: "", play: null, pages: [] },
};

function fmtDuration(sec) {
  const s = Math.max(0, Number(sec) || 0);
  const m = Math.floor(s / 60);
  const r = Math.floor(s % 60);
  return m + ":" + String(r).padStart(2, "0");
}

function fmtCount(n) {
  const v = Number(n) || 0;
  if (v >= 100000000) return (v / 100000000).toFixed(1) + " 亿";
  if (v >= 10000) return (v / 10000).toFixed(1) + " 万";
  return String(v);
}

function fmtDate(ts) {
  const v = Number(ts) || 0;
  if (!v) return "";
  const d = new Date(v * 1000);
  if (Number.isNaN(d.getTime())) return "";
  return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
}

function fmtMB(bytes) {
  const v = Number(bytes) || 0;
  if (!v) return "";
  return (v / 1024 / 1024).toFixed(1) + " MB";
}

function setBadge(bv, text, tone) {
  const card = state.cards.get(bv);
  if (!card) return;
  const badge = card.querySelector(".badge");
  if (!badge) return;
  badge.textContent = text;
  badge.className = "badge" + (tone ? " " + tone : "");
}

async function copy(text, label, btn) {
  if (!text) return;
  try {
    await invoke("copy_text", { text });
    if (btn) flash(btn, "已复制");
    if (label) console.log("copied", label);
  } catch (err) {
    try {
      if (legacyCopy(text)) {
        if (btn) flash(btn, "已复制");
        return;
      }
    } catch (_) {
      /* ignore */
    }
    els.fallbackText.value = text;
    els.fallback.hidden = false;
    els.fallbackText.focus();
    els.fallbackText.select();
  }
}

function flash(btn, text) {
  if (!btn.dataset.old) btn.dataset.old = btn.textContent;
  btn.textContent = text;
  btn.disabled = true;
  setTimeout(() => {
    btn.textContent = btn.dataset.old || text;
    btn.disabled = false;
  }, 1100);
}

function legacyCopy(text) {
  const ta = document.createElement("textarea");
  ta.value = text;
  ta.setAttribute("readonly", "");
  ta.style.position = "fixed";
  ta.style.opacity = "0";
  document.body.appendChild(ta);
  ta.select();
  const ok = document.execCommand("copy");
  document.body.removeChild(ta);
  return ok;
}

function setTab(tab) {
  state.tab = tab;
  els.tabs.querySelectorAll(".tab").forEach((b) => b.classList.toggle("active", b.dataset.tab === tab));
  els.order.hidden = tab !== "keyword";
}

function renderErrors(list) {
  const arr = (list || []).filter(Boolean);
  if (!arr.length) {
    els.errors.hidden = true;
    els.errors.textContent = "";
    return;
  }
  els.errors.hidden = false;
  els.errors.textContent = arr.join("\n");
}

function renderCandidates(result) {
  els.cands.textContent = "";
  const cands = result.candidates || [];
  const user = result.user || null;
  if (state.mode !== "up" || !cands.length) {
    els.cands.hidden = true;
    return;
  }
  els.cands.hidden = false;
  cands.forEach((c) => {
    const btn = document.createElement("button");
    btn.className = "cand" + (user && user.mid === c.mid ? " active" : "");
    btn.textContent = c.name + " · " + fmtCount(c.fans) + " 粉";
    btn.title = "mid " + c.mid + " · " + c.videos + " 个稿件";
    btn.addEventListener("click", () => loadUp(c.name));
    els.cands.appendChild(btn);
  });
}

function cardEl(item) {
  const card = document.createElement("article");
  card.className = "card";
  card.dataset.bvid = item.bvid;

  const thumb = document.createElement("div");
  thumb.className = "thumb";
  const img = document.createElement("img");
  img.className = "cover";
  img.loading = "lazy";
  img.referrerPolicy = "no-referrer";
  img.alt = "";
  if (item.pic) img.src = item.pic;
  img.addEventListener("error", () => {
    img.classList.add("broken");
    thumb.classList.add("broken");
    img.remove();
  });
  thumb.appendChild(img);

  const dur = document.createElement("span");
  dur.className = "dur";
  dur.textContent = fmtDuration(item.duration);
  thumb.appendChild(dur);

  const badge = document.createElement("span");
  badge.className = "badge loading";
  badge.textContent = "校验中…";
  thumb.appendChild(badge);

  const body = document.createElement("div");
  body.className = "body";

  const title = document.createElement("h3");
  title.className = "title";
  title.textContent = item.title || "(无标题)";
  title.title = item.title || "";
  body.appendChild(title);

  const who = document.createElement("div");
  who.className = "who";
  const author = document.createElement("span");
  author.textContent = item.author || "";
  const date = document.createElement("span");
  date.textContent = fmtDate(item.pubdate);
  const playc = document.createElement("span");
  playc.textContent = item.playCount ? "▶ " + fmtCount(item.playCount) : "";
  who.append(author, date, playc);
  body.appendChild(who);

  const acts = document.createElement("div");
  acts.className = "acts";

  const play = document.createElement("button");
  play.className = "play primary";
  play.textContent = "播放";
  play.addEventListener("click", () => openPlayer(item));

  const sm = document.createElement("button");
  sm.textContent = "复制神马链接";
  sm.addEventListener("click", () => copy(item.smUrl, "sm", sm));

  const orig = document.createElement("button");
  orig.textContent = "复制原页";
  orig.addEventListener("click", () => copy("https://www.bilibili.com/video/" + item.bvid, "orig", orig));

  const bv = document.createElement("button");
  bv.textContent = "复制 BV";
  bv.addEventListener("click", () => copy(item.bvid, "bv", bv));

  acts.append(play, sm, orig, bv);
  body.appendChild(acts);

  card.append(thumb, body);
  return card;
}

function render(result) {
  state.mode = result.mode || "keyword";
  state.items = result.items || [];
  state.cards.clear();
  els.grid.textContent = "";

  if (!state.items.length) {
    const empty = document.createElement("div");
    empty.className = "empty";
    empty.textContent = state.mode === "up" ? "这个 UP 名下没抓到稿件，换个候选芯片试试。" : "没拿到结果，换个词再试。";
    els.grid.appendChild(empty);
  } else {
    state.items.forEach((item) => {
      const el = cardEl(item);
      state.cards.set(item.bvid, el);
      els.grid.appendChild(el);
    });
  }

  renderErrors(result.errors);
  renderCandidates(result);

  if (state.mode === "up" && result.user) {
    els.meta.textContent =
      "UP 主 · " + result.user.name + " · mid " + result.user.mid + " · 粉丝 " + fmtCount(result.user.fans) + " · 共 " + state.items.length + " 条";
  } else if (state.mode === "bv") {
    els.meta.textContent = "BV 单条 · " + (state.items[0] ? state.items[0].title : "");
  } else {
    els.meta.textContent = "关键词「" + (result.keyword || "") + "」· 共 " + state.items.length + " 条";
  }
}

async function probeOne(item) {
  try {
    const res = await invoke("prepare_play", { bvid: item.bvid, page: null, force: false });
    const play = res.play || {};
    item.play = play;
    if (play.available) {
      const q = QUALITY[play.quality] || play.quality + "P";
      const size = fmtMB(play.size);
      setBadge(item.bvid, "直链 " + q + (size ? " · " + size : ""), "ok");
    } else {
      const why = (play.reason || "").replace("未登录无法取单文件直链", "仅 DASH").replace("需登录或该视频不支持直接播放", "需登录");
      setBadge(item.bvid, why || "无直链", "bad");
    }
  } catch (err) {
    setBadge(item.bvid, "未校验", "bad");
  }
}

async function probeAll() {
  const queue = state.items.slice();
  let index = 0;
  const worker = async () => {
    while (index < queue.length) {
      const item = queue[index++];
      await probeOne(item);
    }
  };
  await Promise.all([worker(), worker(), worker()]);
}

async function search() {
  if (state.busy) return;
  const keyword = els.entry.value.trim();
  if (!keyword) {
    els.entry.focus();
    return;
  }
  state.busy = true;
  els.go.disabled = true;
  els.go.textContent = "搜索中…";
  els.meta.textContent = state.tab === "up" ? "正在查 UP 主…" : "正在搜 B 站…";
  try {
    const limit = Number(els.limit.value) || 8;
    let result;
    if (state.tab === "up") {
      result = await invoke("search_up", { name: keyword, limit });
    } else if (state.tab === "keyword") {
      result = await invoke("search", { keyword, limit, order: els.order.value });
    } else {
      result = await invoke("search", { keyword, limit, order: "totalrank" });
    }
    render(result);
    await probeAll();
  } catch (err) {
    els.meta.textContent = "";
    render({ mode: state.tab, items: [], errors: [String(err && err.message ? err.message : err)] });
  } finally {
    state.busy = false;
    els.go.disabled = false;
    els.go.textContent = "搜 索";
  }
}

async function loadUp(name) {
  if (state.busy) return;
  state.busy = true;
  els.go.disabled = true;
  els.meta.textContent = "正在取「" + name + "」的稿件…";
  try {
    const limit = Number(els.limit.value) || 8;
    const result = await invoke("up_videos_by", { name, limit });
    const merged = Object.assign({ mode: "up", keyword: name }, result);
    render(merged);
    await probeAll();
  } catch (err) {
    els.meta.textContent = "";
    renderErrors([String(err && err.message ? err.message : err)]);
  } finally {
    state.busy = false;
    els.go.disabled = false;
  }
}

function setHint(text, bad) {
  els.pHint.textContent = text || "";
  els.pHint.classList.toggle("bad", !!bad);
}

function setVideoPage(res) {
  const play = res.play || {};
  const pages = res.pages || [];
  state.player.play = play;
  state.player.pages = pages;
  state.player.smUrl = res.smUrl || "";
  state.player.bvid = res.bvid || state.player.bvid;

  els.page.textContent = "";
  const multi = pages.length > 1;
  els.page.hidden = !multi;
  if (multi) {
    pages.forEach((p) => {
      const opt = document.createElement("option");
      opt.value = String(p.page);
      opt.textContent = "P" + p.page + (p.part ? " · " + p.part : "");
      if (p.page === res.currentPage) opt.selected = true;
      els.page.appendChild(opt);
    });
  }

  const q = QUALITY[play.quality] || (play.quality ? play.quality + "P" : "");
  const size = fmtMB(play.size);
  els.pmeta.textContent = [state.player.author, pages.length > 1 ? pages.length + "P" : "", q, size].filter(Boolean).join(" · ");

  if (play.available && play.url) {
    els.video.src = play.url;
    els.video.load();
    setHint("直链有效期约 2 小时；播不动就点右上「在神马打开」。", false);
  } else {
    els.video.removeAttribute("src");
    els.video.load();
    setHint((play.reason || "这条拿不到单文件直链") + "。点「在神马打开」用神马代理播放。", true);
    els.pSm.classList.add("primary");
  }
}

async function loadPage(bvid, page, force) {
  setHint("解析中…", false);
  try {
    const res = await invoke("prepare_play", { bvid, page: page || null, force: !!force });
    setVideoPage(res);
  } catch (err) {
    setHint("解析失败：" + (err && err.message ? err.message : err), true);
  }
}

async function openPlayer(item) {
  state.player = { bvid: item.bvid, title: item.title, author: item.author, smUrl: item.smUrl, play: null, pages: [] };
  els.ptitle.textContent = item.title || item.bvid;
  els.pmeta.textContent = item.author || "";
  els.player.hidden = false;
  els.pClose.focus();
  await loadPage(item.bvid, 1, false);
}

function closePlayer() {
  els.video.pause();
  els.video.removeAttribute("src");
  els.video.load();
  els.player.hidden = true;
}

async function refreshCookie(announce) {
  try {
    const res = await invoke(announce ? "reload_cookie" : "cookie_status");
    els.cookie.textContent = res.loaded ? "cookie: 已加载 " + res.items + " 项" : "cookie: 未提供";
    els.cookie.classList.toggle("on", !!res.loaded);
    els.cookie.title = res.path || "";
  } catch (_) {
    els.cookie.textContent = "cookie: 未知";
  }
}

/* ---------- 事件 ---------- */
els.tabs.addEventListener("click", (event) => {
  const btn = event.target.closest(".tab");
  if (btn) setTab(btn.dataset.tab);
});
els.go.addEventListener("click", search);
els.entry.addEventListener("keydown", (event) => {
  if (event.key === "Enter") search();
});
els.limit.addEventListener("change", () => {
  if (state.items.length) search();
});
els.order.addEventListener("change", () => {
  if (state.items.length) search();
});
els.refreshCookie.addEventListener("click", () => refreshCookie(true));
els.pClose.addEventListener("click", closePlayer);
els.player.addEventListener("click", (event) => {
  if (event.target === els.player) closePlayer();
});
els.page.addEventListener("change", () => {
  loadPage(state.player.bvid, Number(els.page.value) || 1, false);
});
els.pCopyDurl.addEventListener("click", () => {
  const play = state.player.play || {};
  copy(play.url || "", "durl", els.pCopyDurl);
});
els.pCopySm.addEventListener("click", () => copy(state.player.smUrl, "sm", els.pCopySm));
els.pReload.addEventListener("click", () => loadPage(state.player.bvid, Number(els.page.value) || 1, true));
els.pSm.addEventListener("click", async () => {
  const url = state.player.smUrl;
  if (!url) return;
  try {
    await invoke("open_window", { url, title: "神马 · " + (state.player.title || state.player.bvid) });
  } catch (err) {
    copy(url, "sm", els.pSm);
    setHint("应用内窗口打不开，神马链接已复制：" + (err && err.message ? err.message : err), true);
  }
});
els.video.addEventListener("error", () => {
  if (!els.video.getAttribute("src")) return;
  setHint("这个直链播不动（可能已过期或被网络掐断）。点「在神马打开」用神马代理播放，或「重新解析」。", true);
});
els.fallbackClose.addEventListener("click", () => {
  els.fallback.hidden = true;
});
els.fallback.addEventListener("click", (event) => {
  if (event.target === els.fallback) els.fallback.hidden = true;
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    if (!els.fallback.hidden) els.fallback.hidden = true;
    else if (!els.player.hidden) closePlayer();
  }
});

refreshCookie(false);
els.entry.focus();
