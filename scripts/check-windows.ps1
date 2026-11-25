#requires -Version 7.2
param(
    [switch]$OnlyNsh,
    [string]$Filter
)

$ErrorActionPreference = 'Stop'

$tempRoot = [IO.Path]::TrimEndingDirectorySeparator((Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName)
$testData = Join-Path $tempRoot ('genshin-go-check-' + [guid]::NewGuid())
$previousDataDir = $env:GENSHIN_GO_DATA_DIR

Push-Location (Join-Path $PSScriptRoot '..')
try {
    if (-not $OnlyNsh) {
        Write-Host 'Rust 格式检查'
        cargo fmt --check
        if ($LASTEXITCODE -ne 0) { throw "cargo fmt --check 失败（退出码 $LASTEXITCODE）" }

        Write-Host '零宽字符检查'
        $zeroWidthPattern = '\\u\{200[BbCcDd]\}|[\u200B\u200C\u200D]'
        $zeroWidthHits = Get-ChildItem src -Recurse -File -Filter '*.rs' |
            Select-String -Pattern $zeroWidthPattern
        if ($zeroWidthHits) {
            $zeroWidthHits | ForEach-Object { Write-Host "$($_.Path):$($_.LineNumber): $($_.Line.Trim())" }
            throw '检测到源码包含零宽字符（\u{200B}-\u{200D}）'
        }

        Write-Host 'Rust Clippy 检查'
        cargo clippy --locked --workspace --all-targets -- -D warnings
        if ($LASTEXITCODE -ne 0) { throw "cargo clippy --locked --workspace --all-targets -- -D warnings 失败（退出码 $LASTEXITCODE）" }
        Write-Host 'Rust 单元测试'
        cargo test --locked --lib
        if ($LASTEXITCODE -ne 0) { throw "cargo test --locked --lib 失败（退出码 $LASTEXITCODE）" }
        Write-Host 'Issue 同步脚本离线测试'
        ./docs/specs/test-launcher-ticket-sync.ps1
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
        Push-Location tests/.fixture
        try {
            Write-Host 'NSH 隔离夹具检查及测试'
            nsh check
            if ($LASTEXITCODE -ne 0) { throw "nsh check 失败（退出码 $LASTEXITCODE）" }
            nsh test
            if ($LASTEXITCODE -ne 0) { throw "nsh test 失败（退出码 $LASTEXITCODE）" }
        } finally {
            Pop-Location
        }
    }
} finally {
    Pop-Location
}
