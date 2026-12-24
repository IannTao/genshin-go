#requires -Version 7.2
param(
    [string[]]$Page = @('home'),
    [string]$OutDir = '.scratch/ui-review',
    [int]$WideWidth = 1040,
    [int]$WideHeight = 720,
    [int]$NarrowWidth = 760,
    [int]$NarrowHeight = 600,
    [int]$MaxWidth = 1920,
    [int]$MaxHeight = 1080,
    [switch]$Seeded,
    [switch]$Foreground
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$pageCatalog = [ordered]@{
    home         = 'nav-home'
    game         = 'nav-game'
    account      = 'nav-account'
    profile      = 'nav-profile'
    wishes       = 'nav-wishes'
    inventory    = 'nav-inventory'
    achievements = 'nav-achievements'
    encyclopedia = 'nav-encyclopedia'
    plugins      = 'nav-plugins'
    settings     = 'nav-settings'
}
$pageAliases = @{
    playtime  = 'game'
    community = 'account'
}

$selectedKeys = [Collections.Generic.List[string]]::new()
foreach ($item in $Page) {
    $key = $item.Trim().ToLowerInvariant()
    if ($pageAliases.ContainsKey($key)) {
        $key = $pageAliases[$key]
    }
    if ($key -eq 'all') {
        foreach ($allKey in $pageCatalog.Keys) {
            if (-not $selectedKeys.Contains($allKey)) {
                $selectedKeys.Add($allKey)
            }
        }
        continue
    }
    if (-not $pageCatalog.Contains($key)) {
        $valid = ($pageCatalog.Keys -join ', ')
        throw "未知页面标识 '$item'；可选值：$valid, all"
    }
    if (-not $selectedKeys.Contains($key)) {
        $selectedKeys.Add($key)
    }
}
if ($selectedKeys.Count -eq 0) {
    throw '至少需要指定一个页面'
}

if (-not (Get-Command nsh -ErrorAction SilentlyContinue)) {
    throw '未找到 nsh（预期位于 PATH）'
}

$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$pluginCatalog = Join-Path $repoRoot 'tests' 'data' 'plugin-catalog.json'
$gameData = Join-Path $repoRoot 'assets' 'game-data-v2.json'
$encyclopedia = Join-Path $repoRoot 'assets' 'encyclopedia-v3.json'
$captureFixture = Join-Path $repoRoot 'crates' 'core' 'src' 'capture' 'testdata' 'login_handshake.json'

foreach ($required in @($pluginCatalog, $gameData, $encyclopedia, $captureFixture)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        throw "缺少离线夹具文件：$required"
    }
}

$resolvedOutRoot = if ([IO.Path]::IsPathRooted($OutDir)) {
    [IO.Path]::GetFullPath($OutDir)
} else {
    [IO.Path]::GetFullPath((Join-Path $repoRoot $OutDir))
}

