#requires -Version 7.2
param(
    [ValidateSet('all', 'encyclopedia', 'game-data')]
    [string]$Only = 'all'
)

$ErrorActionPreference = 'Stop'

# Writes the raw-deflate blobs the launcher embeds (`include_bytes!`) for the
# data packs, so the shipped executable carries ~1/5 of the JSON text. The
# crates decode them with `flate2`'s `DeflateDecoder`; `cargo test` guard tests
# fail when a blob no longer decodes to its asset.
#
# Run after regenerating a pack:
#   ./scripts/build-encyclopedia.ps1    (calls this with -Only encyclopedia)
#   ./scripts/build-game-data.ps1       (calls this with -Only game-data)

$repository = Split-Path -Parent $PSScriptRoot
$assets = Join-Path $repository 'assets'

function Compress-Asset {
    param([string]$Name)

    $source = Join-Path $assets $Name
    $target = "$source.deflate"
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "未找到资源：$source" }

    $bytes = [IO.File]::ReadAllBytes($source)
    $buffer = [IO.MemoryStream]::new()
    $deflate = [IO.Compression.DeflateStream]::new(
        $buffer, [IO.Compression.CompressionLevel]::SmallestSize, $true)
    try {
        $deflate.Write($bytes, 0, $bytes.Length)
    } finally {
        $deflate.Dispose()
    }
    $compressed = $buffer.ToArray()
    $buffer.Dispose()

    # Round-trip before writing: a mismatch means the blob would be unusable.
    $verify = [IO.MemoryStream]::new($compressed, $false)
    $inflate = [IO.Compression.DeflateStream]::new($verify, [IO.Compression.CompressionMode]::Decompress)
    $restored = [IO.MemoryStream]::new()
    try {
        $inflate.CopyTo($restored)
    } finally {
        $inflate.Dispose()
        $verify.Dispose()
    }
    $round = $restored.ToArray()
    $restored.Dispose()
    if ($round.Length -ne $bytes.Length) { throw "$Name 的压缩往返长度不一致" }
    for ($i = 0; $i -lt $bytes.Length; $i++) {
        if ($round[$i] -ne $bytes[$i]) { throw "$Name 的压缩往返内容不一致（偏移 $i）" }
    }

    $existing = if (Test-Path -LiteralPath $target) { [IO.File]::ReadAllBytes($target) } else { $null }
    if ($null -eq $existing -or -not [Linq.Enumerable]::SequenceEqual($existing, $compressed)) {
        [IO.File]::WriteAllBytes($target, $compressed)
    }

    $ratio = [double]$bytes.Length / [Math]::Max(1, $compressed.Length)
    Write-Host ("{0}：{1:N0} → {2:N0} 字节（{3:N2}x）" -f $Name, $bytes.Length, $compressed.Length, $ratio)
}

foreach ($name in @('encyclopedia.json', 'game-data.json')) {
    if ($Only -ne 'all' -and $Only -ne $name.Replace('.json', '')) { continue }
    Compress-Asset -Name $name
}
