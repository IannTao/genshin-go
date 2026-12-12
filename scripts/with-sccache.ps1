<#
.SYNOPSIS
    用 sccache 包装一次 cargo 调用，不改变仓库的默认构建配置。

.DESCRIPTION
    issue #167 的评估结论：sccache 只在“换工作区/换分支导致 target 全冷”时
    有收益，因此保持可选。本脚本只在当前进程里临时设置 RUSTC_WRAPPER=sccache，
    不会写入 .cargo/config.toml；没有安装 sccache 的人直接跑 cargo 不受影响。

    默认把 CARGO_INCREMENTAL 设为 0：sccache 0.21 默认不缓存增量编译
    （-C incremental），开着增量时工作区 crate 永远 miss，还会持续写缓存。
    需要保留增量编译时，先自行设置 CARGO_INCREMENTAL=1 再运行本脚本。

.EXAMPLE
    ./scripts/with-sccache.ps1 clippy -p genshin-go-workbench --all-targets

.EXAMPLE
    ./scripts/with-sccache.ps1 test -p genshin-go-workbench --lib

.NOTES
    缓存目录沿用 sccache 默认（Windows 通常是 %LOCALAPPDATA%\Mozilla\sccache），
    可用 SCCACHE_DIR 覆盖；清理缓存用 sccache --stop-server 后删除缓存目录。
    依据与数据见 docs/performance/sccache.md。
#>
#requires -Version 7.2

$ErrorActionPreference = 'Stop'

$cargoArgs = @($args)
if ($cargoArgs.Count -eq 0) {
    Write-Host '用法：./scripts/with-sccache.ps1 <cargo 参数...>'
    Write-Host '示例：./scripts/with-sccache.ps1 test -p genshin-go-workbench --lib'
    exit 2
}

$sccache = Get-Command sccache -CommandType Application -ErrorAction SilentlyContinue |
    Select-Object -First 1
if (-not $sccache) {
    throw '未找到 sccache。安装方式见 docs/performance/sccache.md（scoop install sccache / winget install Mozilla.sccache / cargo install sccache）。'
}

$env:RUSTC_WRAPPER = $sccache.Source
if (-not $env:CARGO_INCREMENTAL) { $env:CARGO_INCREMENTAL = '0' }

# 触发客户端自动拉起后台服务；已在运行则直接返回统计，不会重复启动。
& $sccache --show-stats | Out-Null

& cargo @cargoArgs
$code = $LASTEXITCODE

$raw = & $sccache --show-stats --stats-format json | ConvertFrom-Json
$stats = $raw.stats
$hits = ($stats.cache_hits.counts.PSObject.Properties.Value | Measure-Object -Sum).Sum
$misses = ($stats.cache_misses.counts.PSObject.Properties.Value | Measure-Object -Sum).Sum
if ($null -eq $hits) { $hits = 0 }
if ($null -eq $misses) { $misses = 0 }
$total = $hits + $misses
$rate = if ($total -gt 0) { '{0:P0}' -f ($hits / $total) } else { 'n/a' }
$cacheDir = if ($env:SCCACHE_DIR) { $env:SCCACHE_DIR } else { 'sccache 默认目录' }
Write-Host "sccache 累计：$hits 命中 / $misses 未命中（命中率 $rate）；缓存 $([math]::Round($raw.cache_size / 1MB, 0)) MiB，目录 $cacheDir"

exit $code
