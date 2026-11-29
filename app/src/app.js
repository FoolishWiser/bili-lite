const invoke = (window.__TAURI__ && window.__TAURI__.core) ? window.__TAURI__.core.invoke : null;

const $ = (id) => document.getElementById(id);
const state = { cards: [], repos: [], mode: "keyword", busy: false };

const els = {
  entry: $("entry"), limit: $("limit"), source: $("source"), go: $("go"),
  meta: $("meta"), batch: $("batch"), progress: $("progress"),
  banner: $("banner"), grid: $("grid"), toast: $("toast"),
  copyAllSm: $("copyAllSm"), copyAllDirect: $("copyAllDirect"),
  fallback: $("fallback"), fallbackText: $("fallbackText"), fallbackClose: $("fallbackClose"),
};

function fmtDur(sec) {
  sec = Math.max(0, Math.round(sec || 0));
  const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60;
  const p = (n) => String(n).padStart(2, "0");
  return h > 0 ? h + ":" + p(m) + ":" + p(s) : m + ":" + p(s);
}
function fmtDate(ts) {
  if (!ts) return "";
  const d = new Date(ts * 1000);
  const p = (n) => String(n).padStart(2, "0");
  return d.getFullYear() + "-" + p(d.getMonth() + 1) + "-" + p(d.getDate());
}
function fmtSize(bytes) {
  if (!bytes) return "";
  return (bytes / 1024 / 1024).toFixed(1) + " MB";
}
function el(tag, cls, text) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined) node.textContent = text;
  return node;
}
function toast(msg) {
  els.toast.textContent = msg;
  els.toast.hidden = false;
  clearTimeout(toast._t);
  toast._t = setTimeout(() => { els.toast.hidden = true; }, 1900);
}
function banner(msg) {
  els.banner.textContent = msg;
  els.banner.hidden = !msg;
}
function showFallback(text) {
  els.fallbackText.value = text;
  els.fallback.hidden = false;
  els.fallbackText.focus();
  els.fallbackText.select();
}

