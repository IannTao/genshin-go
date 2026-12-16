<#
.SYNOPSIS
    Genshin-Go Windows 验收门禁。

.DESCRIPTION
    默认执行全量检查，顺序固定为：check-static.ps1（格式、零宽字符、架构分层、
    UI 规范、数据目录隔离、文档链接）、Rust Clippy、Rust 单元测试、脚本离线测试、
    NSH 根项目 nsh check / nsh test、NSH 隔离夹具 nsh check / nsh test。
    全量只在合并前跑一次。

    -Fast 是开发中的默认快检：只跑 Rust Clippy 与 cargo test --lib，跳过
    check-static.ps1、脚本离线测试与全部 NSH 阶段；启动时会打印被跳过的阶段。
    -Fast 与 -OnlyNsh 互斥。

.PARAMETER OnlyNsh
    只跑 NSH 根项目与隔离夹具的检查及测试，跳过 Rust 与脚本阶段。

.PARAMETER Fast
    只跑 cargo clippy --locked --workspace --all-targets -- -D warnings 与
    cargo test --locked --lib，用于开发自测；不覆盖 NSH 与静态门禁。

.PARAMETER Filter
    传透给根项目 nsh test 的 --filter；-Fast 下 nsh test 被跳过，因此不能与 -Fast 同用。
#>
#requires -Version 7.2
param(
    [switch]$OnlyNsh,
    [switch]$Fast,
    [string]$Filter
)

$ErrorActionPreference = 'Stop'

if ($Fast -and $OnlyNsh) {
    throw '参数 -Fast 与 -OnlyNsh 互斥：-Fast 跳过全部 NSH 阶段，-OnlyNsh 只跑 NSH 阶段；请只保留其中一个'
}
if ($Fast -and -not [string]::IsNullOrWhiteSpace($Filter)) {
    throw '参数 -Fast 与 -Filter 不能同用：-Filter 只作用于根项目 nsh test，而 -Fast 会跳过 nsh test'
}

# Keep Chinese check output and `gh` JSON readable in Windows terminals.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$tempRoot = [IO.Path]::TrimEndingDirectorySeparator((Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName)
$testData = Join-Path $tempRoot ('genshin-go-check-' + [guid]::NewGuid())
$previousDataDir = $env:GENSHIN_GO_DATA_DIR
$previousPluginCatalog = $env:GENSHIN_GO_PLUGIN_CATALOG
$previousGameData = $env:GENSHIN_GO_GAME_DATA
$previousEncyclopedia = $env:GENSHIN_GO_ENCYCLOPEDIA
$previousEncyclopediaUrl = $env:GENSHIN_GO_ENCYCLOPEDIA_URL
$previousEncyclopediaAutoRefresh = $env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH
$previousImageCacheOrigin = $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN
$previousCaptureFixture = $env:GENSHIN_GO_CAPTURE_FIXTURE
$previousAppUpdateAutoCheck = $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK
$previousAppUpdateUrl = $env:GENSHIN_GO_APP_UPDATE_URL
$previousAppUpdateApply = $env:GENSHIN_GO_APP_UPDATE_APPLY
$pluginCatalog = Join-Path $PSScriptRoot '..' 'tests' 'data' 'plugin-catalog.json'
if (-not (Test-Path -LiteralPath $pluginCatalog -PathType Leaf)) {
    throw "未找到插件仓库测试目录：$pluginCatalog"
}
$gameData = Join-Path $PSScriptRoot '..' 'assets' 'game-data-v2.json'
if (-not (Test-Path -LiteralPath $gameData -PathType Leaf)) {
    throw "未找到游戏数据表：$gameData"
}
$encyclopedia = Join-Path $PSScriptRoot '..' 'assets' 'encyclopedia-v3.json'
if (-not (Test-Path -LiteralPath $encyclopedia -PathType Leaf)) {
    throw "未找到游戏资料包：$encyclopedia"
}
$captureFixture = Join-Path $PSScriptRoot '..' 'crates' 'core' 'src' 'capture' 'testdata' 'login_handshake.json'
if (-not (Test-Path -LiteralPath $captureFixture -PathType Leaf)) {
    throw "未找到内置抓包夹具：$captureFixture"
}

