#requires -Version 7.2
<#
.SYNOPSIS
    构建 Genshin-Go 的 Windows 按用户安装器（NSIS setup.exe）。

.DESCRIPTION
    输入是 `nsh package --target windows` 产出的 `Genshin-Go/` 目录（脚本也接受它的
    父目录），输出 `Genshin-Go-Setup-<version>.exe`。版本与 build 默认取 `nsh.json`
    的单一事实源，并强制与包内 `nsh/app.json` 一致，保证安装器 DisplayVersion 与
    关于页版本相同。

    安装器按用户安装到 `%LOCALAPPDATA%\Programs\Genshin-Go`，不请求管理员权限；
    用户数据仍在 `%LOCALAPPDATA%\Genshin-Go`。详见 docs/app-installer.md。

    需要 NSIS 3。脚本不联网、不下载工具：优先用 -NsisPath，其次环境变量
    NSIS_PATH，再按注册表与常见安装位置查找 makensis.exe。

.EXAMPLE
    ./scripts/package-nightly.ps1 -ZipPath nightly.zip
    # 解压后：
    ./scripts/build-installer.ps1 -AppDir ./nightly/Genshin-Go -OutputPath ./Genshin-Go-Setup-1.0.0.exe
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$AppDir,
    [Parameter(Mandatory = $true)]
    [string]$OutputPath,
    [string]$Version,
    [int]$Build,
    [string]$NsisPath,
    [string]$ChecksumPath
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$repository = Split-Path -Parent $PSScriptRoot
$manifestPath = Join-Path $repository 'nsh.json'
$nsiPath = Join-Path $repository 'installer' 'Genshin-Go.nsi'

if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
    throw "未找到 nsh.json：$manifestPath"
}
if (-not (Test-Path -LiteralPath $nsiPath -PathType Leaf)) {
    throw "未找到安装器脚本：$nsiPath"
}

$manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
if ([string]::IsNullOrWhiteSpace($Version)) { $Version = [string]$manifest.version }
if ($Build -le 0) { $Build = [int]$manifest.build }

. (Join-Path $PSScriptRoot 'semver.ps1')
Assert-SemVer -Version $Version
if ($Build -lt 1 -or $Build -gt 65535) {
    throw "nsh.json build 必须在 1..65535 之间才能写入 exe 版本资源：$Build"
}

$semverParts = ($Version -split '-', 2)[0].Split('.')
foreach ($part in $semverParts) {
    if ([long]$part -gt 65535) {
        throw "版本号 $Version 的数字段超过 65535，无法写入 exe 版本资源"
    }
}
$fileVersion = '{0}.{1}.{2}.{3}' -f $semverParts[0], $semverParts[1], $semverParts[2], $Build

# `nsh package` writes an output root holding Genshin-Go/; accept either that
# root or the app directory itself.
$appRoot = [IO.Path]::GetFullPath($AppDir)
if (Test-Path -LiteralPath (Join-Path $appRoot 'Genshin-Go.exe') -PathType Leaf) {
    $appSource = $appRoot
} elseif (Test-Path -LiteralPath (Join-Path $appRoot 'Genshin-Go' 'Genshin-Go.exe') -PathType Leaf) {
    $appSource = Join-Path $appRoot 'Genshin-Go'
} else {
    throw "AppDir 下没有 Genshin-Go/Genshin-Go.exe：$appRoot"
}

$required = @(
    'Genshin-Go.exe',
    'nsh\app.json',
    'nsh\assets\nsh-updater.json',
    'GenshinGoAgent\GenshinGoAgent.dll'
)
foreach ($relative in $required) {
    $candidate = Join-Path $appSource $relative
    if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) {
        throw "安装内容缺少 $relative（先运行 nsh package 与 scripts/build-agent.ps1）：$appSource"
    }
}

$appInfo = Get-Content -LiteralPath (Join-Path $appSource 'nsh\app.json') -Raw -Encoding UTF8 | ConvertFrom-Json
if ([string]$appInfo.id -ne [string]$manifest.id) {
    throw "包内 app.json 的 id（$($appInfo.id)）与 nsh.json（$($manifest.id)）不一致"
}
if ([string]$appInfo.version -ne $Version) {
    throw "包内 app.json 的版本（$($appInfo.version)）与要构建的安装器版本（$Version）不一致；先运行 scripts/set-version.ps1"
}

