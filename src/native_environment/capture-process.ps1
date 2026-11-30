# Runs elevated: starts a filtered pktmon capture for the game ports and
# relays raw pcap snapshots back to the non-elevated launcher.
# Decryption, matching, aggregation and export deliberately stay in the launcher.
$ErrorActionPreference = 'Stop'
$connection = [Net.Sockets.TcpClient]::new()
$pktmon = Join-Path $env:SystemRoot 'System32\pktmon.exe'
$root = Join-Path $env:TEMP ('genshin-go-capture-' + $PID)
$etl = Join-Path $root 'capture.etl'
$snapshot = Join-Path $root 'snapshot.etl'
$pcap = Join-Path $root 'capture.pcap'
$stream = $null
$started = $false
try {
    New-Item -ItemType Directory -Path $root -Force | Out-Null
    $connection.Connect([Net.IPAddress]::Loopback, $port)
    $stream = $connection.GetStream()
    $stream.ReadTimeout = 5000
    $reader = [IO.StreamReader]::new($stream)
    if ($reader.ReadLine() -cne $token) { return }

    # pktmon filters are system-wide; this helper owns them for its lifetime.
    & $pktmon filter remove 2>&1 | Out-Null
    # Game login and sync UDP ports from ADR-0012.
    foreach ($gamePort in 22101, 22102) {
        & $pktmon filter add -p $gamePort 2>&1 | Out-Null
    }
    & $pktmon start --capture --comp nics --pkt-size 0 --file-name $etl 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        $stream.WriteByte(0)
        return
    }
    $started = $true
    $stream.WriteByte(1)

    $lastLength = -1
    while (-not $connection.Client.Poll(250000, [Net.Sockets.SelectMode]::SelectRead)) {
        Start-Sleep -Milliseconds 250
        if (-not (Test-Path -LiteralPath $etl -PathType Leaf)) { continue }
        try {
            Copy-Item -LiteralPath $etl -Destination $snapshot -Force -ErrorAction Stop
            Remove-Item -LiteralPath $pcap -Force -ErrorAction SilentlyContinue
            & $pktmon etl2pcap $snapshot -o $pcap 2>&1 | Out-Null
            if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $pcap -PathType Leaf)) { continue }
            $bytes = [IO.File]::ReadAllBytes($pcap)
        } catch {
            continue
        }
        if ($bytes.Length -eq 0 -or $bytes.Length -eq $lastLength) { continue }
        $lastLength = $bytes.Length
        $header = [byte[]]@(
            [byte](($bytes.Length -shr 24) -band 0xFF),
            [byte](($bytes.Length -shr 16) -band 0xFF),
            [byte](($bytes.Length -shr 8) -band 0xFF),
            [byte]($bytes.Length -band 0xFF)
        )
        $stream.Write($header, 0, 4)
        $stream.Write($bytes, 0, $bytes.Length)
        $stream.Flush()
    }
} finally {
    if ($started) {
        & $pktmon stop 2>&1 | Out-Null
        & $pktmon filter remove 2>&1 | Out-Null
    }
    if ($null -ne $connection) { $connection.Dispose() }
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}