$targets = [Collections.Generic.List[hashtable]]::new()
$generatedShots = [Collections.Generic.List[hashtable]]::new()
foreach ($key in $selectedKeys) {
    $pageDir = Join-Path $resolvedOutRoot $key
    New-Item -ItemType Directory -Path $pageDir -Force | Out-Null
    $relDir = [IO.Path]::GetRelativePath($repoRoot, $pageDir).Replace('\', '/')
    $targets.Add(@{
        key = $key
        nav = "id:$($pageCatalog[$key])"
        dir = $relDir
    })
    foreach ($variant in @('light-wide', 'dark-wide', 'dark-narrow', 'light-narrow', 'light-max', 'dark-max')) {
        $generatedShots.Add(@{
            key     = $key
            variant = $variant
            path    = (Join-Path $pageDir "$key-$variant.png")
        })
    }
}

$tempRoot = [IO.Path]::TrimEndingDirectorySeparator((Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName)
$testData = Join-Path $tempRoot ('genshin-go-shots-' + [guid]::NewGuid())
$createdDirectory = New-Item -ItemType Directory -Path $testData

$previousDataDir = $env:GENSHIN_GO_DATA_DIR
$previousAppData = $env:APPDATA
$previousPluginCatalog = $env:GENSHIN_GO_PLUGIN_CATALOG
$previousGameData = $env:GENSHIN_GO_GAME_DATA
$previousEncyclopedia = $env:GENSHIN_GO_ENCYCLOPEDIA
$previousEncyclopediaUrl = $env:GENSHIN_GO_ENCYCLOPEDIA_URL
$previousEncyclopediaAutoRefresh = $env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH
$previousImageCacheOrigin = $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN
$previousCaptureFixture = $env:GENSHIN_GO_CAPTURE_FIXTURE

$runId = [guid]::NewGuid().ToString('N').Substring(0, 8)
$tempTestName = "_capture_ui_$runId.test.tsx"
$tempTestPath = Join-Path $repoRoot $tempTestName
$targetsJson = ConvertTo-Json -InputObject @($targets) -Compress
$seededJs = if ($Seeded) { 'true' } else { 'false' }

$tsx = @"
import { open, test } from "nsh/test";

test("capture ui four-state screenshots", async () => {
  // Open the production TSX application entry (nsh.json has no Rust root, so
  // "." is App.tsx): the native BridgeHost performs the Ready handshake before
  // AppShell mounts, and the viewport resizes that visible window for screenshots.
  const app = await open(".", { width: $WideWidth, height: $WideHeight, colorScheme: "light" });
  const targets: Array<{ key: string; nav: string; dir: string }> = $targetsJson;
  const seeded = $seededJs;
  for (const target of targets) {
    await app.setViewport($WideWidth, $WideHeight);
    await app.setColorScheme("light");
    await app.press(target.nav);
    await app.wait(120);
    await app.screenshot(target.dir + "/" + target.key + "-light-wide.png");

    await app.setColorScheme("dark");
    await app.wait(120);
    await app.screenshot(target.dir + "/" + target.key + "-dark-wide.png");

    await app.setViewport($NarrowWidth, $NarrowHeight);
    await app.wait(120);
    const shell = app.layout("id:launcher-page-shell");
    const title = app.layout("id:launcher-page-title");
    if (!shell || !title) {
      throw new Error(target.key + ": 760x600 shell or title layout missing");
    }
    const padding = title.x - shell.x;
    if (Math.abs(padding - 12) > 1.5) {
      throw new Error(target.key + ": 760x600 narrow padding should be 12px, got " + padding + " (shell=" + JSON.stringify(shell) + ", title=" + JSON.stringify(title) + ")");
    }
    if (seeded && target.key === "home") {
      const copy = app.layout("id:launcher-home-copy");
      const image = app.layout("id:launcher-home-landscape");
      if (!copy || !image) {
        throw new Error("home: 760x600 hero copy or landscape layout missing");
      }
      const stacked = image.y >= copy.y + copy.height - 0.5;
      if (stacked) {
        if (copy.width < 320 || image.width < 320) {
          throw new Error("home: 760x600 stacked hero should span the narrow card, got copy=" + JSON.stringify(copy) + ", image=" + JSON.stringify(image));
        }
      } else if (copy.width > 260) {
        throw new Error("home: 760x600 narrow hero copy width should stay near 236px, got " + JSON.stringify(copy));
      }
    }
    if (seeded && target.key === "wishes") {
      const standard = app.layout("id:wish-pool-standard");
      const character = app.layout("id:wish-pool-character");
      if (!standard || !character || character.y <= standard.y) {
        throw new Error("wishes: 760x600 must stack pool cards in one column: standard=" + JSON.stringify(standard) + ", character=" + JSON.stringify(character));
      }
    }
    if (seeded && target.key === "encyclopedia") {
      const card = app.layout("id:encyclopedia-card-characters-aether");
      if (!card || card.width < 180) {
        throw new Error("encyclopedia: 760x600 must drop to two columns: card=" + JSON.stringify(card));
      }
    }
    if (seeded && target.key === "achievements") {
      if (!app.shows("id:achievement-collection-switch") || app.shows("id:achievement-collection-sidebar")) {
        throw new Error("achievements: 760x600 must use the narrow single-column collection selector");
      }
    }
    await app.screenshot(target.dir + "/" + target.key + "-dark-narrow.png");

    await app.setColorScheme("light");
    await app.wait(120);
    await app.screenshot(target.dir + "/" + target.key + "-light-narrow.png");

    await app.setViewport($MaxWidth, $MaxHeight);
    await app.setColorScheme("light");
    await app.wait(120);
    await app.screenshot(target.dir + "/" + target.key + "-light-max.png");

    await app.setColorScheme("dark");
    await app.wait(120);
    await app.screenshot(target.dir + "/" + target.key + "-dark-max.png");
  }
}, 300000);
"@

Push-Location $repoRoot
try {
    $utf8NoBom = [Text.UTF8Encoding]::new($false)
    [IO.File]::WriteAllText($tempTestPath, $tsx, $utf8NoBom)

    $isolatedRoaming = Join-Path $createdDirectory.FullName 'roaming'
    New-Item -ItemType Directory -Path $isolatedRoaming -Force | Out-Null
    $env:APPDATA = $isolatedRoaming
    $env:GENSHIN_GO_DATA_DIR = $createdDirectory.FullName
    $env:GENSHIN_GO_PLUGIN_CATALOG = $pluginCatalog
    $env:GENSHIN_GO_GAME_DATA = $gameData
    Remove-Item Env:GENSHIN_GO_ENCYCLOPEDIA -ErrorAction SilentlyContinue
    $env:GENSHIN_GO_ENCYCLOPEDIA_URL = 'http://127.0.0.1:9/encyclopedia-v3.json'
    $env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = 'off'
    $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = ''
    $env:GENSHIN_GO_CAPTURE_FIXTURE = $captureFixture

    if ($Seeded) {
        & cargo run --locked -p genshin-go-workbench --example seed_ui_fixture -- $createdDirectory.FullName
        if ($LASTEXITCODE -ne 0) {
            throw "seed_ui_fixture 夹具初始化失败（退出码 $LASTEXITCODE）"
        }
    }

    $nshArgs = @('test', $tempTestName, '--target', 'windows')
    if ($Foreground) {
        $nshArgs += '--foreground'
    }
    & nsh @nshArgs
    if ($LASTEXITCODE -ne 0) {
        throw "nsh test 截图失败（退出码 $LASTEXITCODE）"
    }

    Add-Type -AssemblyName System.Drawing
    $lumaByPage = @{}

    Write-Host '已生成 UI 四态截图：'
    foreach ($shot in $generatedShots) {
        $png = $shot.path
        if (-not (Test-Path -LiteralPath $png -PathType Leaf)) {
            throw "未找到预期截图产物：$png"
        }
        $size = (Get-Item -LiteralPath $png).Length
        if ($size -le 0) {
            throw "截图文件为空：$png"
        }

        $bmp = [System.Drawing.Bitmap]::FromFile($png)
        try {
            $imgW = $bmp.Width
            $imgH = $bmp.Height
            if ($imgW -le 0 -or $imgH -le 0) {
                throw "截图尺寸无效：$png ($imgW x $imgH)"
            }
            $nonBlack = 0
            $lumaSum = 0.0
            $sampleCount = 0
            for ($gx = 0; $gx -lt 5; $gx++) {
                $sx = [Math]::Clamp([int][Math]::Floor($imgW * ($gx + 1) / 6.0), 0, $imgW - 1)
                for ($gy = 0; $gy -lt 5; $gy++) {
                    $sy = [Math]::Clamp([int][Math]::Floor($imgH * ($gy + 1) / 6.0), 0, $imgH - 1)
                    $px = $bmp.GetPixel($sx, $sy)
                    if ($px.R -gt 0 -or $px.G -gt 0 -or $px.B -gt 0) {
                        $nonBlack++
                    }
                    $lumaSum += ($px.R + $px.G + $px.B) / 3.0
                    $sampleCount++
                }
            }
            if ($nonBlack -eq 0) {
                throw "检测到纯黑帧（5x5 采样全为 #000000）：$png"
            }
            $meanLuma = $lumaSum / $sampleCount
        } finally {
            $bmp.Dispose()
        }

        if (-not $lumaByPage.ContainsKey($shot.key)) {
            $lumaByPage[$shot.key] = @{}
        }
        $lumaByPage[$shot.key][$shot.variant] = $meanLuma
        Write-Host ("  {0} ({1} bytes, {2}x{3}, meanLuma={4:F1})" -f $png, $size, $imgW, $imgH, $meanLuma)
    }

    foreach ($key in $selectedKeys) {
        $lightLuma = $lumaByPage[$key]['light-wide']
        $darkLuma = $lumaByPage[$key]['dark-wide']
        if ($lightLuma -le $darkLuma) {
            throw ("页面 '$key' 浅色/深色主题亮度异常：light-wide={0:F1} <= dark-wide={1:F1}" -f $lightLuma, $darkLuma)
        }
        $lightMaxLuma = $lumaByPage[$key]['light-max']
        $darkMaxLuma = $lumaByPage[$key]['dark-max']
        if ($lightMaxLuma -le $darkMaxLuma) {
            throw ("页面 '$key' 最大化视口亮度异常：light-max={0:F1} <= dark-max={1:F1}" -f $lightMaxLuma, $darkMaxLuma)
        }
    }
} finally {
    Pop-Location
    if (Test-Path -LiteralPath $tempTestPath) {
        Remove-Item -LiteralPath $tempTestPath -Force
    }
    $env:GENSHIN_GO_DATA_DIR = $previousDataDir
    $env:APPDATA = $previousAppData
    $env:GENSHIN_GO_PLUGIN_CATALOG = $previousPluginCatalog
    $env:GENSHIN_GO_GAME_DATA = $previousGameData
    $env:GENSHIN_GO_ENCYCLOPEDIA = $previousEncyclopedia
    $env:GENSHIN_GO_ENCYCLOPEDIA_URL = $previousEncyclopediaUrl
    $env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = $previousEncyclopediaAutoRefresh
    $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = $previousImageCacheOrigin
    $env:GENSHIN_GO_CAPTURE_FIXTURE = $previousCaptureFixture
    $resolvedTestData = Get-Item -LiteralPath $createdDirectory.FullName -Force
    if ($resolvedTestData.PSIsContainer -and
        $resolvedTestData.FullName -eq $testData -and
        $resolvedTestData.Parent.FullName -eq $tempRoot -and
        -not ($resolvedTestData.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        Remove-Item -LiteralPath $resolvedTestData.FullName -Recurse -Force
    }
}