if ($Fast) {
    Write-Host '快速检查模式（-Fast）：只运行 Rust Clippy 与 cargo test --lib'
    Write-Host '已跳过：check-static.ps1（格式/零宽字符/架构分层/UI 规范/隔离/版本与文档链接）、资料包与脚本离线测试、NSH 根项目 nsh check / nsh test、NSH 隔离夹具'
    Write-Host '本模式不覆盖 NSH 与静态门禁；全量请在合并前跑 ./scripts/check-windows.ps1'
}

function New-LoopbackFixtureBodies([string]$encyclopediaPath, [string]$appId, [string]$currentVersion) {
    $utf8 = [Text.UTF8Encoding]::new($false)
    $raw = [IO.File]::ReadAllText($encyclopediaPath, [Text.Encoding]::UTF8)
    $markerIndex = $raw.LastIndexOf(',"checksum":"')
    if ($markerIndex -lt 0) {
        throw "游戏资料包缺少校验字段：$encyclopediaPath"
    }
    $prefix = [regex]::new('"gameVersion":"[^"]*"').Replace($raw.Substring(0, $markerIndex), '"gameVersion":"7.3"', 1)
    if (-not $prefix.Contains('"gameVersion":"7.3"')) {
        throw "游戏资料包缺少 gameVersion 字段：$encyclopediaPath"
    }
    $payloadBytes = $utf8.GetBytes($prefix + '}')
    $checksum = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($payloadBytes)).ToLowerInvariant()
    $validEncyclopedia = $utf8.GetBytes($prefix + ',"checksum":"' + $checksum + '"}')
    $corruptEncyclopedia = $utf8.GetBytes('{"format":"broken"}')

    $versionParts = [regex]::Match($currentVersion, '^(\d+)\.(\d+)\.(\d+)(?:-.*)?$')
    if (-not $versionParts.Success) {
        throw "nsh.json version 不是可用的 semver：$currentVersion"
    }
    $nextVersion = '{0}.{1}.{2}' -f $versionParts.Groups[1].Value, $versionParts.Groups[2].Value, ([int]$versionParts.Groups[3].Value + 1)
    $asset = $utf8.GetBytes("Genshin-Go loopback fixture update archive`n")
    $assetHash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($asset)).ToLowerInvariant()
    $validManifest = ([ordered]@{
        schema = 1
        id = $appId
        version = $nextVersion
        channel = 'stable'
        notes = '离线夹具更新说明'
        assets = @{ 'windows-x86_64' = @{ url = 'asset.zip'; sha256 = $assetHash; size = $asset.Length } }
    } | ConvertTo-Json -Depth 6 -Compress)
    $upToDateManifest = ([ordered]@{
        schema = 1
        id = $appId
        version = $currentVersion
        channel = 'stable'
        notes = '当前已是最新版本'
        assets = @{ 'windows-x86_64' = @{ url = 'asset.zip'; sha256 = $assetHash; size = $asset.Length } }
    } | ConvertTo-Json -Depth 6 -Compress)
    [pscustomobject]@{
        Encyclopedia = [byte[][]]@($validEncyclopedia, $corruptEncyclopedia, $null)
        Updates = [byte[][]]@($utf8.GetBytes($validManifest), $utf8.GetBytes('{"schema":1,"broken":"#'), $null, $utf8.GetBytes($upToDateManifest))
        Asset = $asset
    }
}

