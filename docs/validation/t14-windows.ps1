#requires -Version 7.2
param([switch]$Native)

$ErrorActionPreference = 'Stop'
$testRoot = Join-Path $PSScriptRoot ('.t14-' + [guid]::NewGuid())
$testFile = Join-Path $testRoot 'wishes.test.ts'
$data = Join-Path ([IO.Path]::GetTempPath()) ('genshin-go-wishes-' + [guid]::NewGuid())
$previousDataDir = $env:GENSHIN_GO_DATA_DIR

function Write-Uigf($Path, $Version, $Groups, [switch]$WithOtherGame) {
    $archive = @{
        info = @{
            version = $Version
            export_timestamp = '1760000000'
            export_app = 'T14 validation'
            export_app_version = '1'
        }
        hk4e = $Groups
    }
    if ($WithOtherGame) { $archive.hkrpg = @() }
    $archive | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $Path -Encoding utf8
}

function Invoke-WishTest($Paths, $Steps) {
    $pathsJson = ConvertTo-Json -InputObject $Paths -Compress
    $source = @"
import { expect, open, test } from "nsh/test";

test("Windows wish records", async () => {
  const app = await open("../../../nsh.json", { width: 1024, height: 1000 });
  const paths: Record<string, string> = $pathsJson;
  await app.press("祈愿分析");
  await app.waitFor("UIGF 规范");
  const create = async (uid: string) => {
    await app.press("角色资料");
    await app.type("game-uid", uid);
    await app.press("创建 UID 数据空间");
    await app.press("祈愿分析");
  };
  const select = async (uid: string) => {
    await app.press("角色资料");
    await app.press("切换至 UID：" + uid);
    await app.press("祈愿分析");
  };
  const removeHistory = async (uid: string) => {
    await app.press("角色资料");
    await app.press("资料管理");
    app.onDialog(() => "确认删除 UID：" + uid);
    await app.press("删除历史记录");
    await app.waitFor("已清除 UID " + uid + " 的本机历史记录");
    await app.press("祈愿分析");
  };
  const read = async (path: string) => {
    if (!app.shows("id:wish-import-panel")) await app.press("导入 UIGF");
    await app.clear("uigf-file");
    await app.type("uigf-file", path);
    await app.press("开始导入");
  };
  const waitForPrefix = async (prefix: string) =>
    app.waitUntil(() => app.texts().some(line => line.startsWith(prefix)));
  $Steps
}, 90000);
"@
    Set-Content -LiteralPath $testFile -Value $source -Encoding utf8
    $targetArgument = if ($Native) { @('--target', 'windows') } else { @() }
    nsh test $testFile @targetArgument
    if ($LASTEXITCODE -ne 0) { throw "Windows 祈愿记录测试失败（退出码 $LASTEXITCODE）" }
}

