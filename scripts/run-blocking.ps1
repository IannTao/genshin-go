#requires -Version 7.2
<#
.SYNOPSIS
    Runs a long-running command in the current process, streaming output to a log
    and waiting until the child exits (or a timeout kills its process tree).

.DESCRIPTION
    Wraps tests, full gates, captures or any other long command so the caller
    does not finish its turn while a background process is still running.

    Output is streamed to stdout/stderr and, when -LogPath is set, written to
    that log file (UTF-8). The child exit code is printed, written to
    -ExitCodePath when set, and returned as this script's own exit code.
    With -TimeoutSeconds the process tree is terminated on timeout, the script
    logs the termination and exits with code 124.

    A .ps1 path passed to -FilePath is invoked with the current pwsh host via
    `-NoProfile -File <resolved script> <arguments>`; arguments are passed one
    by one without string re-parsing. -Command runs a PowerShell snippet in a
    child pwsh.

.PARAMETER FilePath
    Executable or script to run. Relative paths resolve against
    -WorkingDirectory (defaults to the current location). .ps1 scripts are
    executed with pwsh automatically.

.PARAMETER Arguments
    Argument list passed to -FilePath. Each item is passed as one argument.

.PARAMETER Command
    PowerShell command text to run in a child `pwsh -NoProfile -Command`.
    Mutually exclusive with -FilePath.

.PARAMETER LogPath
    Optional log file path (UTF-8). Parent directories are created.

.PARAMETER ExitCodePath
    Optional file path that receives the final numeric exit code.

.PARAMETER TimeoutSeconds
    Optional timeout in seconds. 0 (default) waits without a timeout. On timeout
    the process tree is killed and the script exits with 124.

.PARAMETER WorkingDirectory
    Optional working directory for the child process.

.PARAMETER PollMilliseconds
    Polling interval for process completion and output draining (default 50).

.PARAMETER SelfTest
    Runs offline self-tests covering success/failure exit codes, logs, argument
    passing through a .ps1 path with spaces/Chinese, and timeout tree kill.

.EXAMPLE
    ./scripts/run-blocking.ps1 -LogPath .scratch/check-windows.log -ExitCodePath .scratch/check-windows.code -FilePath pwsh -Arguments @('-NoProfile','-File','./scripts/check-windows.ps1')

.EXAMPLE
    ./scripts/run-blocking.ps1 -LogPath .scratch/capture-ui.log -FilePath ./scripts/capture-ui.ps1 -Arguments @('-Seeded')

.EXAMPLE
    ./scripts/run-blocking.ps1 -Command 'cargo test --locked --lib' -TimeoutSeconds 1800
