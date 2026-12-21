#requires -Version 7.2
<#
.SYNOPSIS
    用 `nsh package` 生成的 Inno Setup 脚本构建 Genshin-Go 的 Windows 按用户安装器。

.DESCRIPTION
    `nsh package --target windows` 写出程序目录、便携 zip、`Genshin-Go.iss`，并在
    装有 Inno Setup 6 时顺带编译一个 `<Name>-setup.exe`。那个 setup 在
    `scripts/build-agent.ps1` 之前生成，不含 `GenshinGoAgent/`；发布流程必须先把
    代理放进程序目录，再用同一份 `.iss` 调用本脚本重新编译，输出
    `Genshin-Go-Setup-<version>.exe`。

    安装器按用户安装到 `%LOCALAPPDATA%\Programs\Genshin-Go`，不请求管理员权限；
    用户数据仍在 `%LOCALAPPDATA%\Genshin-Go`。安装、覆盖升级与默认卸载都不改动它。
    脚本会给生成的 `.iss` 打有锚点的兼容补丁（升级清理代理目录、运行中安装/卸载
    探测、卸载整个程序目录与 /DELETEUSERDATA、中文界面），锚点缺失时构建失败。
    详见 docs/app-installer.md。

    需要 Inno Setup 6（CI 与验收固定 6.7.3）。脚本不联网、不下载工具：优先用
    -IsccPath，其次环境变量 INNO_SETUP_PATH、注册表卸载项（Inno Setup 6_is1）、
    %LOCALAPPDATA%\Programs\Inno Setup 6、%ProgramFiles%\Inno Setup 6。

.EXAMPLE
    ./scripts/package-nightly.ps1 -ZipPath nightly.zip
    # 解压后（程序目录已含 GenshinGoAgent/）：
    ./scripts/build-installer.ps1 `
        -AppDir ./nightly/Genshin-Go `
        -IssPath ./nightly/Genshin-Go.iss `
        -OutputPath ./Genshin-Go-Setup-1.0.0.exe
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$AppDir,
    [Parameter(Mandatory = $true)]
    [string]$OutputPath,
    [string]$IssPath,
    [string]$Version,
    [string]$IsccPath,
    [string]$ChecksumPath
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$repository = Split-Path -Parent $PSScriptRoot
$manifestPath = Join-Path $repository 'nsh.json'

if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
    throw "未找到 nsh.json：$manifestPath"
}

$manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
if ([string]::IsNullOrWhiteSpace($Version)) { $Version = [string]$manifest.version }

. (Join-Path $PSScriptRoot 'semver.ps1')
. (Join-Path $PSScriptRoot 'package-layout.ps1')
Assert-SemVer -Version $Version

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

foreach ($relative in $PackageLayoutRequiredFiles.Values) {
    $candidate = Join-Path $appSource $relative
    if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) {
        $display = $relative.Replace('/', [IO.Path]::DirectorySeparatorChar)
        throw "安装内容缺少 $display（先运行 nsh package 与 scripts/build-agent.ps1）：$appSource"
    }
}

$appInfo = Get-Content -LiteralPath (Join-Path $appSource 'nsh\app.json') -Raw -Encoding UTF8 | ConvertFrom-Json
if ([string]$appInfo.id -ne [string]$manifest.id) {
    throw "包内 app.json 的 id（$($appInfo.id)）与 nsh.json（$($manifest.id)）不一致"
}
if ([string]$appInfo.version -ne $Version) {
    throw "包内 app.json 的版本（$($appInfo.version)）与要构建的安装器版本（$Version）不一致；先运行 scripts/set-version.ps1"
}
$updaterInfo = Get-Content -LiteralPath (Join-Path $appSource 'nsh\assets\nsh-updater.json') -Raw -Encoding UTF8 | ConvertFrom-Json
if ([string]$updaterInfo.id -ne [string]$manifest.id) {
    throw "包内 nsh-updater.json 的 id（$($updaterInfo.id)）与 nsh.json（$($manifest.id)）不一致"
}
if ([string]$updaterInfo.version -ne $Version) {
    throw "包内 nsh-updater.json 的版本（$($updaterInfo.version)）与要构建的安装器版本（$Version）不一致；先运行 scripts/set-version.ps1"
}

if ([string]::IsNullOrWhiteSpace($IssPath)) {
    $name = [string]$manifest.name
    foreach ($candidate in @(
            (Join-Path $appRoot "$name.iss"),
            (Join-Path (Split-Path -Parent $appSource) "$name.iss"))) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) { $IssPath = $candidate; break }
    }
}
if ([string]::IsNullOrWhiteSpace($IssPath)) {
    throw "未找到 nsh package 生成的安装器脚本；先运行 nsh package --target windows，或用 -IssPath 指定 Genshin-Go.iss"
}
$iss = [IO.Path]::GetFullPath($IssPath)
if (-not (Test-Path -LiteralPath $iss -PathType Leaf)) { throw "安装器脚本不存在：$iss" }

# The generated script is the source of truth for install behavior. Refuse a
# stale or foreign script instead of publishing an installer for another app or
# another version.
$issText = Get-Content -LiteralPath $iss -Raw -Encoding UTF8
foreach ($expected in @(
        "AppId=$($manifest.id)",
        "AppVersion=$Version",
        'OutputBaseFilename=Genshin-Go-setup',
        'DefaultDirName={autopf}\Genshin-Go',
        'PrivilegesRequired=lowest',
        'Filename: "{app}\Genshin-Go.exe"')) {
    if (-not $issText.Contains($expected)) {
        throw "安装器脚本与当前版本不匹配（缺少 $expected）：$iss；重新运行 nsh package --target windows"
    }
}

# `nsh package` writes the upstream Inno script. Two behaviors of the #188 NSIS
# installer are not in it, and both matter for this app:
#   1. upgrades replace GenshinGoAgent/ wholesale, like nsh/;
#   2. uninstall removes the whole program directory even after an in-app update
#      added files the original install did not log, and honours
#      /DELETEUSERDATA=1 (user data stays in %LOCALAPPDATA%\Genshin-Go by default).
# The patch is deliberately small and anchored: if a future nsh changes the
# template, the anchors disappear and the build fails instead of shipping.
$newLine = if ($issText.Contains("`r`n")) { "`r`n" } else { "`n" }
$installAnchor = 'Type: filesandordirs; Name: "{app}\nsh"'
if ([regex]::Matches($issText, [regex]::Escape($installAnchor)).Count -ne 1) {
    throw "安装器脚本缺少唯一的 `{app}\nsh` InstallDelete 锚点：$iss"
}
$issText = $issText.Replace(
    $installAnchor,
    $installAnchor + $newLine + 'Type: filesandordirs; Name: "{app}\GenshinGoAgent"')

