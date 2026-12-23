<#
.SYNOPSIS
    Genshin-Go Windows 验收门禁。

.DESCRIPTION
    默认执行全量检查，顺序固定为：check-static.ps1（格式、零宽字符、架构分层、
    UI 规范、玩家文案反注释性/反实现泄露、数据目录隔离、文档链接）、Rust Clippy、
    Rust 单元测试、脚本离线测试、NSH 根项目 nsh check / nsh test、NSH 隔离夹具 nsh check / nsh test。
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
    带 -Filter 时只运行根项目 nsh test 且跳过隔离夹具，不启用 -ParallelNsh 并行。

.PARAMETER ParallelNsh
    可选并行开关（默认仍串行）：未传 -Filter 时，用两个独立子进程同时运行
    「NSH 根项目 nsh check / nsh test」与「NSH 隔离夹具 nsh check / nsh test」。
    两段各自使用独立工作目录、环境变量、临时隔离 APPDATA（NSH 宿主日志/
    数据）与独立日志文件，结束后统一回放日志、判定退出码并汇总失败信息，
    同时清理子进程、临时目录和回环 HTTP 夹具服务。-Fast 跳过全部 NSH 阶段，
    因此不适用 -ParallelNsh；带 -Filter 时只跑根项目，同样不并行。

.PARAMETER NshWorker
    内部参数：仅由 -ParallelNsh 启动的子进程传入（Root 或 Fixture），
    用于执行单个 NSH 阶段；普通调用请不要使用。