function Resolve-Makensis {
    param([string]$Explicit)

    $candidates = [Collections.Generic.List[string]]::new()
    if (-not [string]::IsNullOrWhiteSpace($Explicit)) { $candidates.Add($Explicit) }
    if (-not [string]::IsNullOrWhiteSpace($env:NSIS_PATH)) { $candidates.Add($env:NSIS_PATH) }

    foreach ($key in @('HKLM:\SOFTWARE\WOW6432Node\NSIS', 'HKLM:\SOFTWARE\NSIS', 'HKCU:\SOFTWARE\NSIS')) {
        if (Test-Path -LiteralPath $key) {
            $installDir = (Get-ItemProperty -LiteralPath $key -Name InstallDir -ErrorAction SilentlyContinue).InstallDir
            if (-not [string]::IsNullOrWhiteSpace($installDir)) {
                $candidates.Add((Join-Path $installDir 'makensis.exe'))
            }
        }
    }
    foreach ($root in @(${env:ProgramFiles(x86)}, $env:ProgramFiles)) {
        if (-not [string]::IsNullOrWhiteSpace($root)) {
            $candidates.Add((Join-Path $root 'NSIS\makensis.exe'))
        }
    }
    if (-not [string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        $candidates.Add((Join-Path $env:LOCALAPPDATA 'Programs\nsis\makensis.exe'))
    }

    foreach ($candidate in $candidates) {
        if ([string]::IsNullOrWhiteSpace($candidate)) { continue }
        $resolved = [IO.Path]::GetFullPath($candidate)
        if (Test-Path -LiteralPath $resolved -PathType Leaf) { return $resolved }
        if (Test-Path -LiteralPath $resolved -PathType Container) {
            $nested = Join-Path $resolved 'makensis.exe'
            if (Test-Path -LiteralPath $nested -PathType Leaf) { return $nested }
        }
    }
    throw @"
未找到 makensis.exe（需要 NSIS 3）。脚本不会自动联网下载工具，请任选一种方式安装固定版本：

  choco install nsis --version=3.13.0 --no-progress -y

或解压官方 nsis-3.13.zip（SHA-256 A6962E059BB512A751911CC5015BF5FDE991C3EAFADDFB6DEE0D6AD4DA3B68AD）
后把 makensis.exe 的路径传给 -NsisPath。默认查找顺序：-NsisPath、NSIS_PATH、
注册表 NSIS InstallDir、%ProgramFiles(x86)%\NSIS、%ProgramFiles%\NSIS、%LOCALAPPDATA%\Programs\nsis。
"@
}

$makensis = Resolve-Makensis -Explicit $NsisPath
$nsisVersion = (& $makensis -VERSION | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw "makensis -VERSION 失败（退出码 $LASTEXITCODE）" }
if ($nsisVersion -notmatch '^v3\.') {
    throw "需要 NSIS 3，当前为 $nsisVersion：$makensis"
}

$output = [IO.Path]::GetFullPath($OutputPath)
$outputDirectory = Split-Path -Parent $output
if (-not (Test-Path -LiteralPath $outputDirectory -PathType Container)) {
    New-Item -ItemType Directory -Path $outputDirectory -Force | Out-Null
}
if (Test-Path -LiteralPath $output -PathType Leaf) { Remove-Item -LiteralPath $output -Force }

$icon = Join-Path $repository 'docs' 'design' 'icons' 'app-icon.ico'
if (-not (Test-Path -LiteralPath $icon -PathType Leaf)) { $icon = $null }

$defines = @(
    "/DAPP_VERSION=$Version",
    "/DAPP_BUILD=$Build",
    "/DAPP_FILE_VERSION=$fileVersion",
    "/DAPP_SOURCE=$appSource",
    "/DAPP_OUT=$output"
)
if ($null -ne $icon) { $defines += "/DAPP_ICON=$icon" }

Write-Host "构建安装器：$Version（build $Build，$nsisVersion）"
Write-Host "  程序目录：$appSource"
Write-Host "  输出：$output"
& $makensis /INPUTCHARSET UTF8 @defines $nsiPath
if ($LASTEXITCODE -ne 0) { throw "makensis 失败（退出码 $LASTEXITCODE）" }
if (-not (Test-Path -LiteralPath $output -PathType Leaf)) {
    throw "makensis 没有生成安装器：$output"
}

$built = Get-Item -LiteralPath $output
$versionInfo = $built.VersionInfo
if ([string]$versionInfo.ProductVersion -ne $Version) {
    throw "安装器 ProductVersion（$($versionInfo.ProductVersion)）与 $Version 不一致"
}
if ([string]$versionInfo.FileVersion -ne $fileVersion) {
    throw "安装器 FileVersion（$($versionInfo.FileVersion)）与 $fileVersion 不一致"
}
if ($built.Length -lt 1MB) {
    throw "安装器体积异常（$($built.Length) 字节），可能没有打包程序文件"
}

$sha256 = (Get-FileHash -LiteralPath $output -Algorithm SHA256).Hash.ToLowerInvariant()
if (-not [string]::IsNullOrWhiteSpace($ChecksumPath)) {
    $checksumFile = [IO.Path]::GetFullPath($ChecksumPath)
    $checksumDirectory = Split-Path -Parent $checksumFile
    if (-not (Test-Path -LiteralPath $checksumDirectory -PathType Container)) {
        New-Item -ItemType Directory -Path $checksumDirectory -Force | Out-Null
    }
    $line = "$sha256  $($built.Name)`n"
    [IO.File]::WriteAllText($checksumFile, $line, [Text.UTF8Encoding]::new($false))
    Write-Host "校验和：$checksumFile"
}

$sizeMiB = [Math]::Round($built.Length / 1MB, 2)
Write-Host "已生成 $output（$sizeMiB MiB）"
Write-Host "SHA-256 $sha256"
