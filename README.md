# bili-lite · B 站低网速播放助手

[![release](https://img.shields.io/github/v/release/FoolishWiser/bili-lite?label=release)](https://github.com/FoolishWiser/bili-lite/releases/latest)
[![license](https://img.shields.io/github/license/FoolishWiser/bili-lite)](LICENSE)
[![stars](https://img.shields.io/github/stars/FoolishWiser/bili-lite)](https://github.com/FoolishWiser/bili-lite/stargazers)

**下载**：[绿色版 bili-lite.exe](https://github.com/FoolishWiser/bili-lite/releases/latest/download/bili-lite.exe) ·
[安装包](https://github.com/FoolishWiser/bili-lite/releases/latest/download/bili-lite_0.2.0_x64-setup.exe) ·
[自带运行时单文件 exe](https://github.com/FoolishWiser/bili-lite/releases/latest/download/bili-lite-bundled-0.2.0.exe) ·
[自带运行时 zip 目录版](https://github.com/FoolishWiser/bili-lite/releases/latest/download/bili-lite-bundled-0.2.0.zip)

> 机房 / 弱网环境专用。应用只做三件事：**搜索、校验、复制链接**。
> 不内嵌整个 B 站网页，也不替你装浏览器 —— 找到的链接你可以粘到任何浏览器里播。

## 0.2.0 有什么不一样

| 变化 | 说明 |
| --- | --- |
| **分栏搜索** | 顶部三栏：**B站搜索**（默认）/ **找关键词** / **找UP**。不再猜你输入的是人名还是关键词 |
| **只校验直链** | 从「视频可见性 + 直链 + 神马收录」三路校验，减到只发 `pagelist` + `playurl` 两个请求：卡片先出、徽章后补 |
| **应用内播放** | 卡片上的「▶ 播放」直接在应用里播单文件直链（无弹幕、无推荐、无广告）；多 P 可切分 P |
| **神马窗口** | 「神马代理」按钮在应用内开第二个窗口加载神马中间页；失败时回落系统浏览器 |
| **cookie.txt** | 读取 exe 同目录的 `cookie.txt`，登录后能拿到 720P 直链（游客只有 360P） |
| **数据只在 %TEMP%** | 不建本地数据文件夹、不写日志、不留历史；WebView2 缓存固定在 `%TEMP%\bili-lite\EBWebView` |
| **自带运行时版** | 额外提供内含 WebView2 固定版本的完整包，给没装 Edge 运行时的机房电脑用 |

## 它解决什么问题

机房里 B 站能搜、但网页播放器卡成 PPT（弹幕、推荐、播放器本身都要加载）。实测在弱网下：

| 方式 | 链接形态 | 结果 |
| --- | --- | --- |
| 神马中间页 | `page.sm.cn/blm/node-page-new-995/index?h=www.bilibili.com&id=26_<md5>` | 可播，画质由神马侧代理，页面只有播放器 |
| 单文件直链 | `upos-sz-*.bilivideo.com/.../*.mp4` | 360P（登录后 720P），无 Referer / 无 Cookie 也能播，约 2 小时后过期 |
| 纯净播放器 | `player.bilibili.com/player.html?bvid=...` | 只加载 core.js，比原页轻很多 |

两个关键结论：

- 神马 id **可以离线算**：`id = "26_" + md5("https://www.bilibili.com/video/<BV>")`。哪怕神马搜索页抓不到也能直接给出链接；是否收录打开就知道（未收录是空壳页）。
- 未登录时 B 站把单文件直链（`fnval=0`）固定降回 **360P**；480P 以上只有 DASH 分片（音视频分离、多请求），弱网反而更卡。所以默认只取单文件 360P，有 cookie 时尝试 720P。

## 三个搜索栏

| 栏位 | 你输入什么 | 拿到什么 | 请求量 |
| --- | --- | --- | --- |
| **B站搜索**（默认） | 任意关键词，或 BV 号 | 综合排序前 N 条视频卡片 | 1 次搜索 + 每条 2 个校验请求 |
| **找关键词** | 关键词 | 视频搜索，可另选排序（综合 / 最新 / 最多播放） | 同上 |
| **找UP** | UP 主名字（可写一半，如「子文」） | 候选 UP 主芯片 + 选中那位的投稿列表 | 1 次用户搜索 + 1~4 次视频搜索 + 校验 |

- 三栏都支持直接粘 **BV 号**（如 `BV1YPgh6TEWH`）→ 变成单条卡片，不取直链（省流量）。
- **找UP** 的排序规则：用户搜索结果按「名字分 + 粉丝量级」排序并跳过 0 投稿账号，取前 4 个候选；某个候选名下没搜到投稿时自动换下一个，并提示可改用关键词搜索。
- 关键词搜视频按「最热 → 综合 → 最新」翻页：B 站 space 接口有风控（412 / -352），而「最新」排序会被「提到 TA 的小号」挤出前几页，所以三种排序都试。

## 校验徽章

每条视频卡片右下先显示「校验中…」，随后逐个变成：

| 徽章 | 含义 |
| --- | --- |
| `直链 360P · 25.1 MB` | 能拿到单文件直链，可直接播 / 复制 |
| `直链 720P · 88 MB` | 有 cookie.txt 且服务端给了 720P |
| `仅 DASH` | 只有音视频分离的分片，本工具不下载 |
| `需登录` | 服务端要求登录（常见于高画质、部分番剧） |
| `未校验` | 关闭了自动校验，或校验超时 / 被风控 |

并发 3 条、每条之间留间隔，避免触发 B 站 412。

## 按钮 = 复制（或应用内播）

- **▶ 播放** —— 应用内播放该条直链；多 P 视频先在卡片下拉里选 P
- **神马代理** —— 应用内新窗口打开神马中间页（失败回落系统浏览器）
- **复制神马链接 / 复制直链 / 复制原页 / 复制 BV** —— 只写剪贴板，不打开任何窗口
- 顶部批量：**复制全部神马链接** / **复制全部直链**（每行「标题 \t 链接」）

## cookie.txt（可选）

把 B 站 cookie 写到 **exe 同目录**的 `cookie.txt`（UTF-8），启动时自动读取，界面右上角显示「cookie: 已加载 N 项」，点刷新图标可重新读。支持三种写法：

```
SESSDATA=xxxxxxxx; bili_jct=yyyyyyyy; buvid3=zzzz
```

```
# 一行一个 key=value
SESSDATA=xxxxxxxx
bili_jct=yyyyyyyy
```

也可以把浏览器「复制为 cURL」里的整段 Cookie 贴进来。cookie 只存在内存、只发给 `api.bilibili.com`，不写日志、不在界面上显示值。想回游客模式就删掉文件再点刷新。

## 安装

1. **绿色版**：下载 `bili-lite.exe` 双击即用（要求系统已有 WebView2 运行时 —— 装过新版 Edge 的 Win10 / Win11 一般都有）。
2. **安装包**：`bili-lite_0.2.0_x64-setup.exe`，按当前用户安装，不写系统目录。
3. **自带运行时单文件 exe**：`bili-lite-bundled-0.2.0.exe`（约 213MB），双击后自解压到 `%TEMP%\bili-lite-sfx\0.2.0` 并启动 —— 首次约 10 秒，之后复用同一份解压结果；机器上没有 WebView2 也能跑。
4. **自带运行时 zip 目录版**：`bili-lite-bundled-0.2.0.zip`（约 300MB），解压后目录结构如下，双击 `bili-lite.exe` 即可：

   ```
   bili-lite\
   ├─ bili-lite.exe
   ├─ cookie.txt      （可选，自己建）
   └─ runtime\WebView2\msedgewebview2.exe …（WebView2 固定版 157.0.4341.60，约 680MB）
   ```

运行时选择顺序：exe 同目录 `runtime/WebView2/msedgewebview2.exe` 存在就用它（等价于设置 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`），否则用系统已安装的运行时。两者都没有时启动会报「WebView2 初始化失败」，并提示装运行时或换自带版。

## 数据与隐私

- 唯一会写盘的地方是 WebView2 的用户数据目录：`%TEMP%\bili-lite\EBWebView`（可用环境变量 `BILI_LITE_DATA_DIR` 覆盖，排障用）。
- 不写日志、不写历史、不建 AppData 文件夹、不收集任何信息。
- 查询缓存只在内存里，30 分钟过期，退出即消失。
- 所有请求只发往 `api.bilibili.com`、`page.sm.cn`、`*.bilivideo.com`。

## 从源码构建

需要 Rust（stable）、Node.js、VS Build Tools（MSVC 链接器）：

```bash
cd app
npm install
npm run tauri build
```

国内建议先换 crates 镜像（`%USERPROFILE%\.cargo\config.toml`）：

```toml
[source.crates-io]
replace-with = "rsproxy-sparse"
[source.rsproxy-sparse]
registry = "sparse+https://rsproxy.cn/index/"
```

两个已知坑：

- **D8050**：直接 `cargo build` 时 cc-rs 调 `cl.exe` 可能报「未能将命令行放入调试记录中」。把命令放进「先 `call vcvars64.bat` 再 cargo」的 bat 里跑即可。
- `#[tauri::command]` 不能放在 crate 根模块（tauri-macros 会生成重复宏），命令都放在 `src/commands.rs`。

自检（不需要 GUI）：

```bash
cd app/src-tauri
cargo run --bin bili-lite-selftest
```

八项：神马 id 推导 / cookie 状态 / view / pagelist / probe_play / search / bili_user / up_videos。

## 目录

```
app/                   Tauri 工程
  src/                 前端（index.html / app.js / style.css）
  src-tauri/src/       Rust：bili.rs（B站接口）、commands.rs（命令）、lib.rs（窗口/数据目录）
  src-tauri/src/bin/   selftest
dist/                  构建产物（exe + 安装包）
legacy/                0.1.x 的 PowerShell 版（已弃用，留作参考）
```

## 已知限制

- 未登录只有 360P（单文件直链上限）；720P 需要 cookie.txt 且该视频对游客开放。
- 直链约 2 小时后过期，过期就再点一次「复制直链」。
- 神马中间页只支持**单 P 已收录**视频：多 P 只有 P1 能这样推导，未收录是空壳页。
- 高并发 / 频繁操作会被 B 站风控（412），工具已做串行 + 间隔，仍建议一次别搜太多次。
- 不支持番剧 / 付费内容（需要大会员与登录态）。
- 自带运行时版体积较大：解压约 680MB、单文件 exe 约 213MB、zip 约 300MB。单文件 exe 首次启动会把运行时解压到 `%TEMP%\bili-lite-sfx`，关掉应用后可手动删除。装过新版 Edge 的机器用绿色版即可，只有确实没有 WebView2 的机房电脑才需要完整包。

## 排障

| 现象 | 处理 |
| --- | --- |
| 启动报「WebView2 初始化失败」 | 装 [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)，或改用自带运行时版 |
| 启动报「目录不可写」 | 设置 `BILI_LITE_DATA_DIR` 指向一个可写目录再启动 |
| 卡在「校验中…」 | 弱网或风控，等一会儿点单条重试；也可关掉自动校验 |
| 搜不到想看的 UP | 换「找UP」栏，或输入完整名字 |
| 复制失败 | 会弹出只读输入框，手动 Ctrl+C |

## 免责声明

本工具仅用于个人学习与弱网环境下的播放便利，所有内容版权归哔哩哔哩及原作者所有。请勿用于批量抓取、二次分发或任何商业用途。

## License

MIT © 2026 FoolishWiser