#>
#requires -Version 7.2
param(
    [switch]$OnlyNsh,
    [switch]$Fast,
    [string]$Filter,
    [switch]$ParallelNsh,
    [string]$NshWorker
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

# 内部工作进程入口：由 -ParallelNsh 以独立 cwd/env 启动，只运行对应 NSH 阶段。
if (-not [string]::IsNullOrWhiteSpace($NshWorker)) {
    switch ($NshWorker) {
        'Root' {
            nsh check
            if ($LASTEXITCODE -ne 0) {
                Write-Host "nsh check 失败（退出码 $LASTEXITCODE）"
                exit $LASTEXITCODE
            }
            nsh test
            if ($LASTEXITCODE -ne 0) {
                Write-Host "nsh test 失败（退出码 $LASTEXITCODE）"
                exit $LASTEXITCODE
            }
            exit 0
        }
        'Fixture' {
            nsh check
            if ($LASTEXITCODE -ne 0) {
                Write-Host "nsh check 失败（退出码 $LASTEXITCODE）"
                exit $LASTEXITCODE
            }
            nsh test
            if ($LASTEXITCODE -ne 0) {
                Write-Host "nsh test 失败（退出码 $LASTEXITCODE）"
                exit $LASTEXITCODE
            }
            exit 0
        }
        default {
            throw "未知的 NshWorker 值：$NshWorker"
        }
    }
}

$tempRoot = [IO.Path]::TrimEndingDirectorySeparator((Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName)
$testData = Join-Path $tempRoot ('genshin-go-check-' + [guid]::NewGuid())
$previousAppData = $env:APPDATA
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
$previousWishCacheFile = $env:GENSHIN_GO_WISH_CACHE_FILE
$previousWishApiUrl = $env:GENSHIN_GO_WISH_API_URL
$pluginCatalog = Join-Path $PSScriptRoot '..' 'tests' 'data' 'plugin-catalog.json'
if (-not (Test-Path -LiteralPath $pluginCatalog -PathType Leaf)) {
    throw "未找到插件仓库测试目录：$pluginCatalog"
}
$wishCacheFile = Join-Path $PSScriptRoot '..' 'tests' 'data' 'wish-cache' 'data_2'
if (-not (Test-Path -LiteralPath $wishCacheFile -PathType Leaf)) {
    throw "未找到祈愿缓存测试夹具：$wishCacheFile"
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
    Write-Host '已跳过：check-static.ps1（格式/零宽字符/架构分层/UI 规范/玩家文案/隔离/版本与文档链接）、资料包与脚本离线测试、NSH 根项目 nsh check / nsh test、NSH 隔离夹具'
    if ($ParallelNsh) {
        Write-Host '参数 -ParallelNsh 在 -Fast 下不生效：-Fast 跳过全部 NSH 阶段'
    }
    Write-Host '本模式不覆盖 NSH 与静态门禁；全量请在合并前跑 ./scripts/check-windows.ps1'
}

function New-LoopbackFixtureBodies([string]$encyclopediaPath, [string]$appId, [string]$currentVersion) {
    $utf8 = [Text.UTF8Encoding]::new($false)
    $raw = [IO.File]::ReadAllText($encyclopediaPath, [Text.Encoding]::UTF8)
    $markerIndex = $raw.LastIndexOf(',"checksum":"')
    if ($markerIndex -lt 0) {
        throw "游戏资料包缺少校验字段：$encyclopediaPath"
    }
    # 固定合成版本号，避免内置资料包随上游同步升级后夹具更新变成同版本或降级。
    $fixtureVersion = '9.9-fixture'
    $prefix = [regex]::new('"gameVersion":"[^"]*"').Replace($raw.Substring(0, $markerIndex), '"gameVersion":"' + $fixtureVersion + '"', 1)
    if (-not $prefix.Contains('"gameVersion":"' + $fixtureVersion + '"')) {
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
    $betaVersion = '0.0.1-beta.20261201.1'
    $betaManifest = ([ordered]@{
        schema = 1
        id = $appId
        version = $betaVersion
        channel = 'beta'
        notes = '离线夹具旧体验版说明'
        assets = @{ 'windows-x86_64' = @{ url = 'asset.zip'; sha256 = $assetHash; size = $asset.Length } }
    } | ConvertTo-Json -Depth 6 -Compress)
    [pscustomobject]@{
        Encyclopedia = [byte[][]]@($validEncyclopedia, $corruptEncyclopedia, $null)
        Updates = [byte[][]]@($utf8.GetBytes($validManifest), $utf8.GetBytes('{"schema":1,"broken":"#'), $null, $utf8.GetBytes($upToDateManifest))
        Beta = [byte[]]$utf8.GetBytes($betaManifest)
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
    private readonly byte[] betaManifest;
    private readonly byte[] asset;
    private int encyclopediaIndex;
    private int updateIndex;
    private readonly object gate = new object();

    public string BaseUrl { get; private set; }

    public GenshinGoLoopbackFixture(byte[][] encyclopedia, byte[][] updates, byte[] asset, byte[] betaManifest)
    {
        this.encyclopedia = encyclopedia;
        this.updates = updates;
        this.asset = asset;
        this.betaManifest = betaManifest;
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
                string target = first[1];
                string path = target.Split('?')[0];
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
                    if (target.IndexOf("channel=beta", StringComparison.Ordinal) >= 0)
                    {
                        body = betaManifest;
                    }
                    else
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
                }
                else if (path == "/gacha_info/api/getGachaLog")
                {
                    string gachaType = "";
                    int queryIndex = target.IndexOf('?');
                    if (queryIndex >= 0)
                    {
                        foreach (string pair in target.Substring(queryIndex + 1).Split('&'))
                        {
                            if (pair.StartsWith("gacha_type=", StringComparison.Ordinal))
                            {
                                gachaType = pair.Substring("gacha_type=".Length);
                                break;
                            }
                        }
                    }
                    string json;
                    if (gachaType == "301")
                    {
                        Thread.Sleep(250);
                        json = "{\"retcode\":0,\"message\":\"OK\",\"data\":{\"uid\":\"123450888\",\"page\":\"1\",\"size\":\"20\",\"total\":\"2\",\"list\":[" +
                            "{\"uid\":\"123450888\",\"gacha_type\":\"301\",\"item_id\":\"\",\"count\":\"1\",\"time\":\"2025-10-05 12:00:00\",\"name\":\"神里绫华\",\"lang\":\"zh-cn\",\"item_type\":\"角色\",\"rank_type\":\"5\",\"id\":\"1700000000000000002\"}," +
                            "{\"uid\":\"123450888\",\"gacha_type\":\"301\",\"item_id\":\"\",\"count\":\"1\",\"time\":\"2025-10-05 11:59:00\",\"name\":\"刻晴\",\"lang\":\"zh-cn\",\"item_type\":\"角色\",\"rank_type\":\"5\",\"id\":\"1700000000000000001\"}" +
                            "]}}";
                    }
                    else
                    {
                        json = "{\"retcode\":0,\"message\":\"OK\",\"data\":{\"uid\":\"123450888\",\"page\":\"1\",\"size\":\"20\",\"total\":\"0\",\"list\":[]}}";
                    }
                    body = Encoding.UTF8.GetBytes(json);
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

function New-CheckTempDirectory([string]$Prefix) {
    $path = Join-Path $tempRoot ($Prefix + [guid]::NewGuid().ToString('N'))
    $created = New-Item -ItemType Directory -Path $path
    return $created.FullName
}

function Remove-CheckTempDirectory([string]$Path) {
    if ([string]::IsNullOrWhiteSpace($Path)) { return }
    if (-not (Test-Path -LiteralPath $Path)) { return }
    $resolved = Get-Item -LiteralPath $Path -Force
    if (-not $resolved.PSIsContainer -or
        $resolved.FullName -ne $Path -or
        $resolved.Parent.FullName -ne $tempRoot -or
        ($resolved.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "无法确认临时目录位于临时目录下：$Path"
    }
    Remove-Item -LiteralPath $resolved.FullName -Recurse -Force
}

function Start-IsolatedNshWorker {
    param(
        [string]$Name,
        [string]$Segment,
        [string]$WorkingDirectory,
        [System.Collections.IDictionary]$Environment,
        [string[]]$RemoveEnvironment,
        [string]$LogDirectory
    )
    $pwshell = [Environment]::ProcessPath
    if ([string]::IsNullOrWhiteSpace($pwshell)) {
        $pwshell = Join-Path $PSHOME 'pwsh.exe'
    }
    $psi = [Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $pwshell
    $psi.WorkingDirectory = $WorkingDirectory
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    foreach ($argument in @('-NoLogo', '-NoProfile', '-NonInteractive', '-File', $PSCommandPath, '-NshWorker', $Segment)) {
        $psi.ArgumentList.Add($argument)
    }
    foreach ($key in $RemoveEnvironment) {
        [void]$psi.Environment.Remove($key)
    }
    foreach ($entry in $Environment.GetEnumerator()) {
        $psi.Environment[[string]$entry.Key] = [string]$entry.Value
    }
    $outPath = Join-Path $LogDirectory "$Name.stdout.log"
    $errPath = Join-Path $LogDirectory "$Name.stderr.log"
    $outStream = [IO.File]::Create($outPath)
    $errStream = [IO.File]::Create($errPath)
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $psi
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try {
        [void]$process.Start()
    } catch {
        $clock.Stop()
        $outStream.Dispose()
        $errStream.Dispose()
        throw "无法启动 NSH $Name 子进程：$($_.Exception.Message)"
    }
    [pscustomobject]@{
        Name = $Name
        Process = $process
        OutTask = $process.StandardOutput.BaseStream.CopyToAsync($outStream)
        ErrTask = $process.StandardError.BaseStream.CopyToAsync($errStream)
        OutStream = $outStream
        ErrStream = $errStream
        OutPath = $outPath
        ErrPath = $errPath
        Clock = $clock
        ExitCode = $null
        Duration = $null
        Completed = $false
    }
}

function Write-IsolatedNshWorkerLogs([string]$Title, $Worker) {
    if ($null -eq $Worker) { return }
    $encoding = [Text.UTF8Encoding]::new($false)
    foreach ($stream in @(
            @{ Label = 'stdout'; Path = $Worker.OutPath },
            @{ Label = 'stderr'; Path = $Worker.ErrPath })) {
        Write-Host ''
        Write-Host "===== $Title 日志（$($stream.Label)） ====="
        if (Test-Path -LiteralPath $stream.Path -PathType Leaf) {
            $text = [IO.File]::ReadAllText($stream.Path, $encoding)
            if ($text.Length -gt 0) {
                if ($text.EndsWith("`n")) {
                    Write-Host -NoNewline $text
                } else {
                    Write-Host $text
                }
            }
        }
    }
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
            Write-Host '静态门禁玩家文案规则离线自测'
            ./scripts/check-static.ps1 -SelfTest
            if ($LASTEXITCODE -ne 0) { throw "静态门禁玩家文案规则离线自测失败（退出码 $LASTEXITCODE）" }
            Write-Host 'Issue 同步脚本离线测试'
            ./docs/specs/test-launcher-ticket-sync.ps1
            Write-Host '通用子任务发布脚本离线测试'
            ./scripts/test-publish-subissues.ps1
            Write-Host '开发隔离启动脚本自测'
            ./scripts/test-dev-launch.ps1
            Write-Host '每日游戏数据更新脚本离线自测'
            ./scripts/update-game-data.ps1 -SelfTest
            Write-Host '体验版版本解析与发布判定离线自测'
            ./scripts/resolve-app-beta-version.ps1 -SelfTest
            if ($LASTEXITCODE -ne 0) { throw "体验版版本解析与发布判定离线自测失败（退出码 $LASTEXITCODE）" }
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

    $useParallelNsh = $ParallelNsh -and [string]::IsNullOrWhiteSpace($Filter)
    if ($ParallelNsh -and -not $useParallelNsh) {
        Write-Host '参数 -ParallelNsh 与 -Filter 同用：带 -Filter 时只运行根项目并跳过隔离夹具，因此不并行，按串行执行'
    }

    if ($useParallelNsh) {
        $parallelFailure = $null
        $parallelWorkers = [Collections.Generic.List[object]]::new()
        $parallelLogDir = $null
        $parallelRootDataDir = $null
        $parallelRootRoamingDir = $null
        $parallelFixtureRoamingDir = $null
        $parallelFixtureDataDir = $null
        $parallelFixtureServer = $null
        $rootWorker = $null
        $fixtureWorker = $null
        try {
            $rootManifest = Get-Content -LiteralPath 'nsh.json' -Raw -Encoding UTF8 | ConvertFrom-Json
            $fixtureBodies = New-LoopbackFixtureBodies $encyclopedia ([string]$rootManifest.id) ([string]$rootManifest.version)
            $parallelRootDataDir = New-CheckTempDirectory 'genshin-go-check-'
            $parallelRootRoamingDir = New-CheckTempDirectory 'genshin-go-check-appdata-root-'
            $parallelFixtureRoamingDir = New-CheckTempDirectory 'genshin-go-check-appdata-fixture-'
            $parallelFixtureDataDir = New-CheckTempDirectory 'genshin-go-check-fixture-data-'
            $parallelLogDir = New-CheckTempDirectory 'genshin-go-check-logs-'
            $parallelFixtureServer = [GenshinGoLoopbackFixture]::new($fixtureBodies.Encyclopedia, $fixtureBodies.Updates, $fixtureBodies.Asset, $fixtureBodies.Beta)
            $repositoryRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
            $rootEnvironment = [ordered]@{
                APPDATA = $parallelRootRoamingDir
                GENSHIN_GO_DATA_DIR = $parallelRootDataDir
                GENSHIN_GO_PLUGIN_CATALOG = [IO.Path]::GetFullPath($pluginCatalog)
                GENSHIN_GO_GAME_DATA = [IO.Path]::GetFullPath($gameData)
                GENSHIN_GO_ENCYCLOPEDIA_URL = "$($parallelFixtureServer.BaseUrl)/encyclopedia-v3.json"
                GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = 'off'
                GENSHIN_GO_IMAGE_CACHE_ORIGIN = ''
                GENSHIN_GO_CAPTURE_FIXTURE = [IO.Path]::GetFullPath($captureFixture)
                GENSHIN_GO_APP_UPDATE_AUTO_CHECK = 'off'
                GENSHIN_GO_APP_UPDATE_URL = "$($parallelFixtureServer.BaseUrl)/latest.json"
                GENSHIN_GO_APP_UPDATE_APPLY = 'noop'
                GENSHIN_GO_WISH_CACHE_FILE = [IO.Path]::GetFullPath($wishCacheFile)
                GENSHIN_GO_WISH_API_URL = "$($parallelFixtureServer.BaseUrl)/gacha_info/api/getGachaLog"
            }
            $fixtureEnvironment = [ordered]@{
                APPDATA = $parallelFixtureRoamingDir
                GENSHIN_GO_DATA_DIR = $parallelFixtureDataDir
                GENSHIN_GO_GAME_DATA = [IO.Path]::GetFullPath($gameData)
                GENSHIN_GO_ENCYCLOPEDIA = [IO.Path]::GetFullPath($encyclopedia)
                GENSHIN_GO_IMAGE_CACHE_ORIGIN = ''
                GENSHIN_GO_APP_UPDATE_AUTO_CHECK = 'off'
            }
            Write-Host '并行 NSH 模式（-ParallelNsh）：同时运行 NSH 根项目与隔离夹具的检查及测试'
            Write-Host "  根项目日志：$parallelLogDir\root.stdout.log / root.stderr.log"
            Write-Host "  隔离夹具日志：$parallelLogDir\fixture.stdout.log / fixture.stderr.log"
            $rootWorker = Start-IsolatedNshWorker -Name 'root' -Segment 'Root' -WorkingDirectory $repositoryRoot -Environment $rootEnvironment -RemoveEnvironment @('GENSHIN_GO_ENCYCLOPEDIA') -LogDirectory $parallelLogDir
            $parallelWorkers.Add($rootWorker)
            $fixtureWorker = Start-IsolatedNshWorker -Name 'fixture' -Segment 'Fixture' -WorkingDirectory (Join-Path $repositoryRoot 'tests/.fixture') -Environment $fixtureEnvironment -RemoveEnvironment @() -LogDirectory $parallelLogDir
            $parallelWorkers.Add($fixtureWorker)
            foreach ($item in @(
                    @{ Title = 'NSH 根项目'; Worker = $rootWorker },
                    @{ Title = 'NSH 隔离夹具'; Worker = $fixtureWorker })) {
                $worker = $item.Worker
                $worker.Process.WaitForExit()
                [void]$worker.OutTask.GetAwaiter().GetResult()
                [void]$worker.ErrTask.GetAwaiter().GetResult()
                $worker.Clock.Stop()
                $worker.ExitCode = $worker.Process.ExitCode
                $worker.Duration = $worker.Clock.Elapsed
                $worker.Completed = $true
                $worker.OutStream.Dispose()
                $worker.OutStream = $null
                $worker.ErrStream.Dispose()
                $worker.ErrStream = $null
                Write-Host ("{0} 完成：退出码 {1}，耗时 {2:n1} 秒" -f $item.Title, $worker.ExitCode, $worker.Duration.TotalSeconds)
            }
            $failedStages = [Collections.Generic.List[string]]::new()
            if ($rootWorker.ExitCode -eq 0) {
                if (-not (Test-Path -LiteralPath (Join-Path $parallelRootDataDir 'launcher.sqlite3') -PathType Leaf)) {
                    throw 'NSH 根组件测试未在临时应用数据目录创建数据库'
                }
            } else {
                $failedStages.Add("NSH 根项目（退出码 $($rootWorker.ExitCode)）")
            }
            if ($fixtureWorker.ExitCode -ne 0) {
                $failedStages.Add("NSH 隔离夹具（退出码 $($fixtureWorker.ExitCode)）")
            }
            if ($failedStages.Count -gt 0) {
                throw "并行 NSH 阶段失败：$($failedStages -join '；')"
            }
        } catch {
            $parallelFailure = $_
        } finally {
            foreach ($worker in $parallelWorkers) {
                if ($null -eq $worker) { continue }
                try {
                    if (-not $worker.Process.HasExited) {
                        $worker.Process.Kill($true)
                        [void]$worker.Process.WaitForExit(10000)
                    }
                } catch {
                }
                if (-not $worker.Completed) {
                    if ($null -ne $worker.OutTask) {
                        try { [void]$worker.OutTask.Wait(5000) } catch {}
                    }
                    if ($null -ne $worker.ErrTask) {
                        try { [void]$worker.ErrTask.Wait(5000) } catch {}
                    }
                    try { $worker.Clock.Stop() } catch {}
                }
                if ($null -ne $worker.OutStream) {
                    try { $worker.OutStream.Dispose() } catch {}
                    $worker.OutStream = $null
                }
                if ($null -ne $worker.ErrStream) {
                    try { $worker.ErrStream.Dispose() } catch {}
                    $worker.ErrStream = $null
                }
            }
            if ($null -ne $parallelFixtureServer) {
                try { $parallelFixtureServer.Dispose() } catch {}
            }
            if ($null -ne $parallelLogDir) {
                Write-IsolatedNshWorkerLogs 'NSH 根项目（并行）' $rootWorker
                Write-IsolatedNshWorkerLogs 'NSH 隔离夹具（并行）' $fixtureWorker
            }
            $cleanupErrors = [Collections.Generic.List[string]]::new()
            foreach ($directory in @($parallelLogDir, $parallelFixtureDataDir, $parallelFixtureRoamingDir, $parallelRootRoamingDir, $parallelRootDataDir)) {
                if ([string]::IsNullOrWhiteSpace($directory)) { continue }
                try { Remove-CheckTempDirectory $directory } catch { $cleanupErrors.Add($_.Exception.Message) }
            }
            if ($cleanupErrors.Count -gt 0) {
                if ($null -ne $parallelFailure) {
                    Write-Host "并行 NSH 清理失败：$($cleanupErrors -join '；')"
                } else {
                    $parallelFailure = $cleanupErrors[0]
                }
            }
        }
        if ($null -ne $parallelFailure) {
            throw $parallelFailure
        }
        Write-Host '并行 NSH 检查及测试全部通过'
    } else {
        Write-Host 'NSH 根项目检查及测试'
        $fixtureServer = $null
        $createdDirectory = $null
        $rootRoamingDir = $null
        try {
            $createdDirectory = New-Item -ItemType Directory -Path $testData
            $rootRoamingDir = New-CheckTempDirectory 'genshin-go-check-appdata-root-'
            $env:APPDATA = $rootRoamingDir
            nsh check
            if ($LASTEXITCODE -ne 0) { throw "nsh check 失败（退出码 $LASTEXITCODE）" }
            $rootManifest = Get-Content -LiteralPath 'nsh.json' -Raw -Encoding UTF8 | ConvertFrom-Json
            $fixtureBodies = New-LoopbackFixtureBodies $encyclopedia ([string]$rootManifest.id) ([string]$rootManifest.version)
            $fixtureServer = [GenshinGoLoopbackFixture]::new($fixtureBodies.Encyclopedia, $fixtureBodies.Updates, $fixtureBodies.Asset, $fixtureBodies.Beta)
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
            # 祈愿缓存与接口均指向仓库夹具与本地回环服务器，测试不读取真实游戏目录或联网。
            $env:GENSHIN_GO_WISH_CACHE_FILE = [IO.Path]::GetFullPath($wishCacheFile)
            $env:GENSHIN_GO_WISH_API_URL = "$($fixtureServer.BaseUrl)/gacha_info/api/getGachaLog"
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
            $env:GENSHIN_GO_WISH_CACHE_FILE = $previousWishCacheFile
            $env:GENSHIN_GO_WISH_API_URL = $previousWishApiUrl
            $env:APPDATA = $previousAppData
            if ($null -ne $fixtureServer) {
                $fixtureServer.Dispose()
            }
            $rootCleanupErrors = [Collections.Generic.List[string]]::new()
            try { Remove-CheckTempDirectory $rootRoamingDir } catch { $rootCleanupErrors.Add($_.Exception.Message) }
            if ($null -ne $createdDirectory) {
                $resolvedTestData = Get-Item -LiteralPath $createdDirectory.FullName -Force
                if (-not $resolvedTestData.PSIsContainer -or
                    $resolvedTestData.FullName -ne $testData -or
                    $resolvedTestData.Parent.FullName -ne $tempRoot -or
                    ($resolvedTestData.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                    throw "无法确认测试数据位于临时目录下：$testData"
                }
                Remove-Item -LiteralPath $resolvedTestData.FullName -Recurse -Force
            }
            if ($rootCleanupErrors.Count -gt 0) {
                throw $rootCleanupErrors[0]
            }
        }

        if ([string]::IsNullOrWhiteSpace($Filter)) {
            $previousFixtureGameData = $env:GENSHIN_GO_GAME_DATA
            $previousFixtureEncyclopedia = $env:GENSHIN_GO_ENCYCLOPEDIA
            $previousFixtureImageCacheOrigin = $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN
            $previousFixtureAppUpdateAutoCheck = $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK
            $previousFixtureAppData = $env:APPDATA
            $previousFixtureDataDir = $env:GENSHIN_GO_DATA_DIR
            $fixtureRoamingDir = $null
            $fixtureDataDir = $null
            Push-Location tests/.fixture
            try {
                Write-Host 'NSH 隔离夹具检查及测试'
                $fixtureRoamingDir = New-CheckTempDirectory 'genshin-go-check-appdata-fixture-'
                $env:APPDATA = $fixtureRoamingDir
                $fixtureDataDir = New-CheckTempDirectory 'genshin-go-check-fixture-data-'
                $env:GENSHIN_GO_DATA_DIR = $fixtureDataDir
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
                $env:APPDATA = $previousFixtureAppData
                $env:GENSHIN_GO_DATA_DIR = $previousFixtureDataDir
                Pop-Location
                Remove-CheckTempDirectory $fixtureRoamingDir
                Remove-CheckTempDirectory $fixtureDataDir
            }
        }
    }
} finally {
    Pop-Location
}