if (-not ('GenshinGoLoopbackFixture' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Threading;

public sealed class GenshinGoLoopbackFixture : IDisposable
{
    private readonly TcpListener listener;
    private readonly Thread thread;
    private volatile bool running = true;
    private readonly byte[][] encyclopedia;
    private readonly byte[][] updates;
    private readonly byte[] asset;
    private int encyclopediaIndex;
    private int updateIndex;
    private readonly object gate = new object();

    public string BaseUrl { get; private set; }

    public GenshinGoLoopbackFixture(byte[][] encyclopedia, byte[][] updates, byte[] asset)
    {
        this.encyclopedia = encyclopedia;
        this.updates = updates;
        this.asset = asset;
        this.listener = new TcpListener(IPAddress.Loopback, 0);
        this.listener.Start();
        int port = ((IPEndPoint)this.listener.LocalEndpoint).Port;
        this.BaseUrl = "http://127.0.0.1:" + port;
        this.thread = new Thread(this.AcceptLoop);
        this.thread.IsBackground = true;
        this.thread.Start();
    }

    private void AcceptLoop()
    {
        while (running)
        {
            TcpClient client;
            try
            {
                client = listener.AcceptTcpClient();
            }
            catch
            {
                break;
            }
            ThreadPool.QueueUserWorkItem(delegate { Handle(client); });
        }
    }

    private void Handle(TcpClient client)
    {
        try
        {
            client.ReceiveTimeout = 5000;
            using (NetworkStream stream = client.GetStream())
            {
                byte[] buffer = new byte[4096];
                MemoryStream request = new MemoryStream();
                while (request.Length < 8192)
                {
                    int read = stream.Read(buffer, 0, buffer.Length);
                    if (read <= 0)
                    {
                        break;
                    }
                    request.Write(buffer, 0, read);
                    string partial = Encoding.ASCII.GetString(request.ToArray());
                    if (partial.Contains("\r\n\r\n"))
                    {
                        break;
                    }
                }
                string head = Encoding.ASCII.GetString(request.ToArray());
                string[] lines = head.Split(new string[] { "\r\n" }, StringSplitOptions.None);
                if (lines.Length == 0)
                {
                    return;
                }
                string[] first = lines[0].Split(' ');
                if (first.Length < 2)
                {
                    return;
                }
                string path = first[1].Split('?')[0];
                int? rangeStart = null;
                foreach (string line in lines)
                {
                    if (line.StartsWith("Range:", StringComparison.OrdinalIgnoreCase))
                    {
                        string value = line.Substring(6).Trim();
                        if (value.StartsWith("bytes="))
                        {
                            int parsed;
                            string startText = value.Substring(6).Split('-')[0];
                            if (int.TryParse(startText, out parsed))
                            {
                                rangeStart = parsed;
                            }
                        }
                    }
                }
                int status = 200;
                string contentType = "application/json; charset=utf-8";
                string extraHeader = "";
                byte[] body;
                if (path == "/encyclopedia-v3.json")
                {
                    int index;
                    lock (gate)
                    {
                        index = encyclopediaIndex++;
                    }
                    if (index >= encyclopedia.Length)
                    {
                        index = encyclopedia.Length - 1;
                    }
                    byte[] item = encyclopedia[index];
                    if (item == null)
                    {
                        status = 504;
                        body = new byte[0];
                    }
                    else
                    {
                        body = item;
                    }
                }
                else if (path == "/latest.json")
                {
                    int index;
                    lock (gate)
                    {
                        index = updateIndex++;
                    }
                    if (index >= updates.Length)
                    {
                        index = updates.Length - 1;
                    }
                    byte[] item = updates[index];
                    if (item == null)
                    {
                        status = 504;
                        body = new byte[0];
                    }
                    else
                    {
                        body = item;
                    }
                }
                else if (path == "/asset.zip")
                {
                    contentType = "application/octet-stream";
                    if (rangeStart.HasValue && rangeStart.Value >= 0 && rangeStart.Value < asset.Length)
                    {
                        int start = rangeStart.Value;
                        status = 206;
                        byte[] slice = new byte[asset.Length - start];
                        Array.Copy(asset, start, slice, 0, slice.Length);
                        body = slice;
                        extraHeader = "Content-Range: bytes " + start + "-" + (asset.Length - 1) + "/" + asset.Length + "\r\n";
                    }
                    else
                    {
                        body = asset;
                    }
                }
                else
                {
                    status = 404;
                    body = new byte[0];
                }
                string reason = status == 200 ? "OK" : status == 206 ? "Partial Content" : status == 504 ? "Gateway Timeout" : "Not Found";
                string header = "HTTP/1.1 " + status + " " + reason + "\r\nContent-Type: " + contentType +
                    "\r\nContent-Length: " + body.Length + "\r\n" + extraHeader + "Connection: close\r\n\r\n";
                byte[] headerBytes = Encoding.ASCII.GetBytes(header);
                stream.Write(headerBytes, 0, headerBytes.Length);
                if (body.Length > 0)
                {
                    stream.Write(body, 0, body.Length);
                }
                stream.Flush();
            }
        }
        catch
        {
        }
        finally
        {
            client.Close();
        }
    }

    public void Dispose()
    {
        running = false;
        try
        {
            listener.Stop();
        }
        catch
        {
        }
        try
        {
            thread.Join(1000);
        }
        catch
        {
        }
    }
}
'@
}

Push-Location (Join-Path $PSScriptRoot '..')
try {
    if (-not $OnlyNsh) {
        if (-not $Fast) {
            & "$PSScriptRoot/check-static.ps1"
        }

        Write-Host 'Rust Clippy 检查'
        cargo clippy --locked --workspace --all-targets -- -D warnings
        if ($LASTEXITCODE -ne 0) { throw "cargo clippy --locked --workspace --all-targets -- -D warnings 失败（退出码 $LASTEXITCODE）" }
        Write-Host 'Rust 单元测试'
        cargo test --locked --lib
        if ($LASTEXITCODE -ne 0) { throw "cargo test --locked --lib 失败（退出码 $LASTEXITCODE）" }
        if (-not $Fast) {
            Write-Host 'Issue 同步脚本离线测试'
            ./docs/specs/test-launcher-ticket-sync.ps1
            Write-Host '通用子任务发布脚本离线测试'
            ./scripts/test-publish-subissues.ps1
            Write-Host '开发隔离启动脚本自测'
            ./scripts/test-dev-launch.ps1
        }
    }

    if ($Fast) {
        Write-Host '快速检查通过：Rust Clippy 与 cargo test --lib；NSH、静态与脚本离线阶段未运行'
        Write-Host '合并前请运行全量 ./scripts/check-windows.ps1'
        return
    }

    if (-not (Get-Command nsh -ErrorAction SilentlyContinue)) {
        throw '未找到 nsh（预期位于 PATH，如 %LOCALAPPDATA%\nsh\bin）；若当前在受限环境运行，请确认外部工具访问权限后重试'
    }

    Write-Host 'NSH 根项目检查及测试'
    nsh check
    if ($LASTEXITCODE -ne 0) { throw "nsh check 失败（退出码 $LASTEXITCODE）" }
    $rootManifest = Get-Content -LiteralPath 'nsh.json' -Raw -Encoding UTF8 | ConvertFrom-Json
    $fixtureBodies = New-LoopbackFixtureBodies $encyclopedia ([string]$rootManifest.id) ([string]$rootManifest.version)
    $fixtureServer = $null
    $createdDirectory = New-Item -ItemType Directory -Path $testData
    try {
        $fixtureServer = [GenshinGoLoopbackFixture]::new($fixtureBodies.Encyclopedia, $fixtureBodies.Updates, $fixtureBodies.Asset)
        $env:GENSHIN_GO_DATA_DIR = $createdDirectory.FullName
        # 预置插件仓库指向本地夹具，保持根组件测试离线且可复现。
        $env:GENSHIN_GO_PLUGIN_CATALOG = [IO.Path]::GetFullPath($pluginCatalog)
        # 游戏数据表使用仓库快照，避免根组件测试访问 GitHub 发布资产。
        $env:GENSHIN_GO_GAME_DATA = [IO.Path]::GetFullPath($gameData)
        # 游戏资料包以内置基线为起点，更新测试通过临时回环 HTTP 夹具按「成功、坏包、超时」驱动。
        Remove-Item Env:GENSHIN_GO_ENCYCLOPEDIA -ErrorAction SilentlyContinue
        $env:GENSHIN_GO_ENCYCLOPEDIA_URL = "$($fixtureServer.BaseUrl)/encyclopedia-v3.json"
        # 根组件测试手动触发检查更新，避免启动时的后台刷新与断言竞争。
        $env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = 'off'
        # 显式禁用图片源，根组件测试默认回退内置 SVG 占位图标，不访问外部 CDN。
        $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = ''
        # 内置抓包经录制夹具回放，不启动真实 pktmon 与提权 helper。
        $env:GENSHIN_GO_CAPTURE_FIXTURE = [IO.Path]::GetFullPath($captureFixture)
        # 应用更新在测试中不自动联网，避免启动后台检查与断言竞争。
        $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = 'off'
        # 回环夹具按「成功、坏包、超时、已是最新」真实返回清单与更新包资产。
        $env:GENSHIN_GO_APP_UPDATE_URL = "$($fixtureServer.BaseUrl)/latest.json"
        # 安装只做校验与模拟，绝不替换测试进程或真实应用文件。
        $env:GENSHIN_GO_APP_UPDATE_APPLY = 'noop'
        if ([string]::IsNullOrWhiteSpace($Filter)) {
            nsh test
            if ($LASTEXITCODE -ne 0) { throw "nsh test 失败（退出码 $LASTEXITCODE）" }
            if (-not (Test-Path -LiteralPath (Join-Path $testData 'launcher.sqlite3') -PathType Leaf)) {
                throw 'NSH 根组件测试未在临时应用数据目录创建数据库'
            }
        } else {
            nsh test App.test.tsx --filter $Filter
            if ($LASTEXITCODE -ne 0) { throw "nsh test 失败（退出码 $LASTEXITCODE）" }
        }
    } finally {
        $env:GENSHIN_GO_DATA_DIR = $previousDataDir
        $env:GENSHIN_GO_PLUGIN_CATALOG = $previousPluginCatalog
        $env:GENSHIN_GO_GAME_DATA = $previousGameData
        $env:GENSHIN_GO_ENCYCLOPEDIA = $previousEncyclopedia
        $env:GENSHIN_GO_ENCYCLOPEDIA_URL = $previousEncyclopediaUrl
        $env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = $previousEncyclopediaAutoRefresh
        $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = $previousImageCacheOrigin
        $env:GENSHIN_GO_CAPTURE_FIXTURE = $previousCaptureFixture
        $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = $previousAppUpdateAutoCheck
        $env:GENSHIN_GO_APP_UPDATE_URL = $previousAppUpdateUrl
        $env:GENSHIN_GO_APP_UPDATE_APPLY = $previousAppUpdateApply
        if ($null -ne $fixtureServer) {
            $fixtureServer.Dispose()
        }
        $resolvedTestData = Get-Item -LiteralPath $createdDirectory.FullName -Force
        if (-not $resolvedTestData.PSIsContainer -or
            $resolvedTestData.FullName -ne $testData -or
            $resolvedTestData.Parent.FullName -ne $tempRoot -or
            ($resolvedTestData.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "无法确认测试数据位于临时目录下：$testData"
        }
        Remove-Item -LiteralPath $resolvedTestData.FullName -Recurse -Force
    }

    if ([string]::IsNullOrWhiteSpace($Filter)) {
        $previousFixtureGameData = $env:GENSHIN_GO_GAME_DATA
        $previousFixtureEncyclopedia = $env:GENSHIN_GO_ENCYCLOPEDIA
        $previousFixtureImageCacheOrigin = $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN
        $previousFixtureAppUpdateAutoCheck = $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK
        Push-Location tests/.fixture
        try {
            Write-Host 'NSH 隔离夹具检查及测试'
            # 隔离夹具同样走内置抓包解码，指向仓库数据表快照以免联网。
            $env:GENSHIN_GO_GAME_DATA = [IO.Path]::GetFullPath($gameData)
            $env:GENSHIN_GO_ENCYCLOPEDIA = [IO.Path]::GetFullPath($encyclopedia)
            $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = ''
            $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = 'off'
            nsh check
            if ($LASTEXITCODE -ne 0) { throw "nsh check 失败（退出码 $LASTEXITCODE）" }
            nsh test
            if ($LASTEXITCODE -ne 0) { throw "nsh test 失败（退出码 $LASTEXITCODE）" }
        } finally {
            $env:GENSHIN_GO_GAME_DATA = $previousFixtureGameData
            $env:GENSHIN_GO_ENCYCLOPEDIA = $previousFixtureEncyclopedia
            $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = $previousFixtureImageCacheOrigin
            $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = $previousFixtureAppUpdateAutoCheck
            Pop-Location
        }
    }
} finally {
    Pop-Location
}
