#requires -Version 5.1
<#
  bili-lite.ps1  -  B站低网速播放工具
  输入 UP 主名字 / 关键词 / BV 号 -> 抓取候选视频并逐条校验 -> 生成卡片页 -> 用默认浏览器播放
  三条播放链路:
    1) 神马代理播放   https://page.sm.cn/blm/node-page-new-995/index?h=www.bilibili.com&id=26_<md5(视频URL)>
    2) 极简直链       B站 playurl(fnval=0) 返回的单文件 mp4，页面内 <video> 直接播放
    3) 纯净播放器     https://player.bilibili.com/player.html?bvid=...
  零第三方依赖，仅需 Windows 自带 PowerShell 5.1。全程只写 out/ 目录。
#>
[CmdletBinding()]
param(
  [string]$Up,
  [string]$Query,
  [string]$Bv,
  [int]$Limit = 8,
  [int]$Quality = 16,
  [ValidateSet('totalrank','pubdate','click','dm','stow')][string]$Sort = 'totalrank',
  [int]$Part = 1,
  [switch]$NoOpen,
  [switch]$Download,
  [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'Continue'
try {
  [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
  $script:OutputEncoding = [System.Text.Encoding]::UTF8
} catch { }
try { [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 } catch { }

$Root = $env:BILI_LITE_ROOT
if (-not $Root) { $Root = Split-Path -Parent $MyInvocation.MyCommand.Path }
if ($Root) { try { $Root = [IO.Path]::GetFullPath($Root) } catch { } }
if (-not $Root) { $Root = (Get-Location).Path }
$OutDir = Join-Path $Root 'out'
if (-not (Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }
$CachePath = Join-Path $OutDir 'cache.json'
$HtmlPath = Join-Path $OutDir 'preview.html'

$script:UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36'
$script:ApiBase = 'https://api.bilibili.com'
$script:MixinTab = @(46,47,18,2,53,8,23,32,15,50,10,31,58,3,45,35,27,43,5,49,33,9,42,19,29,28,14,39,12,38,41,13,37,48,7,16,24,55,40,61,26,17,0,1,60,51,30,4,22,25,54,21,56,59,6,63,57,62,11,36,20,34,44,52)
$script:Cache = $null
$script:CacheLoaded = $false

function Write-Log([string]$msg, [string]$color = 'Gray') { Write-Host $msg -ForegroundColor $color }
function Write-Step([string]$msg) { Write-Host ('   · ' + $msg) -ForegroundColor DarkGray }
function Write-Bad([string]$msg) { Write-Host ('   ! ' + $msg) -ForegroundColor Yellow }

function Get-Epoch { return [long]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) }

function Get-Md5Hex([string]$text) {
  $md5 = [System.Security.Cryptography.MD5]::Create()
  try {
    $bytes = $md5.ComputeHash([Text.Encoding]::UTF8.GetBytes($text))
    return (($bytes | ForEach-Object { $_.ToString('x2') }) -join '')
  } finally { $md5.Dispose() }
}

function Get-Cache {
  if ($script:CacheLoaded) { return $script:Cache }
  $script:Cache = @{ wbi = $null; buvid = $null; checks = @{} }
  if (Test-Path -LiteralPath $CachePath) {
    try {
      $raw = [IO.File]::ReadAllText($CachePath, [Text.Encoding]::UTF8)
      if ($raw.Trim().Length -gt 2) {
        $obj = $raw | ConvertFrom-Json
        if ($obj.wbi) { $script:Cache.wbi = @{ mixin = [string]$obj.wbi.mixin; ts = [long]$obj.wbi.ts } }
        if ($obj.buvid) { $script:Cache.buvid = @{ b3 = [string]$obj.buvid.b3; b4 = [string]$obj.buvid.b4; ts = [long]$obj.buvid.ts } }
        if ($obj.checks) {
          foreach ($p in $obj.checks.PSObject.Properties) { $script:Cache.checks[$p.Name] = $p.Value }
        }
      }
    } catch { }
  }
  $script:CacheLoaded = $true
  return $script:Cache
}

function Save-Cache {
  $c = Get-Cache
  $o = [ordered]@{ wbi = $c.wbi; buvid = $c.buvid; checks = $c.checks }
  try {
    $json = $o | ConvertTo-Json -Depth 8 -Compress
    [IO.File]::WriteAllText($CachePath, $json, (New-Object System.Text.UTF8Encoding($false)))
  } catch { }
}

function Format-Query([hashtable]$query) {
  $parts = @()
  foreach ($k in ($query.Keys | Sort-Object)) {
    $v = [string]$query[$k]
    $v = $v -replace "[!'()*]", ''
    $parts += ($k + '=' + [Uri]::EscapeDataString($v))
  }
  return ($parts -join '&')
}

function Invoke-Http([string]$url, [hashtable]$headers = @{}, [int]$timeout = 15) {
  $h = @{ 'User-Agent' = $script:UA; 'Referer' = 'https://www.bilibili.com/' }
  foreach ($k in $headers.Keys) { $h[$k] = $headers[$k] }
  return Invoke-WebRequest -Uri $url -Headers $h -UseBasicParsing -TimeoutSec $timeout
}

function Get-Buvid([switch]$Force) {
  $c = Get-Cache
  if (-not $Force -and $c.buvid -and [string]$c.buvid.b3 -and ((Get-Epoch) - [long]$c.buvid.ts) -lt 86400) { return $c.buvid }
  try {
    $resp = Invoke-Http ($script:ApiBase + '/x/frontend/finger/spi') @{} 10
    $obj = $resp.Content | ConvertFrom-Json
    if ($obj.data) {
      $c.buvid = @{ b3 = [string]$obj.data.b_3; b4 = [string]$obj.data.b_4; ts = (Get-Epoch) }
      Save-Cache
    }
  } catch { }
  if (-not $c.buvid) { $c.buvid = @{ b3 = ''; b4 = ''; ts = (Get-Epoch) } }
  return $c.buvid
}

function Invoke-Bili([string]$path, [hashtable]$query = $null, [int]$retry = 2) {
  $attempt = 0
  while ($true) {
    $attempt++
    $url = $script:ApiBase + $path
    if ($query -and $query.Count -gt 0) { $url = $url + '?' + (Format-Query $query) }
    $hdrs = @{}
    $bv = Get-Buvid
    if ([string]$bv.b3) { $hdrs['Cookie'] = 'buvid3=' + $bv.b3 + '; buvid4=' + $bv.b4 }
    try {
      $resp = Invoke-Http $url $hdrs 12
      $obj = $resp.Content | ConvertFrom-Json
      $code = 0
      if ($null -ne $obj.code) { $code = [int]$obj.code }
      if (($code -eq -352 -or $code -eq -799 -or $code -eq -509 -or $code -eq -412) -and $attempt -le $retry) {
        [void](Get-Buvid -Force)
        Start-Sleep -Milliseconds (700 * $attempt)
        continue
      }
      return $obj
    } catch {
      if ($attempt -le $retry) { Start-Sleep -Milliseconds (500 * $attempt); continue }
      return [pscustomobject]@{ code = -1; message = $_.Exception.Message }
    }
  }
}

function Get-WbiMixin([switch]$Force) {
  $c = Get-Cache
  if (-not $Force -and $c.wbi -and [string]$c.wbi.mixin -and $c.wbi.mixin.Length -eq 32 -and ((Get-Epoch) - [long]$c.wbi.ts) -lt 21600) { return [string]$c.wbi.mixin }
  $nav = Invoke-Bili '/x/web-interface/nav'
  $img = ''
  $sub = ''
  if ($nav.data -and $nav.data.wbi_img) {
    $img = [string]$nav.data.wbi_img.img_url
    $sub = [string]$nav.data.wbi_img.sub_url
  }
  if (-not $img -or -not $sub) { throw '无法获取 WBI 签名密钥（nav 无 wbi_img），可能是接口变更或网络异常' }
  $ik = $img.Substring($img.LastIndexOf('/') + 1)
  $ik = $ik.Substring(0, $ik.IndexOf('.'))
  $sk = $sub.Substring($sub.LastIndexOf('/') + 1)
  $sk = $sk.Substring(0, $sk.IndexOf('.'))
  $raw = $ik + $sk
  $sb = New-Object System.Text.StringBuilder
  foreach ($i in $script:MixinTab) { [void]$sb.Append($raw[$i]) }
  $mixin = $sb.ToString().Substring(0, 32)
  $c.wbi = @{ mixin = $mixin; ts = (Get-Epoch) }
  Save-Cache
  return $mixin
}

function Get-WbiQuery([hashtable]$query) {
  $mixin = Get-WbiMixin
  $all = @{}
  foreach ($k in $query.Keys) { $all[$k] = [string]$query[$k] }
  $all['wts'] = [string](Get-Epoch)
  $parts = @()
  foreach ($k in ($all.Keys | Sort-Object)) {
    $v = [string]$all[$k]
    $v = $v -replace "[!'()*]", ''
    $parts += ($k + '=' + [Uri]::EscapeDataString($v))
  }
  $q = $parts -join '&'
  return ($q + '&w_rid=' + (Get-Md5Hex ($q + $mixin)))
}

function Find-UpUser([string]$name) {
  $q = Get-WbiQuery @{ search_type = 'bili_user'; keyword = $name; page = 1 }
  $r = Invoke-Bili ('/x/web-interface/wbi/search/type?' + $q)
  if ($r.code -ne 0) { throw ('UP 主搜索失败: ' + $r.message + ' (' + $r.code + ')') }
  $list = @($r.data.result)
  if ($list.Count -eq 0) { return $null }
  $exact = $list | Where-Object { [string]$_.uname -eq $name } | Select-Object -First 1
  if ($exact) { return $exact }
  return $list[0]
}

function Search-Videos([string]$keyword, [string]$order, [int]$limit, [string]$authorFilter) {
  $out = New-Object System.Collections.ArrayList
  $page = 1
  $numPages = 1
  while ($page -le $numPages -and $out.Count -lt $limit) {
    $q = Get-WbiQuery @{ search_type = 'video'; keyword = $keyword; page = $page; page_size = 42; order = $order }
    $r = Invoke-Bili ('/x/web-interface/wbi/search/type?' + $q)
    if ($r.code -ne 0) { throw ('视频搜索失败: ' + $r.message + ' (' + $r.code + ')') }
    if ($page -eq 1) {
      $numPages = 0
      if ($r.data.numPages) { $numPages = [int]$r.data.numPages }
      if ($numPages -lt 1) { $numPages = 1 }
      if ($numPages -gt 20) { $numPages = 20 }
    }
    $items = @($r.data.result)
    if ($items.Count -eq 0) { break }
    foreach ($it in $items) {
      if ($out.Count -ge $limit) { break }
      if (-not $it.bvid) { continue }
      if ($authorFilter -and [string]$it.author -ne $authorFilter) { continue }
      [void]$out.Add($it)
    }
    $page++
    if ($out.Count -lt $limit) { Start-Sleep -Milliseconds (Get-Random -Minimum 150 -Maximum 300) }
  }
  return $out
}

function Get-ShenmaUrl([string]$bv) {
  $hash = Get-Md5Hex ('https://www.bilibili.com/video/' + $bv)
  return 'https://page.sm.cn/blm/node-page-new-995/index?h=www.bilibili.com&id=26_' + $hash + '&from=kkframenew_resultsearch'
}

function Test-Shenma([string]$bv) {
  $url = Get-ShenmaUrl $bv
  try {
    $resp = Invoke-WebRequest -Uri $url -Headers @{ 'User-Agent' = $script:UA } -UseBasicParsing -TimeoutSec 12
    $c = $resp.Content
    if ($c.Length -gt 8000 -and $c.Contains($bv)) { return [pscustomobject]@{ ok = $true; url = $url; msg = '' } }
    return [pscustomobject]@{ ok = $false; url = $url; msg = ('神马未收录（返回 ' + $c.Length + ' 字节空壳）') }
  } catch {
    return [pscustomobject]@{ ok = $false; url = $url; msg = ('神马页面请求失败: ' + $_.Exception.Message) }
  }
}

function Test-Video([string]$bv, [int]$qn, [int]$part) {
  $c = Get-Cache
  $key = $bv + '|' + $qn + '|' + $part
  $cached = $c.checks[$key]
  if ($cached -and ((Get-Epoch) - [long]$cached.ts) -lt 1800) { return $cached }

  $rec = [ordered]@{
    bvid = $bv; title = ''; owner = ''; duration = 0; pub = 0; pic = ''; pages = 0; cid = 0; page = $part
    viewOk = $false; viewMsg = ''
    playOk = $false; playUrl = ''; playQn = 0; playSize = 0; playMsg = ''
    shenmaOk = $false; shenmaUrl = (Get-ShenmaUrl $bv); shenmaMsg = ''
    ts = (Get-Epoch)
  }
  $v = Invoke-Bili ('/x/web-interface/view?bvid=' + $bv)
  if (-not $v -or $v.code -ne 0) {
    $rec.viewMsg = ('视频不可见: ' + [string]$v.message + ' (' + [string]$v.code + ')')
    $objBad = [pscustomobject]$rec
    $c.checks[$key] = $objBad
    Save-Cache
    return $objBad
  }
  $d = $v.data
  $rec.viewOk = $true
  $rec.title = [string]$d.title
  $rec.owner = [string]$d.owner.name
  $rec.duration = [int]$d.duration
  $rec.pub = [long]$d.pubdate
  $rec.pic = [string]$d.pic
  $pagesArr = @($d.pages)
  $rec.pages = $pagesArr.Count
  $pg = $pagesArr | Where-Object { [int]$_.page -eq $part } | Select-Object -First 1
  if (-not $pg) { $pg = $pagesArr[0] }
  $rec.cid = [long]$pg.cid

  $pi = $null
  try {
    $purl = $script:ApiBase + '/x/player/playurl?bvid=' + $bv + '&cid=' + [string]$rec.cid + '&qn=' + [string]$qn + '&fnval=0&platform=html5&high_quality=1'
    $presp = Invoke-Http $purl @{} 15
    $pi = $presp.Content | ConvertFrom-Json
  } catch {
    $rec.playMsg = ('直链接口失败: ' + $_.Exception.Message)
  }
  if ($pi) {
    if ([int]$pi.code -eq 0 -and $pi.data -and $pi.data.durl -and @($pi.data.durl).Count -gt 0) {
      $rec.playOk = $true
      $rec.playUrl = [string]@($pi.data.durl)[0].url
      $rec.playQn = [int]$pi.data.quality
      if (@($pi.data.durl)[0].size) { $rec.playSize = [long]@($pi.data.durl)[0].size }
    } elseif ([int]$pi.code -ne 0) {
      $rec.playMsg = ('无法直链: ' + [string]$pi.message + ' (' + [string]$pi.code + ')')
    } else {
      $rec.playMsg = '无法直链: 接口未返回单文件 durl（可能仅 DASH / 需登录高码率）'
    }
  }

  if ($part -gt 1) {
    $rec.shenmaMsg = '多P视频，神马中间页不支持（仅 P1 可推导）'
  } else {
    $sm = Test-Shenma $bv
    $rec.shenmaOk = [bool]$sm.ok
    $rec.shenmaUrl = [string]$sm.url
    $rec.shenmaMsg = [string]$sm.msg
  }

  $obj = [pscustomobject]$rec
  $c.checks[$key] = $obj
  Save-Cache
  return $obj
}

function Trim-Text([string]$s, [int]$n) {
  if (-not $s) { return '' }
  if ($s.Length -le $n) { return $s }
  return $s.Substring(0, $n - 1) + '…'
}

function Format-Duration([int]$sec) {
  $m = [math]::Floor($sec / 60)
  $s = $sec % 60
  return ('{0}:{1:d2}' -f $m, $s)
}

function Format-Size([long]$bytes) {
  if ($bytes -le 0) { return '-' }
  return ('{0:n1} MB' -f ($bytes / 1MB))
}

function Format-Date([long]$unix) {
  if ($unix -le 0) { return '' }
  $t = [datetime]'1970-01-01 00:00:00'
  return $t.AddSeconds($unix).ToLocalTime().ToString('yyyy-MM-dd')
}

function Get-QualityName([int]$qn) {
  switch ($qn) {
    16 { return '360P' }
    32 { return '480P' }
    64 { return '720P' }
    80 { return '1080P' }
    default { return ('qn' + $qn) }
  }
}

function Html-Esc([string]$s) {
  if ($null -eq $s) { return '' }
  return ($s -replace '&', '&amp;' -replace '<', '&lt;' -replace '>', '&gt;' -replace '"', '&quot;' -replace "'", '&#39;')
}

function Test-PageOpen([string]$title, [int]$tries) {
  # 轮询默认浏览器的窗口标题，能确认到就说明页面真的显示出来了
  if (-not $title) { return $false }
  for ($i = 0; $i -lt $tries; $i++) {
    Start-Sleep -Milliseconds 500
    $hit = @(Get-Process quark, msedge, chrome, firefox, iexplore, 360se, 360chrome, sogouexplorer, 'Maxthon', brave -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -and $_.MainWindowTitle.Contains($title) })
    if ($hit.Count -gt 0) { return $true }
  }
  return $false
}

function Open-Target([string]$target, [string]$title) {
  # 一律交给系统默认浏览器（ShellExecute 关联打开）
  try { Start-Process -FilePath $target -ErrorAction Stop } catch {
    try { Start-Process -FilePath 'cmd.exe' -ArgumentList ('/c start "" "' + $target + '"') -WindowStyle Hidden -ErrorAction Stop } catch { return 'failed' }
  }
  if (Test-PageOpen $title 12) { return 'default' }
  return 'silent'
}

function Build-Html($records, [string]$headline, [string]$subline) {
  $css = @'
:root{--bg:#0f1115;--card:#161a22;--line:#252b37;--fg:#e7eaf1;--dim:#8b93a7;--ok:#3ddc97;--bad:#ff7b72;--warn:#f0b429;--btn:#252c3a;--primary:#2f6df6}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:14px/1.55 "Microsoft YaHei",-apple-system,system-ui,sans-serif}
header{padding:16px 18px 10px;border-bottom:1px solid var(--line);position:sticky;top:0;background:rgba(15,17,21,.96);z-index:9}
h1{margin:0;font-size:17px;font-weight:600}
.sub{color:var(--dim);font-size:12px;margin-top:4px}
.wrap{padding:14px;display:grid;grid-template-columns:repeat(auto-fill,minmax(330px,1fr));gap:12px}
.card{background:var(--card);border:1px solid var(--line);border-radius:10px;overflow:hidden;display:flex;flex-direction:column}
.cover{position:relative;aspect-ratio:16/9;background:#0b0d11}
.cover img{width:100%;height:100%;object-fit:cover;display:block}
.dur{position:absolute;right:6px;bottom:6px;background:rgba(0,0,0,.72);color:#fff;font-size:11px;padding:1px 6px;border-radius:4px}
.idx{position:absolute;left:6px;top:6px;background:rgba(0,0,0,.72);color:#fff;font-size:11px;padding:1px 7px;border-radius:4px}
.body{padding:10px 11px 11px;display:flex;flex-direction:column;gap:7px;flex:1}
.t{font-size:14px;font-weight:600;line-height:1.4}
.meta{color:var(--dim);font-size:12px}
.badges{display:flex;flex-wrap:wrap;gap:5px}
.b{font-size:11px;padding:1px 7px;border-radius:20px;border:1px solid var(--line);color:var(--dim)}
.b.ok{color:var(--ok);border-color:rgba(61,220,151,.35)}
.b.bad{color:var(--bad);border-color:rgba(255,123,114,.35)}
.b.warn{color:var(--warn);border-color:rgba(240,180,41,.35)}
.acts{display:flex;flex-wrap:wrap;gap:6px;margin-top:auto;padding-top:4px}
.btn{display:inline-block;font-size:12px;padding:6px 10px;border-radius:7px;border:1px solid var(--line);background:var(--btn);color:var(--fg);text-decoration:none;cursor:pointer}
.btn.primary{background:var(--primary);border-color:var(--primary);color:#fff}
.btn.off{opacity:.42;cursor:not-allowed}
.btn:hover{filter:brightness(1.12)}
details.inline{width:100%}
details.inline summary{list-style:none}
details.inline summary::-webkit-details-marker{display:none}
details.inline video{width:100%;margin-top:8px;border-radius:8px;background:#000}
footer{color:var(--dim);font-size:12px;padding:10px 18px 26px}
'@
  $sb = New-Object System.Text.StringBuilder
  [void]$sb.Append('<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">')
  [void]$sb.Append('<meta name="viewport" content="width=device-width,initial-scale=1">')
  [void]$sb.Append('<title>' + (Html-Esc $headline) + '</title>')
  [void]$sb.Append('<style>' + $css + '</style></head><body>')
  [void]$sb.Append('<header><h1>' + (Html-Esc $headline) + '</h1><div class="sub">' + (Html-Esc $subline) + '</div></header>')
  [void]$sb.Append('<div class="wrap">')
  $i = 0
  foreach ($r in $records) {
    $i++
    $pic = [string]$r.pic
    if ($pic.StartsWith('//')) { $pic = 'https:' + $pic }
    elseif ($pic.StartsWith('http://')) { $pic = 'https://' + $pic.Substring(7) }
    $durText = '-'
    if ([int]$r.duration -gt 0) { $durText = Format-Duration ([int]$r.duration) }
    $metaParts = @()
    if ($r.owner) { $metaParts += [string]$r.owner }
    if ([long]$r.pub -gt 0) { $metaParts += (Format-Date ([long]$r.pub)) }
    if ([int]$r.pages -gt 1) { $metaParts += ('共 ' + [string]$r.pages + ' P · 当前 P' + [string]$r.page) }
    $meta = ($metaParts -join ' · ')

    $badges = ''
    if ($r.playOk) {
      $badges += '<span class="b ok">直链 ' + (Get-QualityName ([int]$r.playQn)) + ' · ' + (Format-Size ([long]$r.playSize)) + '</span>'
    } else {
      $badges += '<span class="b bad">无直链</span>'
    }
    if ($r.shenmaOk) { $badges += '<span class="b ok">神马已收录</span>' }
    else { $badges += '<span class="b warn" title="' + (Html-Esc $r.shenmaMsg) + '">神马未收录</span>' }
    if (-not $r.viewOk) { $badges += '<span class="b bad">' + (Html-Esc $r.viewMsg) + '</span>' }

    [void]$sb.Append('<div class="card"><div class="cover">')
    [void]$sb.Append('<span class="idx">#' + [string]$i + '</span>')
    if ($pic) { [void]$sb.Append('<img referrerpolicy="no-referrer" loading="lazy" src="' + (Html-Esc $pic) + '" alt="">') }
    [void]$sb.Append('<span class="dur">' + $durText + '</span></div><div class="body">')
    [void]$sb.Append('<div class="t">' + (Html-Esc $r.title) + '</div>')
    [void]$sb.Append('<div class="meta">' + (Html-Esc $meta) + '</div>')
    [void]$sb.Append('<div class="badges">' + $badges + '</div>')
    [void]$sb.Append('<div class="acts">')

    if ($r.shenmaOk) {
      [void]$sb.Append('<a class="btn primary" target="_blank" rel="noopener" href="' + (Html-Esc $r.shenmaUrl) + '">神马代理播放</a>')
    } else {
      [void]$sb.Append('<span class="btn off" title="' + (Html-Esc $r.shenmaMsg) + '">神马代理播放</span>')
    }
    if ($r.playOk) {
      [void]$sb.Append('<details class="inline"><summary class="btn">极简直链</summary>')
      [void]$sb.Append('<video controls preload="none" playsinline src="' + (Html-Esc $r.playUrl) + '"></video>')
      [void]$sb.Append('</details>')
      [void]$sb.Append('<a class="btn" target="_blank" rel="noopener" href="' + (Html-Esc $r.playUrl) + '">直链新窗</a>')
    } else {
      [void]$sb.Append('<span class="btn off" title="' + (Html-Esc $r.playMsg) + '">极简直链</span>')
    }
    $clean = 'https://player.bilibili.com/player.html?bvid=' + [string]$r.bvid + '&page=' + [string]$r.page + '&autoplay=1&danmaku=0&high_quality=1'
    [void]$sb.Append('<a class="btn" target="_blank" rel="noopener" href="' + (Html-Esc $clean) + '">纯净播放器</a>')
    [void]$sb.Append('<a class="btn" href="https://www.bilibili.com/video/' + (Html-Esc $r.bvid) + '" target="_blank" rel="noopener">原页</a>')
    [void]$sb.Append('</div></div></div>')
  }
  [void]$sb.Append('</div>')
  [void]$sb.Append('<footer>由 bili-lite 生成 · ' + (Get-Date).ToString('yyyy-MM-dd HH:mm:ss') + ' · 直链有效期约 2 小时，过期请重跑本工具</footer>')
  [void]$sb.Append('</body></html>')
  return $sb.ToString()
}

function Save-Html([string]$html) {
  [IO.File]::WriteAllText($HtmlPath, $html, (New-Object System.Text.UTF8Encoding($false)))
  return $HtmlPath
}

function Show-Table($records) {
  Write-Host ''
  Write-Host ' 序号  时长    直链        神马   标题' -ForegroundColor DarkCyan
  $i = 0
  foreach ($r in $records) {
    $i++
    $dur = '-'
    if ([int]$r.duration -gt 0) { $dur = Format-Duration ([int]$r.duration) }
    $direct = '无'
    if ($r.playOk) { $direct = (Get-QualityName ([int]$r.playQn)) }
    $sm = '未收录'
    if ($r.shenmaOk) { $sm = '可用' }
    $ttl = [string]$r.title
    if (-not $r.viewOk) {
      if ($r.viewMsg) { $ttl = ('[' + [string]$r.viewMsg + ']') } else { $ttl = '[不可用]' }
    }
    $line = (' {0,3}  {1,-6}  {2,-8}  {3,-4}  {4}' -f $i, $dur, $direct, $sm, (Trim-Text $ttl 34))
    if ($r.viewOk) { Write-Host $line } else { Write-Host $line -ForegroundColor DarkYellow }
  }
  Write-Host ''
}

if ($SelfTest) {
  Write-Log '=== bili-lite 自检 ===' 'Cyan'
  $md5ok = (Get-Md5Hex 'https://www.bilibili.com/video/BV1YPgh6TEWH') -eq '873c1c14c7d7a740f3ae04e83cef3ab8'
  if ($md5ok) { Write-Log ' [1] 神马 id 推导 md5            PASS' 'Green' } else { Write-Log ' [1] 神马 id 推导 md5            FAIL' 'Red' }
  $mixin = ''
  try { $mixin = Get-WbiMixin } catch { }
  $mixok = ($mixin.Length -eq 32)
  if ($mixok) { Write-Log (' [2] WBI mixin(32)               PASS  ' + $mixin) 'Green' } else { Write-Log ' [2] WBI mixin(32)               FAIL' 'Red' }
  $view = $null
  try { $view = Invoke-Bili ('/x/web-interface/view?bvid=BV1YPgh6TEWH') } catch { }
  $vok = ($view -and $view.code -eq 0)
  if ($vok) { Write-Log (' [3] view 无登录可用             PASS  ' + [string]$view.data.title) 'Green' } else { Write-Log ' [3] view 无登录可用             FAIL' 'Red' }
  $sm = $null
  try { $sm = Test-Shenma 'BV1YPgh6TEWH' } catch { }
  $sok = ($sm -and $sm.ok)
  if ($sok) { Write-Log ' [4] 神马中间页含目标 BV         PASS' 'Green' } else { Write-Log (' [4] 神马中间页含目标 BV         FAIL  ' + [string]$sm.msg) 'Red' }
  $p = $null
  if ($vok) { $p = Test-Video 'BV1YPgh6TEWH' 16 1 }
  $pok = ($p -and $p.playOk)
  if ($pok) { Write-Log (' [5] 极简直链 durl mp4           PASS  ' + (Get-QualityName ([int]$p.playQn)) + ' ' + (Format-Size ([long]$p.playSize))) 'Green' } else { Write-Log ' [5] 极简直链 durl mp4           FAIL' 'Red' }
  Write-Host ''
  if ($md5ok -and $mixok -and $vok -and $sok -and $pok) { Write-Log ' 全部通过。' 'Green'; exit 0 } else { Write-Log ' 存在失败项，请检查网络或接口变更。' 'Red'; exit 1 }
}

Write-Log '=== B站低网速播放工具 (bili-lite) ===' 'Cyan'
if ($Quality -gt 16) { Write-Bad '注意: 无登录状态下单文件直链只到 360P，-Quality 32/64 会被服务端降回 360P（480P 以上只有 DASH 分片，弱网更卡）' }

$mode = ''
$keyword = ''
$authorFilter = ''
if ($Bv) { $mode = 'bv'; $Bv = $Bv.Trim() }
elseif ($Up) { $mode = 'up' }
elseif ($Query) { $mode = 'kw'; $keyword = $Query.Trim() }
else {
  Write-Host ''
  Write-Host ' 支持: UP 主名字（如 子文又饿了） / 搜索关键词 / BV 号' -ForegroundColor DarkGray
  $line = Read-Host ' 请输入'
  if ([string]::IsNullOrWhiteSpace($line)) { Write-Bad '没有输入，退出。'; exit 0 }
  $line = $line.Trim()
  if ($line -match 'BV[0-9A-Za-z]{10}') { $mode = 'bv'; $Bv = $Matches[0] }
  else {
    $u = $null
    try { $u = Find-UpUser $line } catch { }
    if ($u -and [string]$u.uname -eq $line) { $mode = 'up'; $Up = $line }
    else { $mode = 'kw'; $keyword = $line }
  }
}

if ($mode -eq 'bv') {
  Write-Step ('BV 直达: ' + $Bv)
  $rec = Test-Video $Bv $Quality $Part
  $records = @($rec)
  $headline = 'BV 单条校验 · ' + $Bv
  $subline = '直链 ' + $(if ($rec.playOk) { '可用' } else { '不可用' }) + ' · 神马 ' + $(if ($rec.shenmaOk) { '可用' } else { '不可用' })
}
elseif ($mode -eq 'up') {
  Write-Step ('解析 UP 主: ' + $Up)
  $u = Find-UpUser $Up
  if (-not $u) { Write-Bad ('找不到 UP 主: ' + $Up); exit 1 }
  $authorFilter = [string]$u.uname
  Write-Log (' 命中 UP: ' + $authorFilter + '  mid=' + [string]$u.mid + '  粉丝=' + [string]$u.fans) 'DarkCyan'
  if ($authorFilter -ne $Up) { Write-Bad ('输入与精确匹配不同，已按「' + $authorFilter + '」检索') }
  Write-Step ('按发布时序拉取最近 ' + [string]$Limit + ' 条视频')
  $items = Search-Videos $authorFilter 'pubdate' $Limit $authorFilter
  if ($items.Count -eq 0) { Write-Bad '没搜到该 UP 主的视频（可能名称含特殊字符或搜索受限）'; exit 1 }
  $records = @()
  $k = 0
  foreach ($it in $items) {
    $k++
    Write-Host ('   · 校验 ' + [string]$k + '/' + [string]$items.Count + '  ' + (Trim-Text ([string]$it.title) 30)) -ForegroundColor DarkGray
    $records += Test-Video ([string]$it.bvid) $Quality $Part
    Start-Sleep -Milliseconds (Get-Random -Minimum 120 -Maximum 240)
  }
  $headline = 'UP 主 · ' + $authorFilter
  $subline = '最近 ' + [string]$records.Count + ' 条 · 直链 ' + (Get-QualityName $Quality) + ' · ' + (Get-Date).ToString('HH:mm:ss')
}
else {
  Write-Step ('关键词搜索: ' + $keyword)
  $items = Search-Videos $keyword $Sort $Limit $null
  if ($items.Count -eq 0) { Write-Bad '没有搜索结果'; exit 1 }
  $records = @()
  $k = 0
  foreach ($it in $items) {
    $k++
    Write-Host ('   · 校验 ' + [string]$k + '/' + [string]$items.Count + '  ' + (Trim-Text ([string]$it.title) 30)) -ForegroundColor DarkGray
    $records += Test-Video ([string]$it.bvid) $Quality $Part
    Start-Sleep -Milliseconds (Get-Random -Minimum 120 -Maximum 240)
  }
  $headline = '搜索 · ' + $keyword
  $subline = [string]$records.Count + ' 条 · 排序 ' + $Sort + ' · 直链 ' + (Get-QualityName $Quality) + ' · ' + (Get-Date).ToString('HH:mm:ss')
}

$records = @($records)
Show-Table $records

$html = Build-Html $records $headline $subline
$path = Save-Html $html
Write-Log (' 卡片页已生成: ' + $path) 'Green'
Write-Log ('   神马可用 ' + [string](@($records | Where-Object { $_.shenmaOk }).Count) + ' 条 / 直链可用 ' + [string](@($records | Where-Object { $_.playOk }).Count) + ' 条 / 共 ' + [string]$records.Count + ' 条') 'DarkGray'

if ($Download) {
  $t = @($records | Where-Object { $_.playOk })
  if ($t.Count -eq 0) { Write-Bad '没有可下载的直链' }
  else {
    $first = $t[0]
    $dest = Join-Path $OutDir ([string]$first.bvid + '_' + (Get-QualityName ([int]$first.playQn)) + '.mp4')
    Write-Step ('开始下载: ' + $dest)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    try {
      Invoke-WebRequest -Uri ([string]$first.playUrl) -Headers @{ 'User-Agent' = $script:UA; 'Referer' = 'https://www.bilibili.com/' } -OutFile $dest -UseBasicParsing -TimeoutSec 600
      $sw.Stop()
      $fi = Get-Item -LiteralPath $dest
      Write-Log (' 下载完成: ' + (Format-Size ([long]$fi.Length)) + '  用时 ' + [string][math]::Round($sw.Elapsed.TotalSeconds, 1) + ' 秒') 'Green'
    } catch {
      Write-Bad ('下载失败: ' + $_.Exception.Message)
    }
  }
}

if (-not $NoOpen) {
  # 夸克对已打开的同一个文件只会聚焦旧标签，这里每次用一份带时间戳的副本，保证弹新窗口
  $openPath = $path
  try {
    $copy = Join-Path $OutDir ('open-' + (Get-Date).ToString('HHmmss') + '.html')
    Copy-Item -LiteralPath $path -Destination $copy -Force
    $openPath = $copy
    @(Get-ChildItem -LiteralPath $OutDir -Filter 'open-*.html' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -Skip 6) | Remove-Item -Force -ErrorAction SilentlyContinue
  } catch { }
  $how = Open-Target $openPath $headline
  if ($how -eq 'default') { Write-Log ' 已用系统默认浏览器打开卡片页' 'Cyan' }
  elseif ($how -eq 'silent') { Write-Log ' 已交给默认浏览器打开；没看到窗口就按 Alt+Tab 切换，或双击 out\preview.html' 'Cyan' }
  else { Write-Log (' 自动打开失败，请手动打开: ' + $path) 'Yellow' }
}