$codeAnchor = '  if CurUninstallStep <> usUninstall then'
if ([regex]::Matches($issText, [regex]::Escape($codeAnchor)).Count -ne 1) {
    throw "安装器脚本缺少唯一的 CurUninstallStepChanged 锚点：$iss"
}
# Insert the call before the function is added: the function body also contains
# this anchor, and a second replace would make it call itself.
$issText = $issText.Replace(
    $codeAnchor,
    '  NshDeleteUserData(CurUninstallStep);' + $newLine + $codeAnchor)

$compatFunctions = @'
procedure NshExitProcess(ExitCode: Cardinal);
  external 'ExitProcess@kernel32.dll stdcall';

function NshCreateFile(FileName: String; DesiredAccess, ShareMode: DWORD;
    Security: Integer; CreationDisposition, FlagsAndAttributes: DWORD;
    TemplateFile: THandle): THandle;
  external 'CreateFileW@kernel32.dll stdcall';

function NshCloseHandle(Handle: THandle): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

function NshInstalledExecutable(): String;
begin
  Result := ExpandConstant('{app}\Genshin-Go.exe');
end;

function NshExecutableIsRunning(): Boolean;
var
  Handle: THandle;
begin
  Result := False;
  if not FileExists(NshInstalledExecutable()) then
    Exit;
  Handle := NshCreateFile(NshInstalledExecutable(), $40000000, 0, 0, 3, $80, 0);
  if Handle = THandle(-1) then
    Result := True
  else
    NshCloseHandle(Handle);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not NshExecutableIsRunning() then
    Exit;
  if WizardSilent then
    NshExitProcess(2);
  Result := 'Genshin-Go 正在运行。' + #13#10 + #13#10 +
    '请退出应用（包括托盘中的窗口）后重新运行安装程序。';
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  if not NshExecutableIsRunning() then
    Exit;
  if UninstallSilent then
    NshExitProcess(3);
  MsgBox('Genshin-Go 正在运行。' + #13#10 + #13#10 +
    '请退出应用（包括托盘中的窗口）后重新卸载。', mbError, MB_OK);
  Result := False;