#>
[CmdletBinding()]
param(
    [string]$FilePath,
    [string[]]$Arguments = @(),
    [string]$Command,
    [string]$LogPath,
    [string]$ExitCodePath,
    [int]$TimeoutSeconds = 0,
    [string]$WorkingDirectory = '',
    [int]$PollMilliseconds = 50,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

# Keep Chinese output readable in Windows terminals.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$script:RunBlockingLogWriter = $null

function Write-RunLine {
    param(
        [AllowNull()][string]$Text,
        [ValidateSet('out', 'err')][string]$Stream = 'out'
    )
    if ($null -eq $Text) { $Text = '' }
    if ($null -ne $script:RunBlockingLogWriter) {
        $script:RunBlockingLogWriter.WriteLine($Text)
    }
    if ($Stream -eq 'err') {
        [Console]::Error.WriteLine($Text)
    } else {
        [Console]::Out.WriteLine($Text)
    }
}

function Write-ExitCodeFile {
    param([string]$Path, [int]$Code)
    if ([string]::IsNullOrWhiteSpace($Path)) { return }
    $fullPath = [IO.Path]::GetFullPath($Path)
    $parent = Split-Path -Parent $fullPath
    if ($parent -and -not (Test-Path -LiteralPath $parent -PathType Container)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    [IO.File]::WriteAllText($fullPath, "$Code`n", [Text.UTF8Encoding]::new($false))
}

function Get-PwshExecutable {
    $current = (Get-Process -Id $PID).Path
    if ($current -and (Test-Path -LiteralPath $current -PathType Leaf)) { return $current }
    $command = Get-Command pwsh -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $command) { throw '找不到 pwsh 可执行文件' }
    return $command.Source
}

function ConvertTo-CmdToken {
    param([string]$Value)
    if ($Value -match '[\s"]') {
        return '"' + ($Value -replace '"', '\"') + '"'
    }
    return $Value
}

function Format-ArgumentList {
    param([string[]]$Items)
    $parts = foreach ($item in $Items) {
        if ([string]::IsNullOrEmpty($item)) { '""' }
        elseif ($item -match '[\s"]') { '"' + ($item -replace '"', '\"') + '"' }
        else { $item }
    }
    return (@($parts) -join ' ')
}

function Resolve-ProcessSpec {
    param(
        [string]$FilePath,
        [string[]]$Arguments,
        [string]$Command,
        [string]$WorkingDirectory
    )

    $cwd = if ([string]::IsNullOrWhiteSpace($WorkingDirectory)) {
        (Get-Location).Path
    } else {
        [IO.Path]::GetFullPath($WorkingDirectory)
    }
    if (-not (Test-Path -LiteralPath $cwd -PathType Container)) {
        throw "工作目录不存在：$cwd"
    }

    if (-not [string]::IsNullOrWhiteSpace($Command)) {
        if (-not [string]::IsNullOrWhiteSpace($FilePath)) {
            throw '不能同时指定 -FilePath 与 -Command'
        }
        if ($Arguments.Count -gt 0) {
            throw '-Command 模式不接受 -Arguments'
        }
        $exe = Get-PwshExecutable
        $argList = @('-NoProfile', '-Command', $Command)
        return [pscustomobject]@{
            FileName         = $exe
            Arguments        = $argList
            WorkingDirectory = $cwd
            Display          = 'pwsh -NoProfile -Command ' + (Format-ArgumentList @($Command))
        }
    }

    if ([string]::IsNullOrWhiteSpace($FilePath)) {
        throw '必须指定 -FilePath 或 -Command'
    }

    $resolved = $null
    if ([IO.Path]::IsPathRooted($FilePath)) {
        if (-not (Test-Path -LiteralPath $FilePath -PathType Leaf)) {
            throw "找不到可执行文件或脚本：$FilePath"
        }
        $resolved = (Resolve-Path -LiteralPath $FilePath).Path
    } else {
        $pathCandidate = [IO.Path]::GetFullPath((Join-Path $cwd $FilePath))
        if ($FilePath -match '[\\/]' -or (Test-Path -LiteralPath $pathCandidate -PathType Leaf)) {
            if (-not (Test-Path -LiteralPath $pathCandidate -PathType Leaf)) {
                throw "找不到可执行文件或脚本：$pathCandidate"
            }
            $resolved = $pathCandidate
        } else {
            $commandInfo = Get-Command -Name $FilePath -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($null -eq $commandInfo) { throw "找不到命令：$FilePath" }
            $resolved = $commandInfo.Source
            if ([string]::IsNullOrWhiteSpace($resolved)) { throw "无法解析命令路径：$FilePath" }
        }
    }

    $extension = [IO.Path]::GetExtension($resolved).ToLowerInvariant()
    $argList = [Collections.Generic.List[string]]::new()
    $fileName = $resolved
    if ($extension -eq '.ps1') {
        $fileName = Get-PwshExecutable
        $argList.Add('-NoProfile')
        $argList.Add('-File')
        $argList.Add($resolved)
        foreach ($item in $Arguments) { $argList.Add([string]$item) }
    } elseif ($extension -eq '.cmd' -or $extension -eq '.bat') {
        $fileName = if ($env:ComSpec) { $env:ComSpec } else { 'cmd.exe' }
        $tokens = [Collections.Generic.List[string]]::new()
        $tokens.Add((ConvertTo-CmdToken $resolved))
        foreach ($item in $Arguments) { $tokens.Add((ConvertTo-CmdToken ([string]$item))) }
        $argList.Add('/d')
        $argList.Add('/s')
        $argList.Add('/c')
        $argList.Add((@($tokens.ToArray()) -join ' '))
    } else {
        foreach ($item in $Arguments) { $argList.Add([string]$item) }
    }

    return [pscustomobject]@{
        FileName         = $fileName
        Arguments        = @($argList.ToArray())
        WorkingDirectory = $cwd
        Display          = (Format-ArgumentList (@($fileName) + @($argList.ToArray())))
    }
}

function Invoke-BlockingProcess {
    param(
        [string]$FilePath,
        [string[]]$Arguments = @(),
        [string]$Command,
        [string]$LogPath,
        [string]$ExitCodePath,
        [int]$TimeoutSeconds = 0,
        [int]$PollMilliseconds = 50,
        [string]$WorkingDirectory = ''
    )

    if ($TimeoutSeconds -lt 0) { throw '-TimeoutSeconds 不能为负数' }
    if ($PollMilliseconds -lt 1) { throw '-PollMilliseconds 必须大于 0' }

    $spec = Resolve-ProcessSpec -FilePath $FilePath -Arguments $Arguments -Command $Command -WorkingDirectory $WorkingDirectory

    $logWriter = $null
    if (-not [string]::IsNullOrWhiteSpace($LogPath)) {
        try {
            $fullLogPath = [IO.Path]::GetFullPath($LogPath)
            $logParent = Split-Path -Parent $fullLogPath
            if ($logParent -and -not (Test-Path -LiteralPath $logParent -PathType Container)) {
                New-Item -ItemType Directory -Path $logParent -Force | Out-Null
            }
            $logWriter = [IO.StreamWriter]::new($fullLogPath, $false, [Text.UTF8Encoding]::new($false))
            $logWriter.AutoFlush = $true
        } catch {
            [Console]::Error.WriteLine("[run-blocking] 无法打开日志文件 ${LogPath}：$($_.Exception.Message)")
            return 2
        }
    }

    $script:RunBlockingLogWriter = $logWriter
    $process = $null
    try {
        Write-RunLine ("[run-blocking] 开始：{0}" -f $spec.Display)
        Write-RunLine ("[run-blocking] 工作目录：{0}" -f $spec.WorkingDirectory)
        if ($TimeoutSeconds -gt 0) {
            Write-RunLine ("[run-blocking] 超时：{0} 秒" -f $TimeoutSeconds)
        }

        $startInfo = [Diagnostics.ProcessStartInfo]::new()
        $startInfo.FileName = $spec.FileName
        $startInfo.WorkingDirectory = $spec.WorkingDirectory
        $startInfo.UseShellExecute = $false
        $startInfo.RedirectStandardOutput = $true
        $startInfo.RedirectStandardError = $true
        $startInfo.RedirectStandardInput = $false
        $startInfo.StandardOutputEncoding = [Text.UTF8Encoding]::new($false)
        $startInfo.StandardErrorEncoding = [Text.UTF8Encoding]::new($false)
        foreach ($item in $spec.Arguments) { [void]$startInfo.ArgumentList.Add([string]$item) }

        $process = [Diagnostics.Process]::new()
        $process.StartInfo = $startInfo
        try {
            [void]$process.Start()
        } catch {
            Write-RunLine ("[run-blocking] 启动失败：{0}" -f $_.Exception.Message) 'err'
            Write-ExitCodeFile -Path $ExitCodePath -Code 127
            return 127
        }

        $stdoutReader = $process.StandardOutput
        $stderrReader = $process.StandardError
        $stdoutTask = $stdoutReader.ReadLineAsync()
        $stderrTask = $stderrReader.ReadLineAsync()
        $stdoutDone = $false
        $stderrDone = $false
        $timedOut = $false
        $exitWatch = $null
        $stopwatch = [Diagnostics.Stopwatch]::StartNew()

        while ($true) {
            $drained = $false
            while (-not $stdoutDone -and $stdoutTask.IsCompleted) {
                $line = $stdoutTask.GetAwaiter().GetResult()
                if ($null -eq $line) { $stdoutDone = $true; break }
                Write-RunLine -Text $line -Stream out
                $stdoutTask = $stdoutReader.ReadLineAsync()
                $drained = $true
            }
            while (-not $stderrDone -and $stderrTask.IsCompleted) {
                $line = $stderrTask.GetAwaiter().GetResult()
                if ($null -eq $line) { $stderrDone = $true; break }
                Write-RunLine -Text $line -Stream err
                $stderrTask = $stderrReader.ReadLineAsync()
                $drained = $true
            }

            $exited = $process.HasExited
            if ($exited -and $null -eq $exitWatch) { $exitWatch = [Diagnostics.Stopwatch]::StartNew() }
            if ($exited -and $stdoutDone -and $stderrDone) { break }
            if ($exited -and $exitWatch.Elapsed.TotalMilliseconds -ge 2000) {
                # A detached grandchild may still hold the pipes open; do not wait forever.
                break
            }

            if (-not $exited) {
                if ($TimeoutSeconds -gt 0 -and -not $timedOut -and $stopwatch.Elapsed.TotalSeconds -ge $TimeoutSeconds) {
                    $timedOut = $true
                    Write-RunLine ("[run-blocking] 超过 {0} 秒未结束，终止进程树（PID {1}）" -f $TimeoutSeconds, $process.Id)
                    try {
                        $process.Kill($true)
                    } catch {
                        try { $process.Kill() } catch { }
                    }
                    if (-not $process.WaitForExit(5000)) {
                        Write-RunLine ("[run-blocking] 终止进程超时（PID {0}）" -f $process.Id) 'err'
                    }
                    continue
                }
                if ($drained) { continue }
                $waitMs = $PollMilliseconds
                if ($TimeoutSeconds -gt 0) {
                    $remainingMs = [int][Math]::Ceiling(($TimeoutSeconds - $stopwatch.Elapsed.TotalSeconds) * 1000)
                    if ($remainingMs -lt 1) { $remainingMs = 1 }
                    if ($remainingMs -lt $waitMs) { $waitMs = $remainingMs }
                }
                [void]$process.WaitForExit($waitMs)
            } else {
                if ($drained) { continue }
                Start-Sleep -Milliseconds 5
            }
        }

        $exitCode = if ($timedOut) {
            124
        } else {
            $resolvedExit = 1
            try { $resolvedExit = $process.ExitCode } catch { }
            $resolvedExit
        }
        $elapsed = $stopwatch.Elapsed.TotalSeconds
        if ($timedOut) {
            Write-RunLine ("[run-blocking] 已超时终止，耗时 {0:N2}s" -f $elapsed)
        }
        Write-RunLine ("[run-blocking] 退出码：{0}（耗时 {1:N2}s）" -f $exitCode, $elapsed)
        Write-ExitCodeFile -Path $ExitCodePath -Code $exitCode
        return $exitCode
    } finally {
        $script:RunBlockingLogWriter = $null
        if ($null -ne $process) { $process.Dispose() }
        if ($null -ne $logWriter) { $logWriter.Dispose() }
    }
}

function Invoke-SelfTest {
    $failures = [Collections.Generic.List[string]]::new()
    $checks = 0
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('gg-run-blocking-selftest-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp -Force | Out-Null
    $ps = Get-PwshExecutable
    $scriptPath = $PSCommandPath
    $timeoutChildPid = $null

    function Quote-SelfTestLiteral {
        param([string]$Value)
        return "'" + ($Value -replace "'", "''") + "'"
    }

    function Invoke-SelfTestCli {
        param([string]$ArgumentsText)
        $commandText = '& ' + (Quote-SelfTestLiteral $scriptPath) + ' ' + $ArgumentsText + '; exit $LASTEXITCODE'
        $null = & $ps -NoProfile -Command $commandText 2>&1
        return $LASTEXITCODE
    }

    try {
        # 1. Success exit code, stdout/stderr log, exit code file.
        $checks++
        $log1 = Join-Path $tmp 'success.log'
        $code1 = Join-Path $tmp 'success.code'
        $argsText1 = "-LogPath $(Quote-SelfTestLiteral $log1) -ExitCodePath $(Quote-SelfTestLiteral $code1) -FilePath $(Quote-SelfTestLiteral $ps) -Arguments @($(Quote-SelfTestLiteral '-NoProfile'), $(Quote-SelfTestLiteral '-Command'), $(Quote-SelfTestLiteral 'Write-Output "hello 中文"; [Console]::Error.WriteLine("err-line"); exit 0'))"
        $exit1 = Invoke-SelfTestCli $argsText1
        $logText1 = if (Test-Path -LiteralPath $log1) { Get-Content -LiteralPath $log1 -Raw -Encoding UTF8 } else { '' }
        $fileCode1 = if (Test-Path -LiteralPath $code1) { (Get-Content -LiteralPath $code1 -Raw -Encoding UTF8).Trim() } else { '' }
        if ($exit1 -eq 0 -and $fileCode1 -eq '0' -and $logText1 -match 'hello 中文' -and $logText1 -match 'err-line') {
            Write-Host '[SelfTest] 通过：成功命令的退出码 / stdout+stderr 日志 / 退出码文件'
        } else {
            $failures.Add("成功命令用例失败（exit=$exit1, codeFile=$fileCode1, log=$logText1）")
        }

        # 2. Failure exit code propagation via -Command.
        $checks++
        $log2 = Join-Path $tmp 'failure.log'
        $code2 = Join-Path $tmp 'failure.code'
        $argsText2 = "-LogPath $(Quote-SelfTestLiteral $log2) -ExitCodePath $(Quote-SelfTestLiteral $code2) -Command $(Quote-SelfTestLiteral 'Write-Output "before-fail"; exit 7')"
        $exit2 = Invoke-SelfTestCli $argsText2
        $logText2 = if (Test-Path -LiteralPath $log2) { Get-Content -LiteralPath $log2 -Raw -Encoding UTF8 } else { '' }
        $fileCode2 = if (Test-Path -LiteralPath $code2) { (Get-Content -LiteralPath $code2 -Raw -Encoding UTF8).Trim() } else { '' }
        if ($exit2 -eq 7 -and $fileCode2 -eq '7' -and $logText2 -match 'before-fail') {
            Write-Host '[SelfTest] 通过：失败退出码 7 透传与日志记录'
        } else {
            $failures.Add("失败退出码用例失败（exit=$exit2, codeFile=$fileCode2, log=$logText2）")
        }

        # 3. Direct .ps1 relative path with spaces, argument with spaces/Chinese preserved.
        $checks++
        $spaceDir = Join-Path $tmp 'dir with space'
        New-Item -ItemType Directory -Path $spaceDir -Force | Out-Null
        $echoScript = Join-Path $spaceDir 'echo-args.ps1'
        @'
param([string]$First, [string]$Second)
Write-Output ("FIRST=" + $First)
Write-Output ("SECOND=" + $Second)
exit 3
'@ | Set-Content -LiteralPath $echoScript -Encoding utf8NoBOM
        $log3 = Join-Path $tmp 'script.log'
        $code3 = Join-Path $tmp 'script.code'
        $argsText3 = "-LogPath $(Quote-SelfTestLiteral $log3) -ExitCodePath $(Quote-SelfTestLiteral $code3) -WorkingDirectory $(Quote-SelfTestLiteral $tmp) -FilePath $(Quote-SelfTestLiteral './dir with space/echo-args.ps1') -Arguments @($(Quote-SelfTestLiteral 'hello world'), $(Quote-SelfTestLiteral '中文参数'))"
        $exit3 = Invoke-SelfTestCli $argsText3
        $logText3 = if (Test-Path -LiteralPath $log3) { Get-Content -LiteralPath $log3 -Raw -Encoding UTF8 } else { '' }
        $fileCode3 = if (Test-Path -LiteralPath $code3) { (Get-Content -LiteralPath $code3 -Raw -Encoding UTF8).Trim() } else { '' }
        if ($exit3 -eq 3 -and $fileCode3 -eq '3' -and $logText3 -match 'FIRST=hello world' -and $logText3 -match 'SECOND=中文参数') {
            Write-Host '[SelfTest] 通过：直接运行带空格路径的 .ps1 并透传含空格/中文参数'
        } else {
            $failures.Add("脚本与参数用例失败（exit=$exit3, codeFile=$fileCode3, log=$logText3）")
        }

        # 4. Timeout kills the whole process tree and exits 124.
        $checks++
        $parentScript = Join-Path $tmp 'timeout-parent.ps1'
        @'
param([string]$PwshPath, [string]$PidPath)
$child = Start-Process -FilePath $PwshPath -ArgumentList @('-NoProfile', '-Command', 'Start-Sleep -Seconds 30') -PassThru -WindowStyle Hidden
[IO.File]::WriteAllText($PidPath, [string]$child.Id)
Start-Sleep -Seconds 30
'@ | Set-Content -LiteralPath $parentScript -Encoding utf8NoBOM
        $pidFile = Join-Path $tmp 'timeout-child.pid'
        $log4 = Join-Path $tmp 'timeout.log'
        $code4 = Join-Path $tmp 'timeout.code'
        $argsText4 = "-LogPath $(Quote-SelfTestLiteral $log4) -ExitCodePath $(Quote-SelfTestLiteral $code4) -TimeoutSeconds 2 -FilePath $(Quote-SelfTestLiteral $parentScript) -Arguments @($(Quote-SelfTestLiteral $ps), $(Quote-SelfTestLiteral $pidFile))"
        $timeoutWatch = [Diagnostics.Stopwatch]::StartNew()
        $exit4 = Invoke-SelfTestCli $argsText4
        $elapsed4 = $timeoutWatch.Elapsed.TotalSeconds
        $logText4 = if (Test-Path -LiteralPath $log4) { Get-Content -LiteralPath $log4 -Raw -Encoding UTF8 } else { '' }
        $fileCode4 = if (Test-Path -LiteralPath $code4) { (Get-Content -LiteralPath $code4 -Raw -Encoding UTF8).Trim() } else { '' }
        $childAlive = $false
        $childPidFound = $false
        if (Test-Path -LiteralPath $pidFile) {
            $rawPid = (Get-Content -LiteralPath $pidFile -Raw -Encoding UTF8).Trim()
            if ($rawPid -match '^\d+$') {
                $childPidFound = $true
                $timeoutChildPid = [int]$rawPid
                for ($i = 0; $i -lt 30; $i++) {
                    if ($null -eq (Get-Process -Id $timeoutChildPid -ErrorAction SilentlyContinue)) { break }
                    Start-Sleep -Milliseconds 100
                }
                $childAlive = $null -ne (Get-Process -Id $timeoutChildPid -ErrorAction SilentlyContinue)
            }
        }
        if ($exit4 -eq 124 -and $fileCode4 -eq '124' -and $elapsed4 -lt 20 -and $logText4 -match '终止进程树' -and $childPidFound -and -not $childAlive) {
            Write-Host '[SelfTest] 通过：超时终止进程树并返回退出码 124'
        } else {
            $failures.Add("超时用例失败（exit=$exit4, codeFile=$fileCode4, elapsed=${elapsed4}s, childPidFound=$childPidFound, childAlive=$childAlive, log=$logText4）")
        }

        # 5. -Command success path.
        $checks++
        $log5 = Join-Path $tmp 'command-ok.log'
        $code5 = Join-Path $tmp 'command-ok.code'
        $argsText5 = "-LogPath $(Quote-SelfTestLiteral $log5) -ExitCodePath $(Quote-SelfTestLiteral $code5) -Command $(Quote-SelfTestLiteral 'Write-Output "command-ok"; exit 0')"
        $exit5 = Invoke-SelfTestCli $argsText5
        $logText5 = if (Test-Path -LiteralPath $log5) { Get-Content -LiteralPath $log5 -Raw -Encoding UTF8 } else { '' }
        $fileCode5 = if (Test-Path -LiteralPath $code5) { (Get-Content -LiteralPath $code5 -Raw -Encoding UTF8).Trim() } else { '' }
        if ($exit5 -eq 0 -and $fileCode5 -eq '0' -and $logText5 -match 'command-ok') {
            Write-Host '[SelfTest] 通过：-Command 模式成功退出'
        } else {
            $failures.Add("-Command 用例失败（exit=$exit5, codeFile=$fileCode5, log=$logText5）")
        }
    } finally {
        if ($null -ne $timeoutChildPid) {
            Stop-Process -Id $timeoutChildPid -Force -ErrorAction SilentlyContinue
        }
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($failures.Count -gt 0) {
        foreach ($failure in $failures) { Write-Host "[SelfTest] 失败：$failure" }
        return 1
    }
    Write-Host "[SelfTest] 全部通过（$checks 项）"
    return 0
}

if ($SelfTest) {
    exit (Invoke-SelfTest)
}

try {
    $code = Invoke-BlockingProcess `
        -FilePath $FilePath `
        -Arguments $Arguments `
        -Command $Command `
        -LogPath $LogPath `
        -ExitCodePath $ExitCodePath `
        -TimeoutSeconds $TimeoutSeconds `
        -PollMilliseconds $PollMilliseconds `
        -WorkingDirectory $WorkingDirectory
    exit $code
} catch {
    [Console]::Error.WriteLine("[run-blocking] $($_.Exception.Message)")
    exit 2
}
