<#
.SYNOPSIS
    Genshin-Go Windows 验收门禁。

.DESCRIPTION
    默认执行全量检查，顺序固定为：check-static.ps1（格式、零宽字符、架构分层、
    UI 规范、数据目录隔离、文档链接）、Rust Clippy、Rust 单元测试、脚本离线测试、
    NSH 根项目 nsh check / nsh test、NSH 隔离夹具 nsh check / nsh test。
    全量只在合并前跑一次（PR 的 Windows checks 也走全量）。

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
$previousEncyclopediaFixture = $env:GENSHIN_GO_ENCYCLOPEDIA_FIXTURE
$previousEncyclopediaAutoRefresh = $env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH
$previousImageCacheOrigin = $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN
$previousCaptureFixture = $env:GENSHIN_GO_CAPTURE_FIXTURE
$previousAppUpdateAutoCheck = $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK
$previousAppUpdateUrl = $env:GENSHIN_GO_APP_UPDATE_URL
$previousAppUpdateFixture = $env:GENSHIN_GO_APP_UPDATE_FIXTURE
$previousAppUpdateApply = $env:GENSHIN_GO_APP_UPDATE_APPLY
$pluginCatalog = Join-Path $PSScriptRoot '..' 'tests' 'data' 'plugin-catalog.json'
if (-not (Test-Path -LiteralPath $pluginCatalog -PathType Leaf)) {
    throw "未找到插件仓库测试目录：$pluginCatalog"
}
$gameData = Join-Path $PSScriptRoot '..' 'assets' 'game-data-v2.json'
if (-not (Test-Path -LiteralPath $gameData -PathType Leaf)) {
    throw "未找到游戏数据表：$gameData"
}
$encyclopedia = Join-Path $PSScriptRoot '..' 'assets' 'encyclopedia.json'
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
    Write-Host '本模式不覆盖 NSH 与静态门禁；全量请在合并前跑 ./scripts/check-windows.ps1（PR 的 Windows checks 亦走全量）'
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
            Write-Host '游戏资料包投影与发布脚本离线测试'
            ./scripts/test-encyclopedia.ps1
            if ($LASTEXITCODE -ne 0) { throw "游戏资料包投影与发布脚本离线测试失败（退出码 $LASTEXITCODE）" }
            Write-Host 'Issue 同步脚本离线测试'
            ./docs/specs/test-launcher-ticket-sync.ps1
            Write-Host '通用子任务发布脚本离线测试'
            ./scripts/test-publish-subissues.ps1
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
    $createdDirectory = New-Item -ItemType Directory -Path $testData
    try {
        $env:GENSHIN_GO_DATA_DIR = $createdDirectory.FullName
        # 预置插件仓库指向本地夹具，保持根组件测试离线且可复现。
        $env:GENSHIN_GO_PLUGIN_CATALOG = [IO.Path]::GetFullPath($pluginCatalog)
        # 游戏数据表使用仓库快照，避免根组件测试访问 GitHub 发布资产。
        $env:GENSHIN_GO_GAME_DATA = [IO.Path]::GetFullPath($gameData)
        # 游戏资料包以内置基线为起点，更新测试通过本地回环 URL 夹具注入。
        Remove-Item Env:GENSHIN_GO_ENCYCLOPEDIA -ErrorAction SilentlyContinue
        $env:GENSHIN_GO_ENCYCLOPEDIA_URL = 'http://127.0.0.1:9/encyclopedia.json'
        # 根组件测试按「成功、坏包、超时」回放资料包更新。
        $env:GENSHIN_GO_ENCYCLOPEDIA_FIXTURE = 'valid,corrupt,timeout'
        # 根组件测试手动触发检查更新，避免启动时的后台刷新与断言竞争。
        $env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = 'off'
        # 显式禁用图片源，根组件测试默认回退内置 SVG 占位图标，不访问外部 CDN。
        $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = ''
        # 内置抓包经录制夹具回放，不启动真实 pktmon 与提权 helper。
        $env:GENSHIN_GO_CAPTURE_FIXTURE = [IO.Path]::GetFullPath($captureFixture)
        # 应用更新在测试中不自动联网，避免启动后台检查与断言竞争。
        $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = 'off'
        # 回环地址允许离线夹具提供更新包资产，不会访问真实发布通道。
        $env:GENSHIN_GO_APP_UPDATE_URL = 'http://127.0.0.1:9/latest.json'
        # 根组件测试按「成功、坏包、超时、已是最新」回放应用更新检查。
        $env:GENSHIN_GO_APP_UPDATE_FIXTURE = 'valid,corrupt,timeout,up-to-date'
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
        $env:GENSHIN_GO_ENCYCLOPEDIA_FIXTURE = $previousEncyclopediaFixture
        $env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = $previousEncyclopediaAutoRefresh
        $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = $previousImageCacheOrigin
        $env:GENSHIN_GO_CAPTURE_FIXTURE = $previousCaptureFixture
        $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = $previousAppUpdateAutoCheck
        $env:GENSHIN_GO_APP_UPDATE_URL = $previousAppUpdateUrl
        $env:GENSHIN_GO_APP_UPDATE_FIXTURE = $previousAppUpdateFixture
        $env:GENSHIN_GO_APP_UPDATE_APPLY = $previousAppUpdateApply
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
