#requires -Version 5.1
<#
Genshin-Go #125 只读 ETW 换装调用栈采样 + 换装后方法表复扫。

需要“以管理员身份运行”的 PowerShell。脚本只做两件只读的事：
  1) 启动 Windows 内核 ETW 会话（CPU 采样 + 网络事件），记录手动换装期间的调用栈；
  2) 换装动作发生后，重新运行只读扫描，把已被 IL2CPP 编译的方法（含圣遗物弹窗）
     连同入口 RVA 导出为完整方法表。
不打开、不读写游戏进程内存做任何写入，不注入、不联网。

产物（默认写入 %TEMP%）：
  genshin_go_wear_trace.etl            内核 trace
  genshin_go_wear_trace.profile.txt    CPU 采样汇总（按模块）
  genshin_go_wear_trace.stacks.txt     采样栈汇总（若 xperf 可解析）
  genshin_go_wear_entry_scan.txt       复扫的候选方法表
  genshin_go_wear_method_map.txt       完整方法表（RVA -> class.method）
#>
param(
    [string]$Repo = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new()

$xperf = 'C:\Program Files (x86)\Windows Kits\10\Windows Performance Toolkit\xperf.exe'
if (-not (Test-Path -LiteralPath $xperf)) {
    Write-Host "缺少 xperf：$xperf"
    Write-Host '请安装 Windows Performance Toolkit（随 Windows SDK 提供）。'
    exit 1
}

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$isAdmin = ([Security.Principal.WindowsPrincipal]$identity).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host '请在“以管理员身份运行”的 PowerShell 中执行本脚本。'
    exit 1
}

$game = Get-Process -Name YuanShen -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -eq $game) {
    Write-Host '未发现运行中的 YuanShen.exe。'
    exit 1
}
Write-Host ("YuanShen.exe pid={0}" -f $game.Id)

$etl = Join-Path $env:TEMP 'genshin_go_wear_trace.etl'
$raw = Join-Path $env:TEMP 'genshin_go_wear_trace.raw.etl'
Remove-Item -LiteralPath $etl, $raw -ErrorAction SilentlyContinue

Write-Host ''
Write-Host '准备动作：'
Write-Host '  1) 进入游戏，打开 角色 -> 圣遗物 -> 选择/替换 界面，停在“装备”按钮前；'
Write-Host '  2) 先选好一件要换上的圣遗物（每次点“装备”可以换一件，避免重复装备无操作）。'
Write-Host '  3) 采样期间不要移动镜头、不要关闭界面。'
Write-Host ''
Read-Host '准备好后按回车开始采样'

& $xperf -SetProfInt 1221 | Out-Null
& $xperf -on PROC_THREAD+LOADER+PROFILE+NETWORKTRACE -stackwalk Profile `
    -BufferSize 1024 -MinBuffers 64 -MaxBuffers 512 -MaxFile 4096 `
    -FileMode Sequential -f $raw
if ($LASTEXITCODE -ne 0) {
    Write-Host '内核 ETW 会话启动失败，下面是当前会话列表：'
    & logman query -ets | Out-String | Write-Host
    exit 1
}

& $xperf -m 'genshin-go baseline start' | Out-Null
Write-Host ''
Write-Host '采样已开始。前 20 秒请不要操作（保持界面不动）。'
Start-Sleep -Seconds 20

& $xperf -m 'genshin-go click window start' | Out-Null
Write-Host ''
Write-Host '现在开始：每次间隔约 3 秒点一次“装备”，共 10 次；不要移动镜头、不要关闭界面。'
Start-Sleep -Seconds 60
& $xperf -m 'genshin-go click window end' | Out-Null

Write-Host ''
Write-Host '采样窗口结束，正在停止并合并 trace...'
& $xperf -stop -d $etl
if ($LASTEXITCODE -ne 0) {
    Write-Host '停止/合并失败。'
    exit 1
}
Remove-Item -LiteralPath $raw -ErrorAction SilentlyContinue
$file = Get-Item -LiteralPath $etl
Write-Host ("trace 完成：{0}（{1:N1} MB）" -f $file.FullName, ($file.Length / 1MB))

$profileTxt = Join-Path $env:TEMP 'genshin_go_wear_trace.profile.txt'
$stacksTxt = Join-Path $env:TEMP 'genshin_go_wear_trace.stacks.txt'
Write-Host '生成采样汇总...'
try {
    & $xperf -i $etl -a profile -detail -o $profileTxt
    if (Test-Path -LiteralPath $profileTxt) {
        Write-Host ("  已写入 {0}" -f $profileTxt)
    }
} catch {
    Write-Host ("  profile 汇总失败：{0}" -f $_.Exception.Message)
}
try {
    & $xperf -i $etl -a stack -process YuanShen -butterfly 3 -o $stacksTxt
    if (Test-Path -LiteralPath $stacksTxt) {
        Write-Host ("  已写入 {0}" -f $stacksTxt)
    }
} catch {
    Write-Host ("  栈汇总失败：{0}" -f $_.Exception.Message)
}

Write-Host ''
Write-Host '下一步（推荐）：保持游戏运行，立即做一次换装后的只读复扫。'
Write-Host '它会导出本次实际编译的圣遗物弹窗方法与完整方法表，用于把采样栈换算成类/方法名。'
$answer = Read-Host '按回车开始复扫（约 6-7 分钟，可以离开），输入 n 跳过'
if ($answer -ne 'n') {
    Set-Location -LiteralPath $Repo
    $env:GENSHIN_GO_RO_PID = "$($game.Id)"
    $env:GENSHIN_GO_WEAR_FULL_METHODS = '1'
    & cargo test --locked -p genshin-go-agent --lib -- --ignored --nocapture live_wear_entry_scan_running_process
}

Write-Host ''
Write-Host '全部完成。请把下面这些文件告诉协调者：'
Write-Host "  $etl"
if (Test-Path -LiteralPath $profileTxt) { Write-Host "  $profileTxt" }
if (Test-Path -LiteralPath $stacksTxt) { Write-Host "  $stacksTxt" }
Write-Host ("  {0}" -f (Join-Path $env:TEMP 'genshin_go_wear_entry_scan.txt'))
if ($env:GENSHIN_GO_WEAR_FULL_METHODS -eq '1') {
    Write-Host ("  {0}" -f (Join-Path $env:TEMP 'genshin_go_wear_method_map.txt'))
}