end;

function NshDeleteUserData(CurUninstallStep: TUninstallStep): Boolean;
var
  I: Integer;
  Requested: Boolean;
  Data: String;
begin
  Result := False;
  if CurUninstallStep <> usUninstall then
    Exit;
  Requested := False;
  for I := 1 to ParamCount do
    if Uppercase(ParamStr(I)) = '/DELETEUSERDATA=1' then
      Requested := True;
  Data := Trim(GetEnv('GENSHIN_GO_DATA_DIR'));
  if (Length(Data) < 3) or (Copy(Data, 2, 1) <> ':')
      or ((Copy(Data, 3, 1) <> '\') and (Copy(Data, 3, 1) <> '/')) then
    Data := ExpandConstant('{localappdata}\Genshin-Go');
  if not DirExists(Data) then
    Exit;
  if (not Requested) and (not UninstallSilent) then
    if MsgBox('程序文件将被删除，用户数据默认保留：' + #13#10 + Data + #13#10 + #13#10 +
        '是否同时删除本地数据？此操作不可撤销。', mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2) = IDYES then
      Requested := True;
  if not Requested then
    Exit;
  Result := DelTree(Data, True, True, True);
end;

'@
$compatFunctions = $compatFunctions -replace "`r?`n", $newLine

$procedureAnchor = 'procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);'
if ([regex]::Matches($issText, [regex]::Escape($procedureAnchor)).Count -ne 1) {
    throw "安装器脚本缺少唯一的 CurUninstallStepChanged 声明：$iss"
}
$issText = $issText.Replace($procedureAnchor, $compatFunctions + $procedureAnchor)

$uninstallDelete = @'
[UninstallDelete]
Type: filesandordirs; Name: "{app}"
'@
$uninstallDelete = $uninstallDelete -replace "`r?`n", $newLine
if ($issText -match '(?m)^\[UninstallDelete\]') {
    throw "nsh 生成的安装器脚本已自带 [UninstallDelete]，请更新构建脚本的兼容补丁：$iss"
}
$issText = $issText.TrimEnd() + $newLine + $newLine + $uninstallDelete

# The app's UI is Chinese; nsh's script leaves Inno Setup's default (English).
# Use the translation shipped with Inno Setup's source, vendored so the build
# never downloads it (see installer/ChineseSimplified.isl).
$languageFile = Join-Path $repository 'installer' 'ChineseSimplified.isl'
if (-not (Test-Path -LiteralPath $languageFile -PathType Leaf)) {
    throw "未找到 Inno Setup 简体中文语言文件：$languageFile"
}

function Resolve-Iscc {
    param([string]$Explicit)

    $candidates = [Collections.Generic.List[string]]::new()
    if (-not [string]::IsNullOrWhiteSpace($Explicit)) { $candidates.Add($Explicit) }
    if (-not [string]::IsNullOrWhiteSpace($env:INNO_SETUP_PATH)) { $candidates.Add($env:INNO_SETUP_PATH) }

    foreach ($key in @(
            'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1',
            'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1',
            'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1')) {
        if (Test-Path -LiteralPath $key) {
            $installDir = (Get-ItemProperty -LiteralPath $key -Name InstallLocation -ErrorAction SilentlyContinue).InstallLocation
            if (-not [string]::IsNullOrWhiteSpace($installDir)) {
                $candidates.Add((Join-Path $installDir 'ISCC.exe'))
            }
        }
    }
    if (-not [string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        $candidates.Add((Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'))
    }
    foreach ($root in @(${env:ProgramFiles(x86)}, $env:ProgramFiles)) {
        if (-not [string]::IsNullOrWhiteSpace($root)) {
            $candidates.Add((Join-Path $root 'Inno Setup 6\ISCC.exe'))
        }
    }

    foreach ($candidate in $candidates) {
        if ([string]::IsNullOrWhiteSpace($candidate)) { continue }
        $resolved = [IO.Path]::GetFullPath($candidate)
        if (Test-Path -LiteralPath $resolved -PathType Leaf) { return $resolved }
        if (Test-Path -LiteralPath $resolved -PathType Container) {
            $nested = Join-Path $resolved 'ISCC.exe'
            if (Test-Path -LiteralPath $nested -PathType Leaf) { return $nested }
        }
    }
    throw @"
未找到 ISCC.exe（需要 Inno Setup 6）。脚本不会自动联网下载工具，请任选一种方式安装固定版本 6.7.3：

  winget install --id JRSoftware.InnoSetup --version 6.7.3 --scope user

或运行官方 innosetup-6.7.3.exe（SHA-256 9C73C3BAE7ED48D44112A0F48E66742C00090BDB5BEF71D9D3C056C66E97B732），
再把 ISCC.exe 的路径传给 -IsccPath。默认查找顺序：-IsccPath、INNO_SETUP_PATH、
Inno Setup 6_is1 卸载项、%LOCALAPPDATA%\Programs\Inno Setup 6、%ProgramFiles%\Inno Setup 6。
"@
}

$iscc = Resolve-Iscc -Explicit $IsccPath
$innoVersion = $null
$uninstaller = Join-Path (Split-Path -Parent $iscc) 'unins000.exe'
if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
    $innoVersion = ([string](Get-Item -LiteralPath $uninstaller).VersionInfo.ProductVersion).Trim()
}
if (-not [string]::IsNullOrWhiteSpace($innoVersion) -and $innoVersion -notmatch '^6\.') {
    throw "需要 Inno Setup 6，当前为 $innoVersion：$iscc"
}

$output = [IO.Path]::GetFullPath($OutputPath)
$outputDirectory = Split-Path -Parent $output
if (-not (Test-Path -LiteralPath $outputDirectory -PathType Container)) {
    New-Item -ItemType Directory -Path $outputDirectory -Force | Out-Null
}
if (Test-Path -LiteralPath $output -PathType Leaf) { Remove-Item -LiteralPath $output -Force }

$outputBaseName = [IO.Path]::GetFileNameWithoutExtension($output)
# ISCC resolves the script's relative Source paths against the script directory,
# so the patched copy must sit next to the original. It is removed afterwards.
$patchedIss = Join-Path (Split-Path -Parent $iss) "Genshin-Go.build-$(Get-Random).iss"
$languageName = "Genshin-Go.$([IO.Path]::GetFileName($languageFile))"
$patchedLanguage = Join-Path (Split-Path -Parent $iss) $languageName
if (-not ($issText -match '(?m)^\[Languages\]')) {
    $languages = @"
[Languages]
Name: "chinesesimplified"; MessagesFile: "$languageName"
"@ -replace "`r?`n", $newLine
    $issText = $issText.TrimEnd() + $newLine + $newLine + $languages + $newLine
}
Copy-Item -LiteralPath $languageFile -Destination $patchedLanguage -Force
[IO.File]::WriteAllText($patchedIss, $issText, [Text.UTF8Encoding]::new($false))
try {
    $versionLabel = if ([string]::IsNullOrWhiteSpace($innoVersion)) { 'Inno Setup 6' } else { "Inno Setup $innoVersion" }
    Write-Host "构建安装器：$Version（$versionLabel）"
    Write-Host "  程序目录：$appSource"
    Write-Host "  安装脚本：$iss"
    Write-Host "  输出：$output"
    & $iscc "/O$outputDirectory" "/F$outputBaseName" $patchedIss
    if ($LASTEXITCODE -ne 0) { throw "ISCC 失败（退出码 $LASTEXITCODE）" }
} finally {
    Remove-Item -LiteralPath $patchedIss -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $patchedLanguage -Force -ErrorAction SilentlyContinue
}
if (-not (Test-Path -LiteralPath $output -PathType Leaf)) {
    throw "ISCC 没有生成安装器：$output"
}

$built = Get-Item -LiteralPath $output
$versionInfo = $built.VersionInfo
if (([string]$versionInfo.ProductVersion).Trim() -ne $Version) {
    throw "安装器 ProductVersion（$($versionInfo.ProductVersion)）与 $Version 不一致"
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