Push-Location (Join-Path $PSScriptRoot '../..')
try {
    $null = New-Item -ItemType Directory -Path $data, $testRoot
    $appData = Join-Path $data 'Genshin-Go'
    $env:GENSHIN_GO_DATA_DIR = $appData
    Write-Host "本次验证的数据目录（运行后保留） $data"

    $paths = @{
        initial = Join-Path $data 'initial.json'
        merge = Join-Path $data 'merge.json'
        old = Join-Path $data 'old.json'
        invalid = Join-Path $data 'invalid.json'
        duplicateKey = Join-Path $data 'duplicate-key.json'
        broken = Join-Path $data 'broken.json'
        ambiguous = Join-Path $data 'ambiguous.json'
    }
    $first = @{
        id = '1000000000000000001'; item_id = '10000002'; name = '神里绫华'
        time = '2025-10-09 16:00:00'; rank_type = '5'; gacha_type = '400'; uigf_gacha_type = '301'
    }
    $conflict = $first.Clone()
    $conflict.item_id = '10000003'
    $second = @{
        id = '1000000000000000002'; item_id = '11401'; name = '西风剑'
        time = '2025-10-09 09:00:00'; rank_type = '4'; gacha_type = '302'; uigf_gacha_type = '302'
    }
    $duplicate = $first.Clone()
    $duplicate.time = '2025-10-09 08:00:00'
    $invalid = $first.Clone()
    $invalid.Remove('item_id')
    $withoutRank = $first.Clone()
    $withoutRank.Remove('rank_type')
    $otherRank = $first.Clone()
    $otherRank.rank_type = '4'
    Write-Uigf $paths.initial 'v4.0' @(@{ uid = 123456789; timezone = 8; list = @($withoutRank) })
    Write-Uigf $paths.ambiguous 'v4.2' @(@{ uid = 123456789; timezone = 8; list = @($first, $otherRank) })
    Write-Uigf $paths.merge 'v4.1' @(
        @{ uid = '123456789'; timezone = 0; list = @($duplicate, $conflict, $second) }
        @{ timezone = 8; list = @($first) }
    ) -WithOtherGame
    Write-Uigf $paths.invalid 'v4.2' @(@{ uid = '123456789'; timezone = 8; list = @($invalid) })
    '{"info":{"uigf_version":"v3.0"},"list":[]}' | Set-Content -LiteralPath $paths.old
    '{"info":' | Set-Content -LiteralPath $paths.broken
    (Get-Content -LiteralPath $paths.initial -Raw).Replace('"id":', '"id": "1", "id":') |
        Set-Content -LiteralPath $paths.duplicateKey

    # A file at the backup directory blocks the backup without touching the wish table.
    $null = New-Item -ItemType Directory -Path $appData
    $blockedBackup = Join-Path $appData 'wish-backups'
    $null = New-Item -ItemType File -Path $blockedBackup
    Invoke-WishTest $paths @'
  await read(paths.initial);
  await app.waitFor("请先创建 UID 123456789 的数据空间");
  await app.press("取消导入");
  await create("123456789");
  await read(paths.initial);
  await waitForPrefix("导入失败：导入前备份失败");
  await app.waitFor("UID 123456789 暂无祈愿记录");
'@
    Remove-Item -LiteralPath $blockedBackup

    Invoke-WishTest $paths @'
  await read(paths.initial);
  await waitForPrefix("已导入 UID 123456789 的祈愿记录：新增 1，重复 0，冲突 0。导入前备份：");
  await app.waitFor("神里绫华");
  await app.waitFor("2025-10-09 16:00:00");
  expect(app.shows("id:wish-detail-row-1000000000000000001 >> text:角色")).toBe(true);
  expect(app.shows("id:wish-detail-row-1000000000000000001 >> text:未知")).toBe(true);
  await read(paths.merge);
  await app.waitFor("选择 UIGF 导入归属");
  await app.waitFor("已跳过其他游戏数据：崩坏：星穹铁道");
  await app.waitFor("导入至 UID 123456789：新增 1，重复 1，冲突 1");
  await app.press("备份并导入");
  await waitForPrefix("已导入 UID 123456789 的祈愿记录：新增 1，重复 1，冲突 1。导入前备份：");
  await app.waitFor("西风剑");
  await app.waitFor("2025-10-09 17:00:00");
  await app.press("导出 UIGF v4.2");
  await waitForPrefix("UID 123456789 的 UIGF v4.2 已导出：");

  await create("987654321");
  await read(paths.merge);
  await app.press("记录组 2（UID 无法识别 · 1 条）");
  await app.waitFor("文件 UID 无法识别，请明确选择导入目标");
  expect(app.texts()).not.toContain("备份并导入");
  await app.press("导入至 UID 987654321");
  await app.waitFor("导入至 UID 987654321：新增 1，重复 0，冲突 0");
  await app.press("备份并导入");
  await waitForPrefix("已导入 UID 987654321 的祈愿记录：新增 1，重复 0，冲突 0。导入前备份：");
  await app.waitFor("2025-10-09 16:00:00");
  expect(app.texts()).not.toContain("西风剑");
'@

    $exports = @(Get-ChildItem -LiteralPath (Join-Path $appData 'wish-exports') -Filter 'UIGF-123456789-*.json' -File)
    if ($exports.Count -ne 1) { throw '应为首个 UID 生成一个导出文件' }
    $paths.exported = $exports[0].FullName
    $export = Get-Content -LiteralPath $paths.exported -Raw | ConvertFrom-Json
    if ($export.info.version -ne 'v4.2' -or $export.hk4e[0].uid -ne '123456789' -or
        $export.hk4e[0].timezone -ne 0 -or $export.hk4e[0].list.Count -ne 2 -or
        $export.hk4e[0].list[1].item_id -ne $first.item_id -or
        $export.hk4e[0].list[1].id -cne $first.id) {
        throw '导出版本、UID、时间或记录错误'
    }
    $backupCounts = @(Get-ChildItem -LiteralPath $blockedBackup -Filter 'UIGF-123456789-*.json' -File |
        ForEach-Object {
            $backup = Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json
            if ($backup.PSObject.Properties.Name.Count -ne 2 -or $backup.hk4e[0].uid -ne '123456789') {
                throw '备份应仅包含所选 UID 的 UIGF 祈愿记录'
            }
            if ($backup.hk4e[0].list.Count -eq 1 -and $backup.hk4e[0].list[0].id -cne $first.id) {
                throw '第二次导入备份应包含第一次导入的记录'
            }
            $backup.hk4e[0].list.Count
        } | Sort-Object)
    if (($backupCounts -join ',') -ne '0,1') { throw '两次备份应分别包含零条和一条导入前记录' }

    Invoke-WishTest $paths @'
  await app.waitFor("UID 987654321 的抽卡明细");
  await app.waitFor("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  await select("123456789");
  await app.waitFor("共 2 条 · 第 1/1 页 · 时间 UTC+8");
  await read(paths.exported);
  await waitForPrefix("导入至 UID 123456789：新增 0，重复 2，冲突 0");
  expect(app.texts()).not.toContain("备份并导入");

  await read(paths.old);
  await app.waitFor("不支持 UIGF v3.0，请选择 v4.0–v4.2 文件");
  await read(paths.invalid);
  await waitForPrefix("UIGF 字段无效：missing field");
  await read(paths.duplicateKey);
  await waitForPrefix("UIGF 字段无效：duplicate field");
  await read(paths.broken);
  await waitForPrefix("UIGF JSON 损坏：");
  await read(paths.ambiguous);
  await waitForPrefix("导入至 UID 123456789：新增 0，重复 0，冲突 2");
  await app.waitFor("共 2 条 · 第 1/1 页 · 时间 UTC+8");

  await removeHistory("123456789");
  await app.waitFor("UID 123456789 暂无祈愿记录");
  await read(paths.exported);
  await waitForPrefix("已导入 UID 123456789 的祈愿记录：新增 2，重复 0，冲突 0。导入前备份：");
  await app.waitFor("共 2 条 · 第 1/1 页 · 时间 UTC+8");
  await select("987654321");
  await app.waitFor("共 1 条 · 第 1/1 页 · 时间 UTC+8");
'@

    $paths.statistics = Join-Path $data 'statistics.json'
    function New-StatWish($Id, $Pool, $Rank, $Time = '2025-10-10 00:00:00') {
        $item = switch ($Rank) {
            '5' { '10000003' }
            '4' { '10000034' }
            default { '11301' }
        }
        $wish = @{
            id = [string]$Id; item_id = $item; time = $Time
            gacha_type = $Pool; uigf_gacha_type = $(if ($Pool -eq '400') { '301' } else { $Pool })
        }
        if ($null -ne $Rank) { $wish.rank_type = $Rank }
        return $wish
    }
    $statistics = @(
        (New-StatWish 100 '301' '3')
        (New-StatWish 99 '400' '5')
        (New-StatWish 98 '301' 'invalid')
        (New-StatWish 101 '400' '4')
        (New-StatWish 102 '302' '3')
        (New-StatWish 103 '500' '5')
        (New-StatWish 104 '500' $null)
        (New-StatWish 105 '500' '3')
        (New-StatWish 106 '100' '4')
    )
    $statistics += @(200..289 | ForEach-Object { New-StatWish $_ '200' '3' })
    Write-Uigf $paths.statistics 'v4.2' @(@{ uid = '234567890'; timezone = 8; list = $statistics })

    Invoke-WishTest $paths @'
  await create("234567890");
  await app.waitFor("UID 234567890 暂无祈愿记录");
  await read(paths.statistics);
  await waitForPrefix("已导入 UID 234567890 的祈愿记录：新增 99，重复 0，冲突 0。导入前备份：");
  await app.waitFor("UID 234567890 的祈愿统计 · 共 99 抽");
  const expected = [
    "常驻祈愿",
    "90 抽",
    "5★ 平均",
    "5★ 统计",
    "4★ 统计",
    "3★ 统计",
    "角色活动祈愿",
    "4 抽",
    "5★ 平均 / UP",
    "- / - (0)",
    "星级未知",
    "武器活动祈愿",
    "1 抽",
    "集录与溯光祈愿",
    "3 抽",
    "距上次五星未知（90 抽上限）· 已导入末尾记录与保底规则不符",
    "距上次五星：2 / 90 抽 · 最多再抽 88 次",
    "距上次五星未知（80 抽上限）· 缺少五星记录 · 已导入末尾至少 1 抽未出五星",
    "距上次五星未知（90 抽上限）· 近期有星级未知记录 · 已导入末尾至少 1 抽未出五星",
    "集录与溯光共享 90 抽保底（UIGF 代码 500），估算需要两个祈愿的完整近期记录。",
  ];
  for (const line of expected) await app.waitFor(line);
  expect(app.shows("id:wish-pool-standard >> text:90 [100.00%]")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:1 [25.00%]")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:物品 10000003")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:歪")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:≥1")).toBe(true);
  expect(app.shows("id:wish-pool-weapon >> text:1 [100.00%]")).toBe(true);
  expect(app.shows("id:wish-pool-chronicled >> text:1 [33.33%]")).toBe(true);
  const cardTitles = ["常驻祈愿", "角色活动祈愿", "武器活动祈愿", "集录与溯光祈愿"];
  const positions = cardTitles.map(title => app.texts().indexOf(title));
  expect(positions).toEqual([...positions].sort((left, right) => left - right));

  await app.waitFor("UID 234567890 的抽卡明细");
  await app.waitFor("共 99 条 · 第 1/2 页 · 时间 UTC+8");
  await app.press("id:wish-filter-pool-character");
  await app.waitFor("共 4 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-99 >> text:≥1/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-101 >> text:≥3/10")).toBe(true);
  expect(app.shows("id:wish-detail-row-100 >> text:—")).toBe(true);
  expect(app.shows("id:wish-detail-row-98 >> text:?")).toBe(true);
  expect(app.shows("id:wish-detail-row-99 >> text:2025-10-10 00:00:00")).toBe(true);
  await app.press("id:wish-filter-rarity-5");
  await app.waitFor("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  await app.press("id:wish-filter-kind-weapon");
  await app.waitFor("当前筛选条件下没有匹配的祈愿记录");
  await app.press("id:wish-filter-rarity-all");
  await app.press("id:wish-filter-kind-all");
  await app.press("id:wish-filter-pool-all");
  await app.waitFor("共 99 条 · 第 1/2 页 · 时间 UTC+8");
  expect(app.texts()).toContain("新手池 · 1 抽");
  await app.press("id:wish-filter-pool-beginner");
  await app.waitFor("共 1 条 · 第 1/1 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-106 >> text:4★")).toBe(true);
  await app.press("id:wish-filter-pool-all");
  await app.waitFor("共 99 条 · 第 1/2 页 · 时间 UTC+8");

  await app.press("wish-pool-character-four-star");
  await app.waitFor("物品 10000034");
  expect(app.shows("id:wish-pool-character >> text:≥3")).toBe(true);
  expect(app.shows("id:wish-pool-character >> text:距上次四星：0 / 10 抽")).toBe(true);
  await app.press("wish-pool-character-five-star");
  await app.waitFor("物品 10000003");
  await app.waitFor(
    "保底估算要求最近一次对应星级至今的同池记录完整；历史缺失或存在星级未知记录时，仅能确定已导入末尾至少未出货的抽数范围，UIGF 无法确认是否漏抽或漏导入。",
  );
  await app.press("下一页");
  await app.waitFor("共 99 条 · 第 2/2 页 · 时间 UTC+8");
  expect(app.shows("id:wish-detail-row-106 >> text:≥1/10")).toBe(true);
  expect(app.shows("id:wish-detail-row-103 >> text:≥1/90")).toBe(true);
  expect(app.shows("id:wish-detail-row-104 >> text:?")).toBe(true);
  expect(app.shows("id:wish-detail-row-99 >> text:2025-10-10 00:00:00")).toBe(true);
  for (const line of expected) expect(app.texts()).toContain(line);
  await read(paths.statistics);
  await waitForPrefix("导入至 UID 234567890：新增 0，重复 99，冲突 0");
  expect(app.texts()).not.toContain("备份并导入");
  for (const line of expected) expect(app.texts()).toContain(line);

  await select("987654321");
  await app.waitFor("UID 987654321 的祈愿统计 · 共 1 抽");
  expect(app.texts()).toContain("1 抽");
  for (const line of ["90 抽", "4 抽", "3 抽"]) {
    expect(app.texts()).not.toContain(line);
  }
  await select("234567890");
  await removeHistory("234567890");
  await app.waitFor("UID 234567890 暂无祈愿记录");
  for (const line of ["90 抽", "4 抽", "3 抽", "1 [25.00%]", "1 [33.33%]"]) {
    expect(app.texts()).not.toContain(line);
  }
'@
} finally {
    $env:GENSHIN_GO_DATA_DIR = $previousDataDir
    Remove-Item -LiteralPath $testFile -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $testRoot -ErrorAction SilentlyContinue
    Pop-Location
}