async function copy(text, label, button) {
  if (!text) { toast("这条没有可复制的链接"); return; }
  let ok = false;
  try {
    if (!invoke) throw new Error("no tauri bridge");
    await invoke("copy_text", { text });
    ok = true;
  } catch (err) {
    ok = legacyCopy(text);
    if (!ok) { showFallback(text); toast("自动复制失败，请手动 Ctrl+C"); return; }
  }
  if (ok) {
    toast("已复制 " + label);
    if (button) {
      const original = button.dataset.label || button.textContent;
      button.dataset.label = original;
      button.textContent = "✓ 已复制";
      button.classList.add("done");
      setTimeout(() => {
        button.textContent = original;
        button.classList.remove("done");
      }, 1200);
    }
  }
}
function legacyCopy(text) {
  try {
    const area = document.createElement("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand("copy");
    document.body.removeChild(area);
    return ok;
  } catch (e) { return false; }
}

function playerUrl(bvid, page) {
  return "https://player.bilibili.com/player.html?bvid=" + bvid + "&page=" + page +
    "&autoplay=1&danmaku=0&high_quality=1";
}
function pageUrl(bvid, page) {
  return "https://www.bilibili.com/video/" + bvid + "/?p=" + page;
}

function chip(text, kind) { return el("span", "chip" + (kind ? " " + kind : ""), text); }

function buildCard(card) {
  const node = el("article", "card");
  node.dataset.bvid = card.bvid;

  const thumb = el("div", "thumb");
  if (card.pic) {
    const im = el("img", "cover");
    im.referrerPolicy = "no-referrer";
    im.loading = "lazy";
    im.alt = "";
    im.addEventListener("error", () => { im.remove(); thumb.appendChild(el("div", "ph", "▶")); });
    im.src = card.pic;
    thumb.appendChild(im);
  } else {
    thumb.appendChild(el("div", "ph", "▶"));
  }
  if (card.duration) thumb.appendChild(el("span", "dur", fmtDur(card.duration)));
  node.appendChild(thumb);

  const body = el("div", "body");
  body.appendChild(el("div", "title", card.title || card.bvid));
  const sub = el("div", "sub");
  if (card.author) sub.appendChild(el("span", "", card.author));
  if (card.pubdate) sub.appendChild(el("span", "", fmtDate(card.pubdate)));
  sub.appendChild(el("span", "", card.bvid));
  body.appendChild(sub);

  const chips = el("div", "chips");
  if (card.play && card.play.available) {
    chips.appendChild(chip("直链 " + (card.play.quality ? (card.play.quality === 16 ? "360P" : card.play.quality) : "360P") +
      (card.play.size ? " · " + fmtSize(card.play.size) : ""), "ok"));
  } else {
    chips.appendChild(chip("直链不可用", "bad"));
  }
  if (card.pages && card.pages.length > 1) chips.appendChild(chip("多P · " + card.pages.length + " P", "warn"));
  if (card.smP1Only) chips.appendChild(chip("神马仅 P1 可推导", "warn"));
  if (card.errors && card.errors.length) {
    chips.appendChild(chip(card.errors[0], "bad"));
    chips.title = card.errors.join("\n");
  }
  body.appendChild(chips);
  node.appendChild(body);

  let currentPage = 1;
  let currentPlay = card.play;

  if (card.pages && card.pages.length > 1) {
    const wrap = el("div", "partsel");
    wrap.appendChild(el("span", "", "分P："));
    const select = el("select");
    card.pages.forEach((p, i) => {
      const opt = el("option", "", "P" + (p.page || i + 1) + " " + (p.part || "").slice(0, 18));
      opt.value = String(i);
      select.appendChild(opt);
    });
    select.addEventListener("change", async () => {
      const page = card.pages[Number(select.value)];
      currentPage = page.page || Number(select.value) + 1;
      select.disabled = true;
      try {
        currentPlay = await invoke("play_url", { bvid: card.bvid, cid: page.cid });
        directBtn.classList.toggle("off", !(currentPlay && currentPlay.available));
        toast("已切到 P" + currentPage + (currentPlay.available ? "，直链就绪" : "，该 P 无单文件直链"));
      } catch (err) {
        currentPlay = null;
        directBtn.classList.add("off");
        toast("切换失败：" + err);
      } finally {
        select.disabled = false;
      }
    });
    wrap.appendChild(select);
    node.appendChild(wrap);
  }

  const acts = el("div", "acts");
  const smBtn = el("button", "main", "复制神马链接");
  smBtn.addEventListener("click", () => copy(card.smUrl, "神马链接", smBtn));
  acts.appendChild(smBtn);

  const directBtn = el("button", "", "复制直链");
  if (!(card.play && card.play.available)) directBtn.classList.add("off");
  directBtn.addEventListener("click", () => {
    const url = currentPlay && currentPlay.available ? currentPlay.url : "";
    if (!url) { toast("这条没有单文件直链，试试神马或纯净播放器"); return; }
    copy(url, "直链", directBtn);
  });
  acts.appendChild(directBtn);

  const playerBtn = el("button", "", "复制纯净播放器");
  playerBtn.addEventListener("click", () => copy(playerUrl(card.bvid, currentPage), "纯净播放器链接", playerBtn));
  acts.appendChild(playerBtn);

  const pageBtn = el("button", "", "复制原页");
  pageBtn.addEventListener("click", () => copy(pageUrl(card.bvid, currentPage), "原页链接", pageBtn));
  acts.appendChild(pageBtn);

  const bvBtn = el("button", "", "复制 BV");
  bvBtn.addEventListener("click", () => copy(card.bvid, "BV 号", bvBtn));
  acts.appendChild(bvBtn);

  node.appendChild(acts);
  return node;
}

function fmtCount(n) {
  if (!n) return "0";
  if (n >= 10000) return (n / 1000).toFixed(0) + "k";
  return String(n);
}

function buildRepoCard(repo) {
  const node = el("article", "card gh");
  const body = el("div", "body gh-body");
  const head = el("div", "gh-head");
  head.appendChild(el("span", "gh-owner", (repo.ownerLogin || "") + " /"));
  head.appendChild(el("span", "gh-name", repo.name || repo.fullName || ""));
  body.appendChild(head);
  if (repo.description) body.appendChild(el("div", "gh-desc", repo.description));

  const chips = el("div", "chips");
  chips.appendChild(chip("★ " + fmtCount(repo.stars), "ok"));
  if (repo.forks) chips.appendChild(chip("⑂ " + fmtCount(repo.forks)));
  if (repo.language) chips.appendChild(chip(repo.language));
  if (repo.pushedAt) chips.appendChild(chip("更新 " + repo.pushedAt));
  if (repo.branch) chips.appendChild(chip("分支 " + repo.branch));
  body.appendChild(chips);
  node.appendChild(body);

  const acts = el("div", "acts");
  const mk = (label, text, kind) => {
    const button = el("button", kind || "", label);
    button.addEventListener("click", () => copy(text, label, button));
    acts.appendChild(button);
  };
  mk("复制仓库地址", repo.htmlUrl, "main");
  mk("复制 clone 命令", repo.cloneCmd);
  mk("复制加速 clone", repo.proxyCloneCmd);
  mk("复制加速 zip", repo.proxyArchiveUrl);
  mk("复制 README", repo.proxyReadmeUrl);
  mk("复制 Releases", repo.releasesUrl);
  node.appendChild(acts);
  return node;
}

function render(result) {
  state.cards = result.cards || [];
  state.repos = result.repos || [];
  state.mode = result.mode || "keyword";
  els.grid.textContent = "";

  if (state.mode === "gh") {
    const head = ["<b>GitHub 仓库</b>"];
    if (result.keyword) head.push("搜索「" + esc(result.keyword) + "」");
    head.push("共 <b>" + state.repos.length + "</b> 个");
    els.meta.innerHTML = head.join("　");
    if (!state.repos.length) els.grid.appendChild(el("div", "empty", "没搜到仓库，换个关键词，或直接输 owner/repo。"));
    state.repos.forEach((repo) => els.grid.appendChild(buildRepoCard(repo)));
    els.batch.hidden = state.repos.length === 0;
    els.copyAllSm.textContent = "复制全部 clone";
    els.copyAllDirect.textContent = "复制全部加速 zip";
    banner((result.errors || []).filter(Boolean).join("；"));
    return;
  }

  els.copyAllSm.textContent = "复制全部神马链接";
  els.copyAllDirect.textContent = "复制全部直链";

  const modeText = state.mode === "bv" ? "单条校验"
    : state.mode === "up" ? "UP 主"
    : "关键词";
  const parts = ["<b>" + modeText + "</b>"];
  if (result.user && result.user.name) {
    parts.push("UP " + esc(result.user.name) + " · mid " + result.user.mid + " · 粉丝 " + result.user.fans);
  }
  if (result.keyword) parts.push("关键词「" + esc(result.keyword) + "」");
  parts.push("共 <b>" + state.cards.length + "</b> 条");
  els.meta.innerHTML = parts.join("　");

  if (!state.cards.length) {
    els.grid.appendChild(el("div", "empty", "没拿到结果，换个关键词再试。"));
  }
  state.cards.forEach((card) => els.grid.appendChild(buildCard(card)));
  els.batch.hidden = state.cards.length === 0;

  const errors = (result.errors || []).filter(Boolean);
  banner(errors.length ? errors.join("；") : "");
}

function esc(text) {
  return String(text == null ? "" : text)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

async function search() {
  if (state.busy) return;
  const entry = els.entry.value.trim();
  if (!entry) { els.entry.focus(); toast("先输入 BV 号 / UP 主名字 / 关键词"); return; }
  if (!invoke) { banner("Tauri 桥接不可用：请用 bili-lite.exe 打开，不要直接双击 index.html"); return; }

  state.busy = true;
  els.go.disabled = true;
  els.progress.hidden = false;
  banner("");
  const source = els.source ? els.source.value : "auto";
  els.meta.innerHTML = source === "gh"
    ? "正在问 GitHub（直连不通会自动走镜像）…"
    : "正在抓取并校验，每条视频要过 B 站两次接口…";
  try {
    const result = await invoke("resolve", { entry, limit: Number(els.limit.value), source });
    render(result);
  } catch (err) {
    els.grid.textContent = "";
    els.batch.hidden = true;
    banner(String(err));
    els.meta.textContent = "出错了，改一下输入再试。";
  } finally {
    state.busy = false;
    els.go.disabled = false;
    els.progress.hidden = true;
  }
}

function copyAll(kind) {
  if (state.mode === "gh") {
    if (!state.repos || !state.repos.length) { toast("还没有结果"); return; }
    const text = kind === "sm"
      ? state.repos.map((r) => r.cloneCmd).join("\n")
      : state.repos.map((r) => r.proxyArchiveUrl).join("\n");
    copy(text, kind === "sm" ? state.repos.length + " 条 clone 命令" : "全部加速 zip 链接",
      kind === "sm" ? els.copyAllSm : els.copyAllDirect);
    return;
  }
  if (!state.cards.length) { toast("还没有结果"); return; }
  let text = "";
  if (kind === "sm") {
    text = state.cards.map((c) => c.smUrl + "\t" + c.title).join("\n");
  } else {
    text = state.cards
      .map((c) => (c.play && c.play.available ? c.title + "\t" + c.play.url : ""))
      .filter(Boolean)
      .join("\n");
    if (!text) { toast("这批都没有单文件直链"); return; }
  }
  copy(text, kind === "sm" ? state.cards.length + " 条神马链接" : "全部直链", kind === "sm" ? els.copyAllSm : els.copyAllDirect);
}

els.go.addEventListener("click", search);
els.entry.addEventListener("keydown", (event) => { if (event.key === "Enter") search(); });
els.copyAllSm.addEventListener("click", () => copyAll("sm"));
els.copyAllDirect.addEventListener("click", () => copyAll("direct"));
els.fallbackClose.addEventListener("click", () => { els.fallback.hidden = true; });
els.fallback.addEventListener("click", (event) => { if (event.target === els.fallback) els.fallback.hidden = true; });
els.entry.focus();
