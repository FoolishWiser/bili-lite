# bili-lite · B 站低网速播放助手

[![release](https://img.shields.io/github/v/release/FoolishWiser/bili-lite?label=release)](https://github.com/FoolishWiser/bili-lite/releases/latest)
[![license](https://img.shields.io/github/license/FoolishWiser/bili-lite)](LICENSE)
[![stars](https://img.shields.io/github/stars/FoolishWiser/bili-lite)](https://github.com/FoolishWiser/bili-lite/stargazers)

**下载**：[绿色版 bili-lite.exe](https://github.com/FoolishWiser/bili-lite/releases/download/v0.1.0/bili-lite.exe) ·
[安装包](https://github.com/FoolishWiser/bili-lite/releases/download/v0.1.0/bili-lite_0.1.0_x64-setup.exe) ·
[全部 release](https://github.com/FoolishWiser/bili-lite/releases/latest)

> 机房 / 弱网环境专用。应用只做三件事：**抓取、校验、复制链接**。播放交给浏览器或神马代理中间页。
> 所有按钮都只把链接写进剪贴板 —— 不会弹播放器、不会调外部程序、不会内嵌整个 B 站网页。

![界面截图](docs/screenshot.png)

## 它解决什么问题

机房里 B 站能搜、但网页播放器卡成 PPT（弹幕、推荐、播放器本身都要加载）。实测在弱网下：

| 方式 | 链接形态 | 结果 |
| --- | --- | --- |
| 神马中间页 | `page.sm.cn/blm/node-page-new-995/index?h=www.bilibili.com&id=26_<md5>` | 可播，画质由神马侧代理，页面只有播放器 |
| 单文件直链 | `upos-sz-*.bilivideo.com/.../*.mp4` | 360P，无 Referer / 无 Cookie 也能播，2 小时后过期 |
| 纯净播放器 | `player.bilibili.com/player.html?bvid=...` | 只加载 core.js，比原页轻很多 |

两个关键结论：

- 神马 id **可以离线算**：`id = "26_" + md5("https://www.bilibili.com/video/<BV>")`。所以哪怕神马搜索页抓不到，也能直接给出链接；是否收录打开就知道（未收录是空壳页）。
- 未登录时 B 站把单文件直链（`fnval=0`）固定降回 **360P**；480P 以上只有 DASH 分片（音视频分离、多请求），弱网反而更卡。所以本工具只取单文件 360P。

## 功能

输入框支持四种东西，回车即搜：

| 输入 | 行为 |
| --- | --- |
| `BV1YPgh6TEWH` | 单条校验：标题、UP 主、时长、直链可用性、神马链接 |
| `小潮院长` / `子文` / `子文又饿了` | **自动识别 UP 主**（模糊匹配，「子文」会落到粉丝最多的「子文又饿了」），只给 TA 的投稿 |
| `美国盒饭` / `盒饭` | 关键词搜视频 |
| `tauri-apps/tauri` / `https://github.com/...` | GitHub 仓库卡片（附加能力，见下） |

显式语法（避免歧义）：

- `up:子文` —— 强制当 UP 主，不做关键词搜索
- `kw:子文` —— 强制当关键词，不解析 UP 主
- `子文!` —— 结尾感叹号等价于强制 UP

匹配是**严格**的：一旦识别成 UP 主，返回的就是 TA 的投稿；名下确实没有视频投稿时，会提示「改成关键词请加 kw:」，而不是偷偷退化成关键词搜索把别人的视频塞给你。反过来，关键词搜索时如果 B 站有个同名 UP 主，结果里会附带提示「想只看 TA 就输 up:名字」。

判断一个词到底是「UP 主名字」还是「关键词」，靠三道闸（都在 `app/src-tauri/src/commands.rs` + `bili.rs`）：

1. **名字分 + 人气分**：名字完全相同 1000 分、互相包含 860/820 分，再加上粉丝量级（每 10 倍 +10 分，上限 +60）。所以输入「子文」不会落到粉丝 5 的同名小号上，而是落到「子文又饿了」。
2. **有没有投稿**：B 站用户搜索里 `videos == 0` 的账号直接跳过，候选依次最多试 4 个（第一个没稿件就换下一个）。
3. **作者占比**（最热排序的一次视频搜索）：UP 主的名字搜出来几乎全是 TA 自己的稿件（实测「小潮院长」41/42、「子文」40/42），而「盒饭」这种关键词作者五花八门 → 走关键词搜索。命中一半以上才当 UP 主。

UP 主的投稿列表按「最热 → 综合 → 最新」三种排序依次翻页按作者过滤：B 站 space 接口有风控（412 / -352），关键词搜索在「最新」排序下会被「提到 TA 的小号」挤出前几页（实测「小潮院长」按最新前 4 页 0 条命中，按最热第 1 页 41/42 命中）。

每条视频都现场过接口：`view`（是否可见）、`playurl`（能否拿到单文件直链），卡片上标出「直链 360P · 25.1 MB」「神马已收录」，拿不到的会灰掉并写明原因。多 P 视频卡片里有「分P」下拉框，切换后直链自动跟着切（神马中间页只支持单 P，会标注「神马仅 P1 可推导」）。

### 按钮 = 复制

卡片上的按钮全部只复制：

- **神马代理播放**（首选，弱网最稳）
- **直链**、**纯净播放器**、**原页**、**BV 号**
- 顶部批量：**复制全部神马链接** / **复制全部直链**（`标题\t链接`，可直接丢给下载器）

复制失败时（剪贴板被占用）会弹出一个只读文本框，手动 Ctrl+C 即可。

### GitHub（附加能力）

输入 `owner/repo` 或仓库链接，或把数据源切到 GitHub 后搜关键词，会出仓库卡片：仓库地址、`git clone`、加速 clone（`gh-proxy.com`）、加速 zip、README、Releases —— 同样只复制。

> 国内直连 `api.github.com` 经常不通，工具会**自动回退到 gh-proxy 镜像**；本机实测直连被拦时镜像 200 可用。

## 安装 / 运行

两种方式，任选：

1. **绿色版**：下载 release 里的 `bili-lite.exe`，双击即用（约 7.6 MB，不需要安装）。
2. **安装包**：`bili-lite_0.1.0_x64-setup.exe`（约 3.9 MB，NSIS，装到当前用户，带 WebView2 引导）。

系统要求：Windows 10/11 x64，依赖 **WebView2 Runtime**（Win10/11 一般自带；缺的话装安装包会自动补）。

## 从源码构建

需要 Rust stable（msvc）、VS BuildTools（MSVC + Windows SDK）、Node.js。

```bat
:: 国内建议先配 crates 镜像
:: %USERPROFILE%\.cargo\config.toml
:: [source.crates-io]
:: replace-with = "rsproxy-sparse"
:: [source.rsproxy-sparse]
:: registry = "sparse+https://rsproxy.cn/index/"

cd app
npm install
npm run tauri build
```

> 编译期要 MSVC 的 `cl.exe`：请在**已 call vcvars64.bat 的 cmd** 里执行，否则 cc-rs 编译 C 依赖会报 `cl: 命令行 error D8050`。

产物：

- `app/src-tauri/target/release/bili-lite.exe`
- `app/src-tauri/target/release/bundle/nsis/bili-lite_0.1.0_x64-setup.exe`

自检（不开窗口，直接验 8 条链路：md5 推导 / view / playurl / 搜索 / UP 解析 / UP 投稿过滤 / GitHub 搜索 / GitHub 单仓库）：

```bat
cd app\src-tauri
cargo run --bin bili-lite-selftest
```

## 目录

```
app/
  src/                  前端（原生 HTML/CSS/JS，无框架、无打包器）
  src-tauri/
    src/lib.rs          入口：命令注册 + WebView2 数据目录退避
    src/commands.rs     命令层：入口判定、UP 匹配、并发编排
    src/bili.rs         B 站接口（view / search / bili_user / playurl）
    src/github.rs       GitHub 接口（直连 → gh-proxy 镜像回退）
    src/md5sm.rs        神马 id 离线推导
    src/state.rs        内存缓存（30 分钟）
    src/bin/selftest.rs 八链路自检
legacy/                 最早的 PowerShell 版（生成 HTML 卡片页），仅作参考
```

## 已知限制

- 未登录直链只有 360P；要更高画质得登录，本工具不做登录（也不碰 Cookie）。
- 直链 2 小时过期，过期重新点一次即可。
- 神马中间页只支持单 P。
- B 站搜索接口有风控：连续快速请求会返回 412。工具内已做重试（3 次退避）与分批（每批 3 条、间隔 250ms）；仍报风控就等十几秒。
- 付费、地区限制、仅 DASH 的视频拿不到单文件直链，卡片会显示「直链不可用」，此时用神马或纯净播放器。
- UP 匹配是启发式（精确 → 包含 → 字符重合 + 粉丝量级 + 作者占比），极端名字（纯符号、超长、跟关键词撞车）仍可能判错，用 `up:` / `kw:` 兜底。

## 运行环境与数据目录

- WebView2 用户数据目录优先 `%LOCALAPPDATA%\bili-lite\EBWebView`；不可写时自动退到 exe 同目录 `bili-lite-data`，再退到 `%TEMP%\bili-lite-data`，可用 `BILI_LITE_DATA_DIR` 指定。
- Windows 上 Tauri 会强制指定 WebView2 data directory；目录建不出来会报 `拒绝访问 (os error 5)`，能建但 WebView2 起不来会报 `0x8000FFFF 灾难性错误`。多候选退避就是为这两种情况准备的。

## 排障

| 现象 | 处理 |
| --- | --- |
| 双击没反应 | 用 cmd 跑 `bili-lite.exe` 看 stderr，多半是数据目录不可写 |
| 封面不显示 | 封面来自 `i0/i1/i2.hdslb.com`，被拦时显示占位 ▶，不影响链接 |
| 全部「B站风控校验」 | 接口风控是 IP 级短时封禁，等十几秒 |
| GitHub 全部失败 | 直连与镜像都不通；多半是网络完全断外网 |
| 复制提示失败 | 弹窗给出链接文本，手动 Ctrl+C |

## 免责声明

仅供个人在弱网环境观看已公开视频使用。工具不破解、不下载付费内容、不绕过登录，只拼接公开接口与公开的代理中间页链接。请遵守 B 站用户协议与当地法律。

## License

MIT
