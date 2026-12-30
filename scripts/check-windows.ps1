<#
.SYNOPSIS
    Genshin-Go Windows 验收门禁。

.DESCRIPTION
    默认执行全量检查，顺序固定为：check-static.ps1（格式、零宽字符、架构分层、
    UI 规范、玩家文案反注释性/反实现泄露、数据目录隔离、文档链接）、Rust Clippy、
    Rust 单元测试、脚本离线测试、NSH 根项目 nsh check / nsh test、NSH 隔离夹具 nsh check / nsh test，
    以及 NSH 隐藏 Windows 阶段（根 .windows/*.test.tsx 与 tests/.fixture/.windows/*.test.tsx 逐文件隔离串行运行
    nsh test --target windows）。全量只在合并前跑一次，结束时打印各阶段耗时汇总。

    -Fast 是开发中的默认快检：只跑 Rust Clippy 与 cargo test --lib，跳过
    check-static.ps1、脚本离线测试与全部 NSH 阶段；启动时会打印被跳过的阶段。
    -Fast 与 -OnlyNsh 互斥。

    -Changed 按 git 改动面分级后端到端缩小门禁范围（纯文档/脚本只跑静态与脚本
    自测，纯 ui/ TS/TSX 跳过 Rust Clippy/单测，Rust/Cargo/夹具或未知范围回退全量）。
    未传 -Filter 且未指定 -SerialNsh 时，默认用两个独立子进程并行运行 NSH 根项目与
    隔离夹具的检查及测试（各用独立 cwd、环境变量、临时隔离 APPDATA 与日志文件）；
    -SerialNsh 可回退串行；-ParallelNsh 保留为显式并行兼容开关。串行或并行且未设置
    CARGO_TARGET_DIR、tests/.fixture/target 尚不存在时，隔离夹具复用根项目 target/
    编译缓存（并行时由 Cargo 构建锁协调并避免重复占用磁盘），已有独立 target/
    时保持各自独立 target/。
    cargo-nextest/sccache/lld-link 仅按存在性探测并优雅降级：cargo test 保持默认
    （nextest 在本仓库进程开销更慢），sccache 通过 -UseSccache 显式启用，lld-link
    不自动启用（切换链接器会改变 Cargo 指纹导致热 target 重建），CI 行为不变。

    实际执行阶段的调用会按仓库根路径 hash 获取当前用户会话级命名互斥锁，同一 worktree
    同一时间只允许一个 check-windows 门禁运行；默认立即失败并提示已有门禁在跑，可用
    -LockWaitSeconds 设置有限等待。锁在 try/finally 与异常路径释放；-SelfTest、
    -LockSelfTest、-Changed -PlanOnly 与内部 NshWorker 子进程不加锁，避免自测嵌套或并行
    NSH 子进程互锁。

.PARAMETER OnlyNsh
    只跑 NSH 根项目与隔离夹具的检查及测试（含隐藏 .windows 串行阶段），跳过 Rust 与脚本阶段。

.PARAMETER Fast
    只跑 cargo clippy --locked --workspace --all-targets -- -D warnings 与
    cargo test --locked --lib，用于开发自测；不覆盖 NSH 与静态门禁。

.PARAMETER Filter
    传透给根项目每个 *.test.tsx 的 nsh test --filter（逐个文件使用独立 GENSHIN_GO_DATA_DIR，覆盖
    App/Settings/Encyclopedia/Profile/Achievements/Plugins/Wishes 等拆分后的根测试）；-Fast 下 nsh test
    被跳过，因此不能与 -Fast 同用。带 -Filter 时只运行根项目 nsh test 且跳过隔离夹具与隐藏 .windows 阶段，
    不启用 -ParallelNsh 并行。

.PARAMETER OnlyWindowsTests
    只运行 NSH 隐藏 Windows 测试阶段（根 .windows/*.test.tsx 与 tests/.fixture/.windows/*.test.tsx），
    逐文件隔离 GENSHIN_GO_DATA_DIR/APPDATA 串行运行 nsh test --target windows；用于定向验证隐藏用例，
    不能与 -Fast / -OnlyNsh / -Changed / -Filter / -PlanOnly 同用。

.PARAMETER ParallelNsh
    显式并行开关（兼容旧调用；未传 -SerialNsh 时已是默认行为）：未传 -Filter 时，
    用两个独立子进程同时运行「NSH 根项目 nsh check / nsh test」与「NSH 隔离夹具
    nsh check / nsh test」。两段各自使用独立工作目录、环境变量、临时隔离 APPDATA
    （NSH 宿主日志/数据）与独立日志文件，结束后统一回放日志、判定退出码并汇总失败
    信息，同时清理子进程、临时目录和回环 HTTP 夹具服务；隔离夹具尚无独立 target/
    且未设置 CARGO_TARGET_DIR 时夹具复用根 target/ 编译缓存（由 Cargo 构建锁协调）。-Fast
    跳过全部 NSH 阶段，因此不适用本开关；带 -Filter 时只跑根项目，同样不并行。

.PARAMETER SerialNsh
    强制 NSH 根项目与隔离夹具按串行方式运行（关闭默认并行），用于排查并发问题或
    需要严格串行日志的场合；与 -ParallelNsh 互斥。带 -Filter 时本就只跑根项目。

.PARAMETER Changed
    增量模式：根据 git 工作树与分支改动自动缩小门禁范围，与 -Fast、-OnlyNsh
    互斥。纯文档或 scripts/（含 docs/）改动只跑静态检查与脚本离线自测；纯
    ui/ 下 .ts/.tsx 改动跳过 Rust Clippy/单测，只跑静态检查与 NSH 阶段；
    涉及 Rust、Cargo、桥接、测试夹具或无法确定范围时安全回退全量。显式
    全量仍是不传 -Changed 的默认模式，供本地合并与 CI 使用。

.PARAMETER BaseRef
    仅与 -Changed 同用：指定计算改动范围的 git 基线引用；默认优先使用
    origin/main，不存在时使用 HEAD。工作树（含未跟踪文件）改动始终计入。

.PARAMETER PlanOnly
    仅与 -Changed 同用：打印识别到的改动面与将要运行的阶段后退出，不执行
    构建或测试。

.PARAMETER SelfTest
    只运行 -Changed 改动面分类与互斥锁的离线自测并退出，供脚本门禁回归使用。

.PARAMETER LockWaitSeconds
    执行阶段获取互斥锁的最长等待秒数（非负整数）。默认 0：发现同仓库已有门禁在跑时
    立即明确报错退出；设为正数时最多等待指定秒数，超时仍报错退出。不影响 -SelfTest、
    -LockSelfTest 与 -Changed -PlanOnly。

.PARAMETER LockSelfTest
    只运行跨进程命名互斥锁行为的离线自测（子进程持锁时快速失败、释放后可获取），
    不执行构建或测试。

.PARAMETER UseSccache
    显式启用本机已安装的 sccache 作为 RUSTC_WRAPPER；未安装时给出安装提示并失败。
    默认不启用，避免空缓存首跑变慢或关闭增量编译影响热工作区；CI 不受影响。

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
    [switch]$SerialNsh,
    [switch]$OnlyWindowsTests,
    [switch]$Changed,
    [string]$BaseRef,
    [switch]$PlanOnly,
    [switch]$SelfTest,
    [int]$LockWaitSeconds = 0,
    [switch]$LockSelfTest,
    [switch]$UseSccache,
    [string]$NshWorker
)

$ErrorActionPreference = 'Stop'

if ($Fast -and $OnlyNsh) {
    throw '参数 -Fast 与 -OnlyNsh 互斥：-Fast 跳过全部 NSH 阶段，-OnlyNsh 只跑 NSH 阶段；请只保留其中一个'
}
if ($Fast -and -not [string]::IsNullOrWhiteSpace($Filter)) {
    throw '参数 -Fast 与 -Filter 不能同用：-Filter 只作用于根项目 nsh test，而 -Fast 会跳过 nsh test'
}
if ($OnlyWindowsTests -and ($Fast -or $OnlyNsh -or $Changed -or $PlanOnly -or -not [string]::IsNullOrWhiteSpace($Filter))) {
    throw '参数 -OnlyWindowsTests 只运行隐藏 .windows 阶段，不能与 -Fast / -OnlyNsh / -Changed / -PlanOnly / -Filter 同用'
}
if ($ParallelNsh -and $SerialNsh) {
    throw '参数 -ParallelNsh 与 -SerialNsh 互斥：默认已并行运行 NSH 两段，请只保留其中一个或都不传'
}
if ($Changed -and $Fast) {
    throw '参数 -Changed 与 -Fast 互斥：-Fast 固定运行 Rust Clippy/单测，-Changed 会按改动面决定是否运行这些阶段'
}
if ($Changed -and $OnlyNsh) {
    throw '参数 -Changed 与 -OnlyNsh 互斥：-OnlyNsh 只跑 NSH，-Changed 会按改动面决定阶段'
}
if (-not $Changed -and -not [string]::IsNullOrWhiteSpace($BaseRef)) {
    throw '参数 -BaseRef 只能与 -Changed 同用'
}
if (-not $Changed -and $PlanOnly) {
    throw '参数 -PlanOnly 只能与 -Changed 同用'
}
if ($LockWaitSeconds -lt 0) {
    throw '参数 -LockWaitSeconds 不能为负数'
}

# Keep Chinese check output and `gh` JSON readable in Windows terminals.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

function Format-StageSeconds([double]$Seconds) {
    if ($Seconds -ge 60) {
        return ('{0}m{1:00.0}s' -f [math]::Floor($Seconds / 60), ($Seconds % 60))
    }
    return ('{0:n1}s' -f $Seconds)
}

function Invoke-TimedWorkerNsh([string]$DisplayName, [string]$StageName, [scriptblock]$Body) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try {
        & $Body
        $code = $LASTEXITCODE
    } catch {
        $clock.Stop()
        Write-Output ("[check-windows-stage] {0}|{1:F2}|failed" -f $StageName, $clock.Elapsed.TotalSeconds)
        throw
    }
    $clock.Stop()
    $status = if ($code -eq 0) { 'passed' } else { 'failed' }
    Write-Output ("[check-windows-stage] {0}|{1:F2}|{2}" -f $StageName, $clock.Elapsed.TotalSeconds, $status)
    if ($code -ne 0) {
        Write-Host "$DisplayName 失败（退出码 $code）"
        exit $code
    }
}

function Get-CheckScopeFromPaths {
    param([string[]]$Paths)
    $files = @($Paths | Where-Object { -not [string]::IsNullOrWhiteSpace($_) } | ForEach-Object {
            ($_.Trim() -replace '\\', '/') -replace '^\./', ''
        })
    if ($files.Count -eq 0) {
        return [pscustomobject]@{
            Scope  = 'DocsScripts'
            Reason = '未检测到改动'
            Files  = @()
        }
    }
    $allDocsScripts = $true
    $allUiTsx = $true
    $breakReasons = [Collections.Generic.List[string]]::new()
    foreach ($file in $files) {
        $isDocsScripts = ($file -match '(?i)\.md$') -or ($file -match '^docs/') -or ($file -match '^scripts/')
        $isUiTsx = ($file -match '^ui/.*\.(ts|tsx)$')
        if (-not $isDocsScripts) { $allDocsScripts = $false }
        if (-not $isUiTsx) { $allUiTsx = $false }
        if (-not $isDocsScripts -and -not $isUiTsx) {
            if ($breakReasons.Count -lt 5) { $breakReasons.Add($file) }
        }
    }
    if ($allDocsScripts) {
        return [pscustomobject]@{
            Scope  = 'DocsScripts'
            Reason = '仅文档与脚本改动'
            Files  = $files
        }
    }
    if ($allUiTsx) {
        return [pscustomobject]@{
            Scope  = 'UiOnly'
            Reason = '仅 ui/ 下 TS/TSX 改动'
            Files  = $files
        }
    }
    $sample = if ($breakReasons.Count -gt 0) {
        $breakReasons -join ', '
    } else {
        '文档/脚本与 ui/ 混合改动'
    }
    return [pscustomobject]@{
        Scope  = 'Full'
        Reason = "涉及 Rust/Cargo/夹具或不可确定范围（$sample），安全回退全量"
        Files  = $files
    }
}

function Get-ChangedRepoFiles([string]$RequestedBase) {
    $base = $RequestedBase
    if ([string]::IsNullOrWhiteSpace($base)) {
        $origin = & git rev-parse --verify --quiet origin/main 2>$null
        if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($origin)) {
            $base = 'origin/main'
        } else {
            $base = 'HEAD'
        }
    }
    $resolved = & git rev-parse --verify --quiet "$base^{commit}" 2>$null
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($resolved)) {
        return [pscustomobject]@{ Ok = $false; Base = $base; Error = "无法解析基线引用 $base"; Files = @() }
    }
    $mergeBase = & git merge-base $base HEAD 2>$null
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($mergeBase)) {
        return [pscustomobject]@{ Ok = $false; Base = $base; Error = "无法计算 $base 与 HEAD 的 merge-base"; Files = @() }
    }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $files = [Collections.Generic.List[string]]::new()
    foreach ($command in @(
            @('diff', '--name-only', "$base...HEAD"),
            @('diff', '--name-only', 'HEAD'),
            @('ls-files', '--others', '--exclude-standard'))) {
        $output = & git @command 2>$null
        if ($LASTEXITCODE -ne 0) {
            return [pscustomobject]@{ Ok = $false; Base = $base; Error = "git $($command -join ' ') 失败"; Files = @() }
        }
        foreach ($line in @($output)) {
            $path = ([string]$line).Trim()
            if ([string]::IsNullOrWhiteSpace($path)) { continue }
            if ($seen.Add($path)) { $files.Add($path) }
        }
    }
    return [pscustomobject]@{ Ok = $true; Base = $base; Error = ''; Files = @($files) }
}

function Get-CheckChangePlan([string]$RequestedBase) {
    $gitResult = Get-ChangedRepoFiles $RequestedBase
    if (-not $gitResult.Ok) {
        return [pscustomobject]@{
            Scope  = 'Full'
            Reason = "$($gitResult.Error)，安全回退全量"
            Base   = $gitResult.Base
            Files  = @()
        }
    }
    $classified = Get-CheckScopeFromPaths $gitResult.Files
    return [pscustomobject]@{
        Scope  = $classified.Scope
        Reason = $classified.Reason
        Base   = $gitResult.Base
        Files  = @($classified.Files)
    }
}

function Get-CheckWindowsLockName {
    $root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
    $normalized = $root.TrimEnd('\', '/').ToLowerInvariant()
    $bytes = [Text.Encoding]::UTF8.GetBytes($normalized)
    $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).Substring(0, 16).ToLowerInvariant()
    return "GenshinGo.CheckWindows.$hash"
}

function Enter-CheckWindowsLock {
    param(
        [string]$Name,
        [int]$WaitSeconds
    )
    $mutex = [Threading.Mutex]::new($false, $Name)
    try {
        $acquired = $false
        try {
            $acquired = $mutex.WaitOne([TimeSpan]::FromSeconds($WaitSeconds))
        } catch [Threading.AbandonedMutexException] {
            Write-Host "检测到上次异常退出遗留的门禁互斥锁，已接管：$Name"
            $acquired = $true
        }
        if (-not $acquired) {
            $hint = if ($WaitSeconds -gt 0) {
                "等待 $WaitSeconds 秒后仍被占用"
            } else {
                '已立即失败；可用 -LockWaitSeconds 等待现有门禁结束'
            }
            throw "同一仓库已有 check-windows 门禁在运行（互斥锁 $Name 被占用，$hint）。请等待其结束或确认无其他 worker 在运行后重试。"
        }
        return $mutex
    } catch {
        try { $mutex.Dispose() } catch {}
        throw
    }
}

function Exit-CheckWindowsLock {
    param($Mutex)
    if ($null -eq $Mutex) { return }
    try { $Mutex.ReleaseMutex() } catch {}
    try { $Mutex.Dispose() } catch {}
}

function Invoke-CheckWindowsLockSelfTest {
    $name = 'GenshinGo.CheckWindows.SelfTest.' + [guid]::NewGuid().ToString('N')
    $childScript = @"
`$mutex = [Threading.Mutex]::new(`$false, '$name')
try {
    if (-not `$mutex.WaitOne(5000)) { [Console]::Error.WriteLine('child lock timeout'); exit 3 }
    [Console]::Out.WriteLine('LOCKED')
    [Console]::Out.Flush()
    [void][Console]::In.ReadLine()
} finally {
    try { `$mutex.ReleaseMutex() } catch {}
    try { `$mutex.Dispose() } catch {}
}
"@
    $pwshPath = (Get-Process -Id $PID).Path
    if ([string]::IsNullOrWhiteSpace($pwshPath)) { $pwshPath = 'pwsh' }
    $psi = [Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $pwshPath
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $psi.ArgumentList.Add('-NoProfile')
    $psi.ArgumentList.Add('-NonInteractive')
    $psi.ArgumentList.Add('-Command')
    $psi.ArgumentList.Add($childScript)
    $child = [Diagnostics.Process]::Start($psi)
    if ($null -eq $child) { throw '互斥锁自测失败：无法启动持锁子进程' }
    try {
        $readTask = $child.StandardOutput.ReadLineAsync()
        if (-not $readTask.Wait(10000)) {
            throw '互斥锁自测失败：持锁子进程未在 10 秒内就绪'
        }
        if ($readTask.Result -ne 'LOCKED') {
            $err = $child.StandardError.ReadToEnd()
            throw "互斥锁自测失败：持锁子进程输出异常（$($readTask.Result) / $err）"
        }
        $probe = [Threading.Mutex]::new($false, $name)
        try {
            $acquired = $probe.WaitOne(0)
            if ($acquired) {
                $probe.ReleaseMutex()
                throw '互斥锁自测失败：持锁子进程持有时仍能获取互斥锁'
            }
        } finally {
            $probe.Dispose()
        }
        $threw = $false
        $message = ''
        try {
            $null = Enter-CheckWindowsLock -Name $name -WaitSeconds 0
        } catch {
            $threw = $true
            $message = $_.Exception.Message
        }
        if (-not $threw -or $message -notmatch '已有 check-windows 门禁在运行') {
            throw "互斥锁自测失败：占用时 Enter-CheckWindowsLock 未明确失败（$message）"
        }
        $child.StandardInput.WriteLine('release')
        $child.StandardInput.Flush()
        if (-not $child.WaitForExit(10000)) {
            throw '互斥锁自测失败：持锁子进程未在释放信号后退出'
        }
        if ($child.ExitCode -ne 0) {
            $err = $child.StandardError.ReadToEnd()
            throw "互斥锁自测失败：持锁子进程退出码 $($child.ExitCode)（$err）"
        }
        $lock = Enter-CheckWindowsLock -Name $name -WaitSeconds 0
        Exit-CheckWindowsLock -Mutex $lock
        $lockAgain = Enter-CheckWindowsLock -Name $name -WaitSeconds 0
        Exit-CheckWindowsLock -Mutex $lockAgain
        $expectedName = Get-CheckWindowsLockName
        if ($expectedName -notmatch '^GenshinGo\.CheckWindows\.[0-9a-f]{16}$') {
            throw "互斥锁自测失败：锁名格式异常（$expectedName）"
        }
        Write-Host "check-windows.ps1 互斥锁自测通过：$name（跨进程占用快速失败、释放后可重新获取；仓库锁名 $expectedName）"
    } finally {
        try {
            if ($null -ne $child -and -not $child.HasExited) {
                $child.Kill($true)
                [void]$child.WaitForExit(5000)
            }
        } catch {}
        try { $child.Dispose() } catch {}
    }
}

function Invoke-CheckWindowsSelfTest {
    $cases = @(
        @{ Name = '纯文档'; Paths = @('README.md', 'docs/performance/sccache.md', 'AGENTS.md'); Expected = 'DocsScripts' },
        @{ Name = '纯脚本'; Paths = @('scripts/check-windows.ps1'); Expected = 'DocsScripts' },
        @{ Name = '文档加脚本'; Paths = @('docs/dev-isolation.md', 'scripts/test-dev-launch.ps1'); Expected = 'DocsScripts' },
        @{ Name = '纯 ui TSX'; Paths = @('ui/home/HomePage.tsx', 'ui/design/tokens.ts'); Expected = 'UiOnly' },
        @{ Name = 'ui 反斜杠路径'; Paths = @('ui\home\HomePage.tsx'); Expected = 'UiOnly' },
        @{ Name = 'Rust 改动'; Paths = @('crates/workbench/src/lib.rs'); Expected = 'Full' },
        @{ Name = 'Cargo 改动'; Paths = @('Cargo.toml', 'Cargo.lock'); Expected = 'Full' },
        @{ Name = 'ui 与 Rust 混合'; Paths = @('ui/home/HomePage.tsx', 'crates/core/src/lib.rs'); Expected = 'Full' },
        @{ Name = '根 App.tsx'; Paths = @('App.tsx'); Expected = 'Full' },
        @{ Name = '夹具测试'; Paths = @('tests/.fixture/App.test.tsx'); Expected = 'Full' },
        @{ Name = '隐藏窗口测试'; Paths = @('.windows/confirm-dialog.test.tsx'); Expected = 'Full' },
        @{ Name = '夹具隐藏窗口测试'; Paths = @('tests/.fixture/.windows/tsx-controls.test.tsx'); Expected = 'Full' },
        @{ Name = '拆分根测试'; Paths = @('Settings.test.tsx'); Expected = 'Full' },
        @{ Name = '工作流'; Paths = @('.github/workflows/windows.yml'); Expected = 'Full' },
        @{ Name = '无改动'; Paths = @(); Expected = 'DocsScripts' }
    )
    $failed = $false
    foreach ($case in $cases) {
        $actual = (Get-CheckScopeFromPaths $case.Paths).Scope
        if ($actual -ne $case.Expected) {
            Write-Host "自测失败（$($case.Name)）：期望 $($case.Expected)，实际 $actual"
            $failed = $true
        }
    }
    if ($failed) { throw 'check-windows.ps1 -Changed 范围分类自测失败' }
    Write-Host 'check-windows.ps1 -Changed 范围分类自测通过'
    Invoke-CheckWindowsLockSelfTest
}

if ($LockSelfTest) {
    Invoke-CheckWindowsLockSelfTest
    exit 0
}

if ($SelfTest) {
    Invoke-CheckWindowsSelfTest
    exit 0
}

# 内部工作进程入口：由 -ParallelNsh 以独立 cwd/env 启动，只运行对应 NSH 阶段。
if (-not [string]::IsNullOrWhiteSpace($NshWorker)) {
    switch ($NshWorker) {
        'Root' {
            Invoke-TimedWorkerNsh 'nsh check' 'NSH 根项目 nsh check' { nsh check }
            # 根项目测试文件各自使用独立的 GENSHIN_GO_DATA_DIR，避免并发或前序文件遗留 UID/数据库状态。
            Invoke-TimedWorkerNsh 'nsh test' 'NSH 根项目 nsh test' {
                $rootDataDir = $env:GENSHIN_GO_DATA_DIR
                $testFiles = @(Get-ChildItem -LiteralPath . -File | Where-Object { $_.Name -match '\.test\.tsx?$' } | Sort-Object Name)
                if ($testFiles.Count -eq 0) { throw '未找到根项目测试文件' }
                foreach ($testFile in $testFiles) {
                    $fileDataDir = Join-Path $rootDataDir ('case-' + [IO.Path]::GetFileNameWithoutExtension($testFile.Name))
                    New-Item -ItemType Directory -Path $fileDataDir -Force | Out-Null
                    $env:GENSHIN_GO_DATA_DIR = $fileDataDir
                    nsh test $testFile.Name -j 1
                    if ($LASTEXITCODE -ne 0) { throw "nsh test $($testFile.Name) 失败（退出码 $LASTEXITCODE）" }
                }
            }
            exit 0
        }
        'Fixture' {
            Invoke-TimedWorkerNsh 'nsh check' 'NSH 隔离夹具 nsh check' { nsh check }
            Invoke-TimedWorkerNsh 'nsh test' 'NSH 隔离夹具 nsh test' { nsh test }
            exit 0
        }
        default {
            throw "未知的 NshWorker 值：$NshWorker"
        }
    }
}

function Resolve-OptionalExecutable([string[]]$Names) {
    foreach ($name in $Names) {
        $command = Get-Command $name -CommandType Application -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if ($command -and -not [string]::IsNullOrWhiteSpace($command.Source)) {
            return $command.Source
        }
    }
    return $null
}

function Find-RustLld {
    $rustc = Resolve-OptionalExecutable @('rustc')
    if (-not $rustc) { return $null }
    $versionOutput = & $rustc -vV 2>$null
    $hostTriple = ''
    foreach ($line in @($versionOutput)) {
        if ([string]$line -match '^host:\s*(\S+)') {
            $hostTriple = $Matches[1]
            break
        }
    }
    if ([string]::IsNullOrWhiteSpace($hostTriple)) { return $null }
    $sysrootOutput = & $rustc --print sysroot 2>$null
    $sysroot = @($sysrootOutput | Select-Object -First 1)[0]
    if ([string]::IsNullOrWhiteSpace($sysroot)) { return $null }
    $candidate = Join-Path ([string]$sysroot).Trim() "lib/rustlib/$hostTriple/bin/rust-lld.exe"
    if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
    return $null
}

$optionalTools = [ordered]@{
    Sccache      = Resolve-OptionalExecutable @('sccache', 'sccache.exe')
    LldLink      = Resolve-OptionalExecutable @('lld-link', 'lld-link.exe')
    RustLld      = Find-RustLld
    CargoNextest = Resolve-OptionalExecutable @('cargo-nextest', 'cargo-nextest.exe')
}

$lockName = Get-CheckWindowsLockName
$checkWindowsLock = $null
if (-not $PlanOnly) {
    $checkWindowsLock = Enter-CheckWindowsLock -Name $lockName -WaitSeconds $LockWaitSeconds
    Write-Host "已获取门禁互斥锁：$lockName（-LockWaitSeconds=$LockWaitSeconds）"
}
try {

$overallClock = [Diagnostics.Stopwatch]::StartNew()
$stageResults = [Collections.Generic.List[object]]::new()
function Add-StageResult([string]$Name, [double]$Seconds, [string]$Status = 'passed', [string]$Note = '') {
    $stageResults.Add([pscustomobject]@{
            Name    = $Name
            Seconds = $Seconds
            Status  = $Status
            Note    = $Note
        })
}

function Invoke-TimedStage {
    param(
        [string]$Name,
        [scriptblock]$Body,
        [string]$Note = ''
    )
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $failure = $null
    try {
        & $Body
    } catch {
        $failure = $_
    }
    $clock.Stop()
    $status = if ($null -eq $failure) { 'passed' } else { 'failed' }
    Add-StageResult -Name $Name -Seconds $clock.Elapsed.TotalSeconds -Status $status -Note $Note
    if ($null -ne $failure) {
        throw $failure
    }
}

function Write-StageSummary {
    $overallClock.Stop()
    Write-Host ''
    Write-Host '阶段耗时汇总'
    $total = 0.0
    foreach ($row in $stageResults) {
        $total += $row.Seconds
        $status = if ($row.Status -eq 'passed') { '通过' } else { '失败' }
        $note = if ([string]::IsNullOrWhiteSpace($row.Note)) { '' } else { "  $($row.Note)" }
        Write-Host ("  {0,-28} {1,9}  {2}{3}" -f $row.Name, (Format-StageSeconds $row.Seconds), $status, $note)
    }
    if ($stageResults.Count -eq 0) {
        Write-Host '  （没有已记录的阶段）'
    }
    $wall = $overallClock.Elapsed.TotalSeconds
    Write-Host ("  {0,-28} {1,9}  墙钟总计（阶段串行合计 {2}）" -f '总计', (Format-StageSeconds $wall), (Format-StageSeconds $total))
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
                        Thread.Sleep(2000);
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

function Clear-CaptureUiTempTests {
    $repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
    foreach ($directory in @(
            $repoRoot,
            (Join-Path $repoRoot '.windows'),
            (Join-Path $repoRoot 'tests/.fixture'),
            (Join-Path $repoRoot 'tests/.fixture/.windows'))) {
        if (-not (Test-Path -LiteralPath $directory -PathType Container)) { continue }
        foreach ($pattern in @('_capture_ui_*.test.tsx', '_capture_ui_*.test.ts', '_capture_fixture_*.test.tsx', '_capture_fixture_*.test.ts')) {
            Get-ChildItem -LiteralPath $directory -File -Filter $pattern -ErrorAction SilentlyContinue | ForEach-Object {
                Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue
            }
        }
    }
}

function Invoke-HiddenWindowsTests {
    $repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
    $envNames = @(
        'GENSHIN_GO_DATA_DIR', 'APPDATA', 'GENSHIN_GO_PLUGIN_CATALOG', 'GENSHIN_GO_GAME_DATA',
        'GENSHIN_GO_ENCYCLOPEDIA', 'GENSHIN_GO_ENCYCLOPEDIA_URL', 'GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH',
        'GENSHIN_GO_IMAGE_CACHE_ORIGIN', 'GENSHIN_GO_CAPTURE_FIXTURE', 'GENSHIN_GO_APP_UPDATE_AUTO_CHECK',
        'GENSHIN_GO_APP_UPDATE_URL', 'GENSHIN_GO_APP_UPDATE_APPLY', 'GENSHIN_GO_WISH_CACHE_FILE',
        'GENSHIN_GO_WISH_API_URL', 'NSH_APP_DIR', 'CARGO_TARGET_DIR'
    )
    $savedEnv = @{}
    foreach ($name in $envNames) {
        $savedEnv[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
    }
    $createdDirs = [Collections.Generic.List[string]]::new()
    $fixtureServer = $null
    $setEnv = {
        param([string]$Name, [AllowNull()][object]$Value)
        if ($null -eq $Value) {
            Remove-Item -LiteralPath "Env:$Name" -ErrorAction SilentlyContinue
        } else {
            [Environment]::SetEnvironmentVariable($Name, [string]$Value, 'Process')
        }
    }
    try {
        Clear-CaptureUiTempTests
        $rootWindowsDir = Join-Path $repoRoot '.windows'
        if (Test-Path -LiteralPath $rootWindowsDir -PathType Container) {
            $files = @(Get-ChildItem -LiteralPath $rootWindowsDir -File |
                    Where-Object { $_.Name -match '\.test\.tsx?$' -and $_.Name -notmatch '^_capture_' } |
                    Sort-Object Name)
            if ($files.Count -gt 0) {
                Write-Host "隐藏 Windows 测试（根 .windows，$($files.Count) 个文件，逐文件隔离串行）"
                $rootManifest = Get-Content -LiteralPath (Join-Path $repoRoot 'nsh.json') -Raw -Encoding UTF8 | ConvertFrom-Json
                $fixtureBodies = New-LoopbackFixtureBodies $encyclopedia ([string]$rootManifest.id) ([string]$rootManifest.version)
                & $setEnv 'GENSHIN_GO_PLUGIN_CATALOG' ([IO.Path]::GetFullPath($pluginCatalog))
                & $setEnv 'GENSHIN_GO_GAME_DATA' ([IO.Path]::GetFullPath($gameData))
                & $setEnv 'GENSHIN_GO_ENCYCLOPEDIA' $null
                & $setEnv 'GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH' 'off'
                & $setEnv 'GENSHIN_GO_IMAGE_CACHE_ORIGIN' ''
                & $setEnv 'GENSHIN_GO_CAPTURE_FIXTURE' ([IO.Path]::GetFullPath($captureFixture))
                & $setEnv 'GENSHIN_GO_APP_UPDATE_AUTO_CHECK' 'off'
                & $setEnv 'GENSHIN_GO_APP_UPDATE_APPLY' 'noop'
                & $setEnv 'GENSHIN_GO_WISH_CACHE_FILE' ([IO.Path]::GetFullPath($wishCacheFile))
                & $setEnv 'NSH_APP_DIR' $repoRoot
                $seededRootFiles = @('playtime-dialog.test.tsx', 'settings-clear-cache.test.tsx')
                foreach ($file in $files) {
                    $dataDir = New-CheckTempDirectory 'genshin-go-hidden-root-data-'
                    $roamDir = New-CheckTempDirectory 'genshin-go-hidden-root-appdata-'
                    $createdDirs.Add($dataDir)
                    $createdDirs.Add($roamDir)
                    if ($seededRootFiles -contains $file.Name) {
                        Push-Location $repoRoot
                        try {
                            cargo run --locked -p genshin-go-workbench --features fixture --example seed_ui_fixture -- $dataDir
                            if ($LASTEXITCODE -ne 0) { throw "隐藏 Windows 测试预置 seed_ui_fixture 失败（$($file.Name)，退出码 $LASTEXITCODE）；修复：确认 .windows 预置用例仍匹配当前界面契约（见 docs/agents/testing-seams.md）" }
                        } finally {
                            Pop-Location
                        }
                    }
                    & $setEnv 'GENSHIN_GO_DATA_DIR' $dataDir
                    & $setEnv 'APPDATA' $roamDir
                    $fileServer = $null
                    try {
                        $fileServer = [GenshinGoLoopbackFixture]::new($fixtureBodies.Encyclopedia, $fixtureBodies.Updates, $fixtureBodies.Asset, $fixtureBodies.Beta)
                        & $setEnv 'GENSHIN_GO_ENCYCLOPEDIA_URL' "$($fileServer.BaseUrl)/encyclopedia-v3.json"
                        & $setEnv 'GENSHIN_GO_APP_UPDATE_URL' "$($fileServer.BaseUrl)/latest.json"
                        & $setEnv 'GENSHIN_GO_WISH_API_URL' "$($fileServer.BaseUrl)/gacha_info/api/getGachaLog"
                        Push-Location $repoRoot
                        try {
                            nsh test ".windows/$($file.Name)" --target windows -j 1
                            if ($LASTEXITCODE -ne 0) { throw "隐藏 Windows 测试 .windows/$($file.Name) 失败（退出码 $LASTEXITCODE）；修复：按当前界面契约更新或删除重复过期用例，见 docs/agents/testing-seams.md" }
                        } finally {
                            Pop-Location
                        }
                    } finally {
                        if ($null -ne $fileServer) {
                            try { $fileServer.Dispose() } catch {}
                        }
                    }
                }
            }
        }
        $fixtureRoot = Join-Path $repoRoot 'tests/.fixture'
        $fixtureWindowsDir = Join-Path $fixtureRoot '.windows'
        if (Test-Path -LiteralPath $fixtureWindowsDir -PathType Container) {
            $files = @(Get-ChildItem -LiteralPath $fixtureWindowsDir -File |
                    Where-Object { $_.Name -match '\.test\.tsx?$' -and $_.Name -notmatch '^_capture_' } |
                    Sort-Object Name)
            if ($files.Count -gt 0) {
                Write-Host "隐藏 Windows 测试（tests/.fixture/.windows，$($files.Count) 个文件，逐文件隔离串行）"
                & $setEnv 'GENSHIN_GO_GAME_DATA' ([IO.Path]::GetFullPath($gameData))
                & $setEnv 'GENSHIN_GO_ENCYCLOPEDIA' ([IO.Path]::GetFullPath($encyclopedia))
                & $setEnv 'GENSHIN_GO_IMAGE_CACHE_ORIGIN' ''
                & $setEnv 'GENSHIN_GO_APP_UPDATE_AUTO_CHECK' 'off'
                foreach ($name in @(
                        'GENSHIN_GO_PLUGIN_CATALOG', 'GENSHIN_GO_ENCYCLOPEDIA_URL',
                        'GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH', 'GENSHIN_GO_CAPTURE_FIXTURE',
                        'GENSHIN_GO_APP_UPDATE_URL', 'GENSHIN_GO_APP_UPDATE_APPLY',
                        'GENSHIN_GO_WISH_CACHE_FILE', 'GENSHIN_GO_WISH_API_URL', 'NSH_APP_DIR')) {
                    & $setEnv $name $null
                }
                $projectTargetDir = Join-Path $repoRoot 'target'
                $fixtureOwnTargetDir = Join-Path $repoRoot 'tests/.fixture/target'
                $sharedFixtureTarget = [string]::IsNullOrWhiteSpace([Environment]::GetEnvironmentVariable('CARGO_TARGET_DIR', 'Process')) -and
                    -not (Test-Path -LiteralPath $fixtureOwnTargetDir -PathType Container)
                if ($sharedFixtureTarget) {
                    Write-Host '隐藏 Windows 夹具测试复用根项目 target/ 编译缓存'
                    & $setEnv 'CARGO_TARGET_DIR' $projectTargetDir
                }
                foreach ($file in $files) {
                    $dataDir = New-CheckTempDirectory 'genshin-go-hidden-fixture-data-'
                    $roamDir = New-CheckTempDirectory 'genshin-go-hidden-fixture-appdata-'
                    $createdDirs.Add($dataDir)
                    $createdDirs.Add($roamDir)
                    & $setEnv 'GENSHIN_GO_DATA_DIR' $dataDir
                    & $setEnv 'APPDATA' $roamDir
                    Push-Location $fixtureRoot
                    try {
                        nsh test ".windows/$($file.Name)" --target windows -j 1
                        if ($LASTEXITCODE -ne 0) { throw "隐藏 Windows 测试 tests/.fixture/.windows/$($file.Name) 失败（退出码 $LASTEXITCODE）；修复：按当前夹具契约更新用例，见 docs/agents/testing-seams.md" }
                    } finally {
                        Pop-Location
                    }
                }
            }
        }
    } finally {
        Clear-CaptureUiTempTests
        foreach ($name in $envNames) {
            $savedValue = $savedEnv[$name]
            if ($null -eq $savedValue) {
                Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue
            } else {
                [Environment]::SetEnvironmentVariable($name, [string]$savedValue, 'Process')
            }
        }
        if ($null -ne $fixtureServer) {
            try { $fixtureServer.Dispose() } catch {}
        }
        $cleanupErrors = [Collections.Generic.List[string]]::new()
        foreach ($directory in $createdDirs) {
            try { Remove-CheckTempDirectory $directory } catch { $cleanupErrors.Add($_.Exception.Message) }
        }
        if ($cleanupErrors.Count -gt 0) {
            throw "隐藏 Windows 测试清理临时目录失败：$($cleanupErrors -join '；')"
        }
    }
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
            $text = [regex]::Replace($text, '(?m)^\[check-windows-stage\][^\r\n]*(?:\r?\n)?', '')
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

function Import-IsolatedNshStageResults($Worker) {
    if ($null -eq $Worker) { return 0 }
    if (-not (Test-Path -LiteralPath $Worker.OutPath -PathType Leaf)) { return 0 }
    $encoding = [Text.UTF8Encoding]::new($false)
    $imported = 0
    foreach ($line in [IO.File]::ReadAllLines($Worker.OutPath, $encoding)) {
        if ($line -match '^\[check-windows-stage\]\s+(.+)\|([0-9.]+)\|(passed|failed)$') {
            Add-StageResult -Name $Matches[1] -Seconds ([double]$Matches[2]) -Status $Matches[3]
            $imported++
        }
    }
    return $imported
}

$suppressStageSummary = $false
$previousRustcWrapper = $env:RUSTC_WRAPPER
$previousCargoIncremental = $env:CARGO_INCREMENTAL
Push-Location (Join-Path $PSScriptRoot '..')
try {
    Write-Host ("本地工具链：sccache={0}；lld-link={1}；rust-lld={2}；cargo-nextest={3}" -f `
            $(if ($optionalTools.Sccache) { $optionalTools.Sccache } else { '未安装' }), `
            $(if ($optionalTools.LldLink) { $optionalTools.LldLink } else { '未安装' }), `
            $(if ($optionalTools.RustLld) { $optionalTools.RustLld } else { '未安装' }), `
            $(if ($optionalTools.CargoNextest) { $optionalTools.CargoNextest } else { '未安装' }))

    $scope = 'Full'
    $scopeReason = '显式全量模式'
    $scopeBase = ''
    $scopeFiles = @()
    if ($Changed) {
        $plan = Get-CheckChangePlan $BaseRef
        $scope = $plan.Scope
        $scopeReason = $plan.Reason
        $scopeBase = $plan.Base
        $scopeFiles = @($plan.Files)
        Write-Host "增量检查范围（-Changed）：$scope（基线 $scopeBase；$($scopeFiles.Count) 个改动文件）"
        Write-Host "  判定：$scopeReason"
        foreach ($file in @($scopeFiles | Select-Object -First 20)) {
            Write-Host "  - $file"
        }
        if ($scopeFiles.Count -gt 20) {
            Write-Host "  ... 另有 $($scopeFiles.Count - 20) 个改动文件"
        }
    }

    $runStatic = $false
    $runRust = $false
    $runScriptTests = $false
    $runNshStages = $false
    if ($Changed) {
        switch ($scope) {
            'UiOnly' {
                $runStatic = $true
                $runNshStages = $true
                Write-Host '  将运行：静态检查 + NSH 根项目与隔离夹具阶段；跳过 Rust Clippy / 单元测试与脚本离线自测'
            }
            'DocsScripts' {
                $runStatic = $true
                $runScriptTests = $true
                Write-Host '  将运行：静态检查 + 脚本离线自测；跳过 Rust Clippy / 单元测试与全部 NSH 阶段'
            }
            default {
                $runStatic = $true
                $runRust = $true
                $runScriptTests = $true
                $runNshStages = $true
                Write-Host '  将运行：全量阶段（安全回退）'
            }
        }
    } elseif ($OnlyNsh) {
        $runNshStages = $true
    } elseif ($Fast) {
        $runRust = $true
    } else {
        $runStatic = $true
        $runRust = $true
        $runScriptTests = $true
        $runNshStages = $true
    }

    if ($PlanOnly) {
        $suppressStageSummary = $true
        Write-Host '只打印范围计划（-PlanOnly），未执行任何构建或测试'
        $global:LASTEXITCODE = 0
        return
    }

    if ($OnlyWindowsTests) {
        Invoke-TimedStage -Name 'NSH 隐藏 Windows 测试' -Body {
            Invoke-HiddenWindowsTests
        }
        return
    }

    if ($UseSccache) {
        if (-not $optionalTools.Sccache) {
            throw '未找到 sccache（-UseSccache 需要本机安装）；安装方式见 docs/performance/sccache.md'
        }
        $env:RUSTC_WRAPPER = $optionalTools.Sccache
        if (-not $env:CARGO_INCREMENTAL) { $env:CARGO_INCREMENTAL = '0' }
        Write-Host "已启用 sccache：$($optionalTools.Sccache)（CARGO_INCREMENTAL=$($env:CARGO_INCREMENTAL)）"
    }

    if ($runStatic) {
        Invoke-TimedStage -Name '静态检查' -Body {
            & "$PSScriptRoot/check-static.ps1"
        }
    }

    if ($runRust) {
        Invoke-TimedStage -Name 'Rust Clippy' -Body {
            Write-Host 'Rust Clippy 检查'
            cargo clippy --locked --workspace --all-targets -- -D warnings
            if ($LASTEXITCODE -ne 0) { throw "cargo clippy --locked --workspace --all-targets -- -D warnings 失败（退出码 $LASTEXITCODE）" }
        }
        Invoke-TimedStage -Name 'Rust 单元测试' -Body {
            Write-Host 'Rust 单元测试'
            cargo test --locked --lib
            if ($LASTEXITCODE -ne 0) { throw "cargo test --locked --lib 失败（退出码 $LASTEXITCODE）" }
        }
    }
    if ($runScriptTests) {
        Invoke-TimedStage -Name '静态门禁文案规则离线自测' -Body {
            Write-Host '静态门禁玩家文案规则离线自测'
            ./scripts/check-static.ps1 -SelfTest
            if ($LASTEXITCODE -ne 0) { throw "静态门禁玩家文案规则离线自测失败（退出码 $LASTEXITCODE）" }
        }
        Invoke-TimedStage -Name 'Seam 与死代码守卫离线自测' -Body {
            Write-Host 'Seam 与死代码守卫离线自测'
            ./scripts/check-seams.ps1 -SelfTest
            if ($LASTEXITCODE -ne 0) { throw "Seam 守卫离线自测失败（退出码 $LASTEXITCODE）" }
            ./scripts/check-dead-code.ps1 -SelfTest
            if ($LASTEXITCODE -ne 0) { throw "死代码守卫离线自测失败（退出码 $LASTEXITCODE）" }
        }
        Invoke-TimedStage -Name 'Issue 同步脚本离线测试' -Body {
            Write-Host 'Issue 同步脚本离线测试'
            ./docs/specs/test-launcher-ticket-sync.ps1
            if ($LASTEXITCODE -ne 0) { throw "Issue 同步脚本离线测试失败（退出码 $LASTEXITCODE）" }
        }
        Invoke-TimedStage -Name '通用子任务发布脚本离线测试' -Body {
            Write-Host '通用子任务发布脚本离线测试'
            ./scripts/test-publish-subissues.ps1
            if ($LASTEXITCODE -ne 0) { throw "通用子任务发布脚本离线测试失败（退出码 $LASTEXITCODE）" }
        }
        Invoke-TimedStage -Name '开发隔离启动脚本自测' -Body {
            Write-Host '开发隔离启动脚本自测'
            ./scripts/test-dev-launch.ps1
            if ($LASTEXITCODE -ne 0) { throw "开发隔离启动脚本自测失败（退出码 $LASTEXITCODE）" }
        }
        Invoke-TimedStage -Name '游戏数据更新脚本离线自测' -Body {
            Write-Host '每日游戏数据更新脚本离线自测'
            ./scripts/update-game-data.ps1 -SelfTest
            if ($LASTEXITCODE -ne 0) { throw "每日游戏数据更新脚本离线自测失败（退出码 $LASTEXITCODE）" }
        }
        Invoke-TimedStage -Name '体验版版本判定离线自测' -Body {
            Write-Host '体验版版本解析与发布判定离线自测'
            ./scripts/resolve-app-beta-version.ps1 -SelfTest
            if ($LASTEXITCODE -ne 0) { throw "体验版版本解析与发布判定离线自测失败（退出码 $LASTEXITCODE）" }
        }
        Invoke-TimedStage -Name 'check-windows 范围分类自测' -Body {
            Write-Host 'check-windows 增量范围分类离线自测'
            ./scripts/check-windows.ps1 -SelfTest
            if ($LASTEXITCODE -ne 0) { throw "check-windows 增量范围分类离线自测失败（退出码 $LASTEXITCODE）" }
        }
        Invoke-TimedStage -Name '资料包发布脚本离线自测' -Body {
            Write-Host '资料包发布脚本仓库资产组装离线自测'
            ./scripts/publish-encyclopedia-v3.ps1 -SelfTest
            if ($LASTEXITCODE -ne 0) { throw "资料包发布脚本仓库资产组装离线自测失败（退出码 $LASTEXITCODE）" }
        }
    }

    if ($Fast) {
        Write-Host '快速检查通过：Rust Clippy 与 cargo test --lib；NSH、静态与脚本离线阶段未运行'
        Write-Host '合并前请运行全量 ./scripts/check-windows.ps1'
        return
    }
    if (-not $runNshStages) {
        Write-Host "增量检查通过（-Changed，范围 $scope）：静态检查与脚本离线自测通过；Rust 与 NSH 阶段按改动面跳过"
        return
    }

    if (-not (Get-Command nsh -ErrorAction SilentlyContinue)) {
        throw '未找到 nsh（预期位于 PATH，如 %LOCALAPPDATA%\nsh\bin）；若当前在受限环境运行，请确认外部工具访问权限后重试'
    }

    $useParallelNsh = (-not $SerialNsh) -and [string]::IsNullOrWhiteSpace($Filter)
    if ($ParallelNsh -and -not $useParallelNsh) {
        Write-Host '参数 -ParallelNsh 与 -Filter 同用：带 -Filter 时只运行根项目并跳过隔离夹具，因此不并行，按单路径串行执行'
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
            $projectTargetDir = Join-Path $repositoryRoot 'target'
            $fixtureOwnTargetDir = Join-Path $repositoryRoot 'tests/.fixture/target'
            $sharedFixtureTarget = $false
            if ([string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR) -and
                -not (Test-Path -LiteralPath $fixtureOwnTargetDir -PathType Container)) {
                $sharedFixtureTarget = $true
            }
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
            if ($sharedFixtureTarget) {
                $fixtureEnvironment.CARGO_TARGET_DIR = $projectTargetDir
            }
            Write-Host '并行 NSH 模式（默认；可用 -SerialNsh 强制串行）：同时运行 NSH 根项目与隔离夹具的检查及测试'
            if ($sharedFixtureTarget) {
                Write-Host '  隔离夹具复用根项目 target/ 编译缓存（未创建 tests/.fixture/target；Cargo 构建锁协调编译，测试并行执行）'
            }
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
            $importedRoot = Import-IsolatedNshStageResults $rootWorker
            $importedFixture = Import-IsolatedNshStageResults $fixtureWorker
            if ($importedRoot -eq 0 -and $null -ne $rootWorker) {
                Add-StageResult -Name 'NSH 根项目（并行）' -Seconds $rootWorker.Duration.TotalSeconds -Status $(if ($rootWorker.ExitCode -eq 0) { 'passed' } else { 'failed' })
            }
            if ($importedFixture -eq 0 -and $null -ne $fixtureWorker) {
                Add-StageResult -Name 'NSH 隔离夹具（并行）' -Seconds $fixtureWorker.Duration.TotalSeconds -Status $(if ($fixtureWorker.ExitCode -eq 0) { 'passed' } else { 'failed' })
            }
            if ($sharedFixtureTarget) {
                foreach ($row in $stageResults) {
                    if ($row.Name -like 'NSH 隔离夹具*' -and [string]::IsNullOrWhiteSpace($row.Note)) {
                        $row.Note = '复用根项目 target/ 编译缓存'
                    }
                }
            }
            $failedStages = [Collections.Generic.List[string]]::new()
            if ($rootWorker.ExitCode -eq 0) {
                $rootDatabases = @(Get-ChildItem -LiteralPath $parallelRootDataDir -Filter 'launcher.sqlite3' -File -Recurse -ErrorAction SilentlyContinue)
                if ($rootDatabases.Count -eq 0) {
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
        Write-Host '并行 NSH 检查及测试全部通过（可用 -SerialNsh 强制串行）'
    } else {
        Write-Host 'NSH 根项目检查及测试'
        $fixtureServer = $null
        $createdDirectory = $null
        $rootRoamingDir = $null
        try {
            $createdDirectory = New-Item -ItemType Directory -Path $testData
            $rootRoamingDir = New-CheckTempDirectory 'genshin-go-check-appdata-root-'
            $env:APPDATA = $rootRoamingDir
            Invoke-TimedStage -Name 'NSH 根项目 nsh check' -Body {
                nsh check
                if ($LASTEXITCODE -ne 0) { throw "nsh check 失败（退出码 $LASTEXITCODE）" }
            }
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
                Invoke-TimedStage -Name 'NSH 根项目 nsh test' -Body {
                    # 根项目测试文件各自使用独立的 GENSHIN_GO_DATA_DIR，避免并发或前序文件遗留 UID/数据库状态。
                    $testFiles = @(Get-ChildItem -LiteralPath . -File | Where-Object { $_.Name -match '\.test\.tsx?$' } | Sort-Object Name)
                    if ($testFiles.Count -eq 0) { throw '未找到根项目测试文件' }
                    foreach ($testFile in $testFiles) {
                        $fileDataDir = Join-Path $testData ('case-' + [IO.Path]::GetFileNameWithoutExtension($testFile.Name))
                        New-Item -ItemType Directory -Path $fileDataDir -Force | Out-Null
                        $env:GENSHIN_GO_DATA_DIR = $fileDataDir
                        nsh test $testFile.Name -j 1
                        if ($LASTEXITCODE -ne 0) { throw "nsh test $($testFile.Name) 失败（退出码 $LASTEXITCODE）" }
                    }
                }
                $rootDatabases = @(Get-ChildItem -LiteralPath $testData -Filter 'launcher.sqlite3' -File -Recurse -ErrorAction SilentlyContinue)
                if ($rootDatabases.Count -eq 0) {
                    throw 'NSH 根组件测试未在临时应用数据目录创建数据库'
                }
            } else {
                Invoke-TimedStage -Name 'NSH 根项目 nsh test（Filter）' -Body {
                    $rootFilter = $Filter
                    $testFiles = @(Get-ChildItem -LiteralPath . -File | Where-Object { $_.Name -match '\.test\.tsx?$' } | Sort-Object Name)
                    if ($testFiles.Count -eq 0) { throw '未找到根项目测试文件' }
                    foreach ($testFile in $testFiles) {
                        $fileDataDir = Join-Path $testData ('filter-' + [IO.Path]::GetFileNameWithoutExtension($testFile.Name))
                        New-Item -ItemType Directory -Path $fileDataDir -Force | Out-Null
                        $env:GENSHIN_GO_DATA_DIR = $fileDataDir
                        nsh test $testFile.Name --filter $rootFilter -j 1
                        if ($LASTEXITCODE -ne 0) { throw "nsh test $($testFile.Name) --filter 失败（退出码 $LASTEXITCODE）" }
                    }
                }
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
            $previousFixtureTargetDir = $env:CARGO_TARGET_DIR
            $fixtureRoamingDir = $null
            $fixtureDataDir = $null
            $repositoryRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
            $projectTargetDir = Join-Path $repositoryRoot 'target'
            $fixtureOwnTargetDir = Join-Path $repositoryRoot 'tests/.fixture/target'
            $sharedFixtureTarget = $false
            if ([string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR) -and
                -not (Test-Path -LiteralPath $fixtureOwnTargetDir -PathType Container)) {
                $sharedFixtureTarget = $true
            }
            $fixtureTargetNote = if ($sharedFixtureTarget) { '复用根项目 target/ 编译缓存' } else { '' }
            Push-Location tests/.fixture
            try {
                if ($sharedFixtureTarget) {
                    Write-Host 'NSH 隔离夹具检查及测试（复用根项目 target/ 编译缓存，串行模式无并发构建锁）'
                    $env:CARGO_TARGET_DIR = $projectTargetDir
                } else {
                    Write-Host 'NSH 隔离夹具检查及测试'
                }
                $fixtureRoamingDir = New-CheckTempDirectory 'genshin-go-check-appdata-fixture-'
                $env:APPDATA = $fixtureRoamingDir
                $fixtureDataDir = New-CheckTempDirectory 'genshin-go-check-fixture-data-'
                $env:GENSHIN_GO_DATA_DIR = $fixtureDataDir
                # 隔离夹具同样走内置抓包解码，指向仓库数据表快照以免联网。
                $env:GENSHIN_GO_GAME_DATA = [IO.Path]::GetFullPath($gameData)
                $env:GENSHIN_GO_ENCYCLOPEDIA = [IO.Path]::GetFullPath($encyclopedia)
                $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = ''
                $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = 'off'
                Invoke-TimedStage -Name 'NSH 隔离夹具 nsh check' -Note $fixtureTargetNote -Body {
                    nsh check
                    if ($LASTEXITCODE -ne 0) { throw "nsh check 失败（退出码 $LASTEXITCODE）" }
                }
                Invoke-TimedStage -Name 'NSH 隔离夹具 nsh test' -Note $fixtureTargetNote -Body {
                    nsh test
                    if ($LASTEXITCODE -ne 0) { throw "nsh test 失败（退出码 $LASTEXITCODE）" }
                }
            } finally {
                $env:GENSHIN_GO_GAME_DATA = $previousFixtureGameData
                $env:GENSHIN_GO_ENCYCLOPEDIA = $previousFixtureEncyclopedia
                $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = $previousFixtureImageCacheOrigin
                $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = $previousFixtureAppUpdateAutoCheck
                $env:APPDATA = $previousFixtureAppData
                $env:GENSHIN_GO_DATA_DIR = $previousFixtureDataDir
                if ($null -eq $previousFixtureTargetDir) {
                    Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
                } else {
                    $env:CARGO_TARGET_DIR = $previousFixtureTargetDir
                }
                Pop-Location
                Remove-CheckTempDirectory $fixtureRoamingDir
                Remove-CheckTempDirectory $fixtureDataDir
            }
        }
    }
    if ([string]::IsNullOrWhiteSpace($Filter)) {
        Invoke-TimedStage -Name 'NSH 隐藏 Windows 测试' -Body {
            Invoke-HiddenWindowsTests
        }
    }
} finally {
    Pop-Location
    if ($null -eq $previousRustcWrapper) {
        Remove-Item Env:RUSTC_WRAPPER -ErrorAction SilentlyContinue
    } else {
        $env:RUSTC_WRAPPER = $previousRustcWrapper
    }
    if ($null -eq $previousCargoIncremental) {
        Remove-Item Env:CARGO_INCREMENTAL -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_INCREMENTAL = $previousCargoIncremental
    }
    if (-not $suppressStageSummary) {
        Write-StageSummary
    }
}
} finally {
    if ($null -ne $checkWindowsLock) {
        Exit-CheckWindowsLock -Mutex $checkWindowsLock
        $checkWindowsLock = $null
    }
}
