#requires -Version 7.2
$ErrorActionPreference = 'Stop'

# Keep Chinese check output readable in Windows terminals.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

. (Join-Path $PSScriptRoot 'semver.ps1')

function Strip-RustLineComment([string]$line) {
    $inStr = $false
    $escaped = $false
    for ($i = 0; $i -lt $line.Length; $i++) {
        $ch = $line[$i]
        if ($inStr) {
            if ($escaped) {
                $escaped = $false
            } elseif ($ch -eq '\') {
                $escaped = $true
            } elseif ($ch -eq '"') {
                $inStr = $false
            }
            continue
        }
        if ($ch -eq '"') {
            $inStr = $true
            continue
        }
        if ($ch -eq '/' -and ($i + 1) -lt $line.Length -and $line[$i + 1] -eq '/') {
            return $line.Substring(0, $i)
        }
    }
    return $line
}

function Get-CargoPackageVersion([string]$content) {
    $inPackage = $false
    foreach ($line in ($content -split "`n")) {
        if ($line -match '^\s*\[package\]\s*$') {
            $inPackage = $true
            continue
        }
        if ($inPackage -and $line -match '^\s*\[') { return $null }
        if ($inPackage -and $line -match '^\s*version\s*=\s*"([^"]+)"') { return $Matches[1] }
    }
    return $null
}

function Get-CargoLockVersion([string]$content, [string]$packageName) {
    $match = [regex]::Match(
        $content,
        '(?ms)\[\[package\]\]\r?\nname = "' + [regex]::Escape($packageName) + '"\r?\nversion = "([^"]+)"')
    if ($match.Success) { return $match.Groups[1].Value }
    return $null
}

Push-Location (Join-Path $PSScriptRoot '..')
try {
    Write-Host 'Rust 格式检查'
    cargo fmt --check
    if ($LASTEXITCODE -ne 0) {
        throw "cargo fmt --check 失败（退出码 $LASTEXITCODE）"
    }

    Write-Host '零宽字符检查'
    $allFiles = @(
        git ls-files '*.rs' '*.ts' '*.tsx' '*.md' '*.ps1' '*.json'
        git ls-files --others --exclude-standard '*.rs' '*.ts' '*.tsx' '*.md' '*.ps1' '*.json'
    ) | Select-Object -Unique | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf }

    $rawZeroWidth = '[\u200B\u200C\u200D]'
    $escapedZeroWidth = '\\u\{200[BbCcDd]\}'
    $zeroWidthHits = [Collections.Generic.List[object]]::new()
    foreach ($file in $allFiles) {
        $hits = Select-String -LiteralPath $file -Pattern $rawZeroWidth
        foreach ($hit in $hits) { $zeroWidthHits.Add($hit) }
        if ($file -match '\.(rs|ts|tsx)$') {
            $escapedHits = Select-String -LiteralPath $file -Pattern $escapedZeroWidth
            foreach ($hit in $escapedHits) { $zeroWidthHits.Add($hit) }
        }
    }
    if ($zeroWidthHits.Count) {
        $zeroWidthHits | ForEach-Object { Write-Host "$($_.Path):$($_.LineNumber): $($_.Line.Trim())" }
        throw '检测到源码或文档包含零宽字符（U+200B..U+200D）'
    }

    Write-Host '架构边界与依赖分层检查'
    $archViolations = [Collections.Generic.List[string]]::new()

    # 1. crates/core 禁止依赖任何 nsh-* crate
    if (Select-String -LiteralPath 'crates/core/Cargo.toml' -Pattern '(?m)^\s*nsh-') {
        $archViolations.Add('crates/core/Cargo.toml 不得依赖任何 nsh-* UI crate')
    }

    # 2. crates/genshin-data 保持纯数据层：不得依赖 UI、网络或平台特定 crate
    $genshinDataManifest = 'crates/genshin-data/Cargo.toml'
    if (Test-Path -LiteralPath $genshinDataManifest -PathType Leaf) {
        $genshinDataRaw = Get-Content -LiteralPath $genshinDataManifest -Raw -Encoding UTF8
        $forbiddenDependencies = '(?m)^\s*(nsh-[a-z0-9-]+|reqwest|hyper|tokio|winit|windows|winapi|objc2|cocoa|gtk4?|glib|webkit2gtk|zbus)\s*='
        if ($genshinDataRaw -match $forbiddenDependencies) {
            $archViolations.Add('crates/genshin-data 不得依赖 UI、网络或平台特定 crate（见 crates/genshin-data/README.md）')
        }
        if ($genshinDataRaw -match '(?m)^\s*\[target\.') {
            $archViolations.Add('crates/genshin-data 不得声明平台特定的 [target.*] 依赖')
        }
    }

    # 2c. genshin-data-gen 保持独立：桌面启动器与工作台不得依赖生成器
    $generatorManifest = 'crates/genshin-data-gen/Cargo.toml'
    if (Test-Path -LiteralPath $generatorManifest -PathType Leaf) {
        foreach ($manifest in @('apps/desktop/Cargo.toml', 'crates/workbench/Cargo.toml', 'crates/core/Cargo.toml', 'crates/ui/Cargo.toml', 'tests/.fixture/Cargo.toml')) {
            if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) { continue }
            $candidate = Get-Content -LiteralPath $manifest -Raw -Encoding UTF8
            if ($candidate -match '(?m)^\s*genshin-data-gen\s*=') {
                $archViolations.Add("$manifest 不得依赖 genshin-data-gen（生成器必须留在桌面端依赖图之外）")
            }
        }
        foreach ($package in @('nsh-app-genshin-go', 'genshin-go-workbench')) {
            $tree = (& cargo tree --locked -p $package -e normal --prefix none 2>$null | Out-String)
            if ($LASTEXITCODE -ne 0) {
                $archViolations.Add("cargo tree -p $package 失败，无法确认 genshin-data-gen 依赖隔离")
            }
            elseif ($tree -match '(?m)^genshin-data-gen\s') {
                $archViolations.Add("$package 的运行时依赖图包含 genshin-data-gen")
            }
        }
    }

    # 2b. crates/ui 保持纯 UI 设计系统层：不得依赖业务、数据、网络、数据库或平台特定 crate
    $uiManifest = 'crates/ui/Cargo.toml'
    if (Test-Path -LiteralPath $uiManifest -PathType Leaf) {
        $uiRaw = Get-Content -LiteralPath $uiManifest -Raw -Encoding UTF8
        $forbiddenUiDeps = '(?m)^\s*(genshin-go-core|genshin-go-workbench|genshin-data|genshin-go-proxy-protocol|reqwest|hyper|tokio|rusqlite|winit|windows|winapi|objc2|cocoa|gtk4?|glib|webkit2gtk|zbus)\s*='
        if ($uiRaw -match $forbiddenUiDeps) {
            $archViolations.Add('crates/ui 不得依赖业务、数据、网络、数据库或平台特定 crate（见 crates/ui/README.md）')
        }
        if ($uiRaw -match '(?m)^\s*\[target\.') {
            $archViolations.Add('crates/ui 不得声明平台特定的 [target.*] 依赖')
        }
    }

    # 3. 禁止已退役脚本或闭源第三方二进制残留
    foreach ($forbidden in @('inject-process.ps1', 'scanner-process.ps1', 'ApiServer.dll', 'RelicService.db')) {
        $found = @(git ls-files "*$forbidden" 2>$null)
        if ($found.Count -gt 0) {
            $archViolations.Add("仓库不得保留已退役/闭源产物：$($found -join ', ')")
        }
    }

    # 4. 源码边界：只读核心/工作台禁止游戏内存 API；禁止绕过 local_db 直连 SQLite；game_install 禁止嵌套 tokio runtime；genshin-data 禁止磁盘/网络/进程 API
    $rustSources = @(
        git ls-files 'apps/*.rs' 'crates/*.rs'
        git ls-files --others --exclude-standard 'apps/*.rs' 'crates/*.rs'
    ) | Select-Object -Unique | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf }

    foreach ($file in $rustSources) {
        $lines = Get-Content -LiteralPath $file -Encoding UTF8
        $isCoreOrWorkbench = $file.StartsWith('crates/core/src/') -or $file.StartsWith('crates/workbench/src/') -or $file.StartsWith('crates/ui/src/')
        $isPluginInjector = $file -eq 'crates/workbench/src/native_environment/inject.rs'
        $isLocalDb = $file -eq 'crates/core/src/local_db.rs' -or $file.StartsWith('crates/core/src/local_db/')
        $isGameInstall = $file -eq 'crates/workbench/src/game_install.rs' -or $file.StartsWith('crates/workbench/src/game_install/')
        $isGenshinData = $file.StartsWith('crates/genshin-data/')
        $isUiCrate = $file.StartsWith('crates/ui/')

        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $code = Strip-RustLineComment $lines[$idx]
            $lineNo = $idx + 1
            if ($isCoreOrWorkbench -and -not $isPluginInjector -and $code -match '\b(ReadProcessMemory|WriteProcessMemory)\b') {
                $archViolations.Add("${file}:${lineNo}: 仅 crates/agent 与 native_environment/inject.rs 可调用进程内存读写 API")
            }
            if (-not $isLocalDb -and $code -match '\bConnection::open(_with_flags)?\b') {
                $archViolations.Add("${file}:${lineNo}: 禁止绕过 crates/core/src/local_db 直接调用 rusqlite Connection::open")
            }
            if ($isGameInstall -and $code -match '\bnew_current_thread\b') {
                $archViolations.Add("${file}:${lineNo}: game_install 禁止自建嵌套 tokio current-thread runtime，应复用传入 Handle")
            }
            if ($isGenshinData -and $code -match '\bstd::(fs|net|process)\b') {
                $archViolations.Add("${file}:${lineNo}: genshin-data 是纯数据层，不得使用 std::fs / std::net / std::process（见 crates/genshin-data/README.md）")
            }
            if ($isUiCrate -and $code -match '\bstd::(fs|net|process)\b') {
                $archViolations.Add("${file}:${lineNo}: crates/ui 是纯 UI 设计系统层，不得使用 std::fs / std::net / std::process（见 crates/ui/README.md）")
            }
        }
    }

    # 4. 内置抓包主词条映射必须完全来自 game-data-v2 的 mainProps，不得在源码里
    #    重新硬编码 ReliquaryMainPropExcelConfigData 的 ID 集合。
    $hardcodedMainPropIds = '(?<![\w.])(?:10_00[1-8]|10_9[5-9]0|13_0(?:0[1-9]|10)|14_00[1-9]|15_0(?:0[1-9]|1[0-5])|30_9[3-9]0|50_8[89]0|50_9[0-9]0)(?![\w])'
    foreach ($file in $rustSources) {
        if (-not $file.StartsWith('crates/core/src/capture/')) { continue }
        if ($file -match '(^|/)tests\.rs$|(^|/)tests/' -or $file -match 'testdata') { continue }
        $lines = Get-Content -LiteralPath $file -Encoding UTF8
        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $code = Strip-RustLineComment $lines[$idx]
            $lineNo = $idx + 1
            if ($code -match $hardcodedMainPropIds) {
                $archViolations.Add("${file}:${lineNo}: 禁止硬编码圣遗物主词条 ID，映射必须来自 game-data-v2 的 mainProps 表")
            }
            if ($code -match '\b(main_stat_key|main_prop_map)\s*\(') {
                $archViolations.Add("${file}:${lineNo}: 禁止源码内置圣遗物主词条映射函数，请通过 GameData resolver 查询 mainProps")
            }
        }
    }

    # 4b. 业务消费端不得重新内嵌旧静态材料键映射，也不得读取手工成长规则文件。
    foreach ($file in $rustSources) {
        if (-not ($file.StartsWith('crates/core/src/') -or $file.StartsWith('crates/workbench/src/'))) { continue }
        if ($file -match '(^|/)tests\.rs$|(^|/)tests/' -or $file -match 'testdata') { continue }
        $lines = Get-Content -LiteralPath $file -Encoding UTF8
        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $code = Strip-RustLineComment $lines[$idx]
            $lineNo = $idx + 1
            if ($code -match 'growth-material-good-keys|weapon-growth-zh-cn|achievement-catalog-zh-cn|growth-rules\.json') {
                $archViolations.Add("${file}:${lineNo}: 禁止在业务源码中内嵌或读取旧静态材料/成长规则文件，请改用运行时游戏资料包")
            }
        }
    }

    if ($archViolations.Count) {
        $archViolations | ForEach-Object { Write-Host $_ }
        throw "检测到 $($archViolations.Count) 处架构边界违规"
    }

    Write-Host '工作台 UI 规范门禁检查'
    $uiViolations = [Collections.Generic.List[string]]::new()
    $workbenchSources = $rustSources | Where-Object { $_.StartsWith('crates/ui/src/') -or $_.StartsWith('crates/workbench/src/') }
    $allowedTextSizes = @(11.0, 12.0, 13.0, 14.0, 16.0, 20.0, 30.0)
    $pseudoIcons = '[▴▾▸▹►▲▼☑☐☒★☆✓✔✕✖●○■□◆◇]'

    foreach ($file in $workbenchSources) {
        $isWorkbenchTest = $file -match '(^|/)tests\.rs$|(^|/)tests/'
        $isTokenSource = $file -eq 'crates/ui/src/tokens.rs'
        $isSharedUiPrimitive = $file.StartsWith('crates/ui/src/')
        $lines = Get-Content -LiteralPath $file -Encoding UTF8
        $inConstBlock = $false
        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $raw = $lines[$idx]
            $code = Strip-RustLineComment $raw
            $lineNo = $idx + 1

            # 1. 禁止 NSH 默认 theme() 调用回流
            if ($code -match '\btheme\(\)') {
                $uiViolations.Add("${file}:${lineNo}: 禁止调用 NSH 默认 theme()，请使用共享语义令牌")
            }

            # 2. 禁止纯黑文本/背景（豁免 DIALOG_BACKDROP 常量定义）
            if ($code -match '\bblack\(\)' -or ($code -match '0x0000_0000|#000000' -and $code -notmatch '\bDIALOG_BACKDROP\b')) {
                $uiViolations.Add("${file}:${lineNo}: 禁止使用纯黑 black() / 0x0000_0000 / #000000（正文/主操作用 INK/PRIMARY_BG）")
            }

            # 3. 禁止矩形圆角逃逸：只允许 RADIUS_INDICATOR(2px)、RADIUS_CONTROL(6px) 或字面量 2/6px
            if ($code -match '\.rounded_(lg|xl|2xl)\s*\(') {
                $uiViolations.Add("${file}:${lineNo}: 禁止使用大于 6px 的圆角辅助方法（.rounded_lg/xl/2xl）")
            }
            foreach ($rm in [regex]::Matches($code, '\.rounded\s*\(\s*px\(\s*([^)]*?)\s*\)\s*\)')) {
                $radius = $rm.Groups[1].Value.Trim()
                if ($radius -notin @('2', '2.0', '6', '6.0', 'RADIUS_INDICATOR', 'RADIUS_CONTROL', 'RADIUS_INNER')) {
                    $uiViolations.Add("${file}:${lineNo}: 矩形圆角必须以 2px/6px 或 RADIUS_INDICATOR/RADIUS_CONTROL 表达，禁止 4px/5px 与动态圆角：$radius")
                }
            }

            # 4. 禁止在函数体内内联 AdaptiveColor::rgb(...)（仅允许顶层 const 语义令牌声明）
            if ($code -match '^\s*(?:pub(?:\([^)]*\))?\s+)?const\s+[A-Z0-9_]+.*\[') {
                $inConstBlock = $true
            }
            if ($code -match '\bAdaptiveColor::rgb\s*\(') {
                $isTopLevelConst = $code -match '^(?:pub(?:\([^)]*\))?\s+)?const\s+[A-Z0-9_]+:'
                if (-not $isTopLevelConst -and -not $inConstBlock) {
                    $uiViolations.Add("${file}:${lineNo}: 禁止在函数体或组件装配代码中内联 AdaptiveColor::rgb(...)，请抽为语义 const 令牌")
                }
                # 4b. 颜色单源全仓强制：仅 crates/ui/src/tokens.rs（及测试夹具）可声明 AdaptiveColor::rgb(...)
                if (-not $isWorkbenchTest -and -not $isTokenSource) {
                    $uiViolations.Add("${file}:${lineNo}: 禁止在 crates/ui/src/tokens.rs 之外定义 AdaptiveColor::rgb(...)，请复用共享语义令牌")
                }
            }
            if ($inConstBlock -and $code -match '^\s*\];') {
                $inConstBlock = $false
            }

            # 5. 禁止自建独立深浅主题 Signal<bool>（必须使用 nsh_core::prelude::dark() 单源状态）
            if ($code -match '\b(is_dark|dark_mode|theme_dark)\s*:\s*Signal<\s*bool\s*>') {
                $uiViolations.Add("${file}:${lineNo}: 禁止缓存独立深浅主题 Signal<bool>，请直接读取 dark() 并通过 set_color_scheme 切换")
            }

            if (-not $isWorkbenchTest) {
                # 6. 全仓 4px 间距/内边距网格全仓强制（豁免 0/1/2 细件）
                foreach ($sm in [regex]::Matches($code, '\.(p|px|py|gap)\s*\(\s*px\(\s*([0-9]+(?:\.[0-9]+)?)\s*\)\s*\)')) {
                    $val = [double]$sm.Groups[2].Value
                    if ($val -gt 2.0 -and ($val % 4.0) -ne 0.0) {
                        $uiViolations.Add("${file}:${lineNo}: .$($sm.Groups[1].Value)(px(${val})) 不在 4px 间距网格内")
                    }
                }

                # 7. 字号白名单全仓强制（仅允许 11/12/13/14/16/20/30px）
                foreach ($tm in [regex]::Matches($code, '\.text_size\s*\(\s*px\(\s*([0-9]+(?:\.[0-9]+)?)\s*\)\s*\)')) {
                    $size = [double]$tm.Groups[1].Value
                    if ($size -notin $allowedTextSizes) {
                        $uiViolations.Add("${file}:${lineNo}: 字号 ${size}px 不在桌面端白名单（11/12/13/14/16/20/30px）内")
                    }
                }

                # 7b. Unicode 伪图标全仓强制（统一改用 genshin_go_ui::icons + icon_svg）
                if ($code -match $pseudoIcons) {
                    $uiViolations.Add("${file}:${lineNo}: 禁止使用 Unicode 伪图标，请改用 genshin_go_ui::icons 的 SVG 图标")
                }

                # 7c. 4px 尺寸网格全仓强制（宽高/最小最大尺寸仅允许 0/1/2 细件或 4 的倍数）
                foreach ($dm in [regex]::Matches($code, '\.(w|h|min_w|max_w|min_h|max_h|size)\s*\(\s*px\(\s*([0-9]+(?:\.[0-9]+)?)\s*\)\s*\)')) {
                    $dim = [double]$dm.Groups[2].Value
                    if ($dim -gt 2.0 -and ($dim % 4.0) -ne 0.0) {
                        $uiViolations.Add("${file}:${lineNo}: .$($dm.Groups[1].Value)(px($dim)) 不在 4px 尺寸网格内")
                    }
                }

                # 7d. 品牌名统一使用 Genshin-Go
                if ($code -match 'Genshin Go') {
                    $uiViolations.Add("${file}:${lineNo}: 品牌名必须写 Genshin-Go")
                }

                # 8. rounded_full() 胶囊圆角全仓收口（仅 crates/ui/src/ 共享原语可调用）
                if (-not $isSharedUiPrimitive -and $code -match '\.rounded_full\s*\(') {
                    $uiViolations.Add("${file}:${lineNo}: 禁止在共享原语之外直接调用 .rounded_full()，请复用 pill_badge / toggle_switch / status_dot / progress_bar")
                }

                # 9. 键盘焦点注册全仓强制（仅 crates/ui/src/keyboard.rs 可调用 .on_press）
                if ($file -ne 'crates/ui/src/keyboard.rs' -and $code -match '\.on_press\s*\(') {
                    $uiViolations.Add("${file}:${lineNo}: 禁止业务代码裸写 .on_press(...)，请通过 genshin_go_ui::keyboard::register_button* 注册交互焦点")
                }
            }

            # 12. 业务页排版原语：crates/workbench 禁止裸字号与未设字号/颜色的裸 text(...)
            if ($file.StartsWith('crates/workbench/src/') -and -not $isWorkbenchTest) {
                if ($code -match '\.text_size\s*\(\s*px\(\s*[0-9]') {
                    $uiViolations.Add("${file}:${lineNo}: 业务页禁止裸字号 .text_size(px(...))，请使用 crates/ui::typography 原语")
                }
                if ($code -match '(?<![\w.])text\s*\(') {
                    $uiViolations.Add("${file}:${lineNo}: 业务页禁止裸 text(...)，请使用 crates/ui::typography 原语（page_title/detail_title/card_heading/control_text/body_text/muted_text/meta_text/eyebrow_text/tabular_value）")
                }
                # 13. 禁止手写 PRIMARY_BG / DANGER_SOLID_BG（必须走 primary_button* / danger_button* 防错原语）
                if ($code -match '\.bg\s*\(\s*(PRIMARY_BG|DANGER_SOLID_BG)\s*\)') {
                    $uiViolations.Add("${file}:${lineNo}: 业务页禁止手写 .bg(PRIMARY_BG/DANGER_SOLID_BG)，请使用 primary_button* / danger_button* 原语保证文字对比度")
                }
                # 14. 禁止对次按钮原语再套 secondary_button_style 覆写
                if ($code -match '\bsecondary_button_style\s*\(\s*(action_button|button|reactive_action_button)\b') {
                    $uiViolations.Add("${file}:${lineNo}: 次按钮原语已自带标准次按钮外观，禁止重复包裹 secondary_button_style(...)")
                }
                # 15. 禁止在空闲无操作时渲染「暂无…」Notice::info 占位横幅
                if ($code -match 'Notice::info\s*\(\s*"暂无') {
                    $uiViolations.Add("${file}:${lineNo}: 禁止渲染空闲态「暂无…」Notice::info 横幅，请直接返回 None")
                }
            }
        }
    }

    # 9b. 共享图标集描边统一为 stroke-width="2"。
    $iconSetPath = 'crates/ui/src/icons.rs'
    if (Test-Path -LiteralPath $iconSetPath) {
        $iconLines = Get-Content -LiteralPath $iconSetPath -Encoding UTF8
        for ($idx = 0; $idx -lt $iconLines.Count; $idx++) {
            $line = $iconLines[$idx]
            if ($line -notmatch '<svg') { continue }
            if ($line -notmatch 'stroke-width="2"') {
                $uiViolations.Add("${iconSetPath}:$($idx + 1): SVG 图标必须使用 stroke-width=""2""")
            }
        }
    }

    # 10. crates/workbench 禁止裸 input()：必须经 register_input / styled_input 挂载焦点。
    foreach ($file in ($workbenchSources | Where-Object { $_.StartsWith('crates/workbench/src/') })) {
        if ($file -match '(^|/)tests\.rs$|(^|/)tests/') { continue }
        $codeLines = @(Get-Content -LiteralPath $file -Encoding UTF8 | ForEach-Object { Strip-RustLineComment $_ })
        $joined = $codeLines -join "`n"
        foreach ($match in [regex]::Matches($joined, '(?<![\w.])input\s*\(\s*\)')) {
            $prefix = $joined.Substring(0, $match.Index)
            $statementStart = $prefix.LastIndexOf(';')
            $window = if ($statementStart -ge 0) { $prefix.Substring($statementStart + 1) } else { $prefix }
            if ($window -notmatch '\b(register_input|styled_input)\s*\(') {
                $lineNo = ($prefix -split "`n").Count
                $uiViolations.Add("${file}:${lineNo}: 禁止直接使用裸 input()，请通过 register_input / styled_input() 挂载焦点")
            }
        }
    }

    # 11. 业务代码禁止绕过共享 confirm_dialog 调用原生 alert_dialog / dialog()。
    foreach ($file in ($workbenchSources | Where-Object { $_.StartsWith('crates/workbench/src/') })) {
        if ($file -match '(^|/)tests\.rs$|(^|/)tests/') { continue }
        $lines = @(Get-Content -LiteralPath $file -Encoding UTF8)
        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $code = Strip-RustLineComment $lines[$idx]
            $lineNo = $idx + 1
            if ($code -match '\balert_dialog\b') {
                $uiViolations.Add("${file}:${lineNo}: 禁止使用 nsh_base::alert_dialog，请迁移到 genshin_go_ui::components::confirm_dialog")
            }
            if ($code -match '\bnsh_base::dialog\s*\(') {
                # 内容型弹窗必须位于 with_modal_scope 内（焦点陷阱与归还），否则视为绕过 confirm_dialog。
                $windowStart = [Math]::Max(0, $idx - 120)
                $window = ($lines[$windowStart..$idx] -join "`n")
                if ($window -notmatch '\bwith_modal_scope\s*\(') {
                    $uiViolations.Add("${file}:${lineNo}: 禁止在业务代码直接调用 nsh_base::dialog() 绕过 confirm_dialog；内容型弹窗必须包在 with_modal_scope 中")
                }
            }
        }
    }

    if ($uiViolations.Count) {
        $uiViolations | ForEach-Object { Write-Host $_ }
        throw "检测到 $($uiViolations.Count) 处工作台 UI 规范违规"
    }

    Write-Host 'TSX 设计与组件规范门禁检查（颜色单源/7 档字号/4px 间距/<=6px 圆角/伪图标/高危确认弹窗）'
    $tsxViolations = [Collections.Generic.List[string]]::new()
    $tsxSources = @(
        git ls-files '*.ts' '*.tsx'
        git ls-files --others --exclude-standard '*.ts' '*.tsx'
    ) | Select-Object -Unique | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf }
    $allowedTsxFontSizes = @(11.0, 12.0, 13.0, 14.0, 16.0, 20.0, 30.0)

    # TSX/TS 源码统一收拢在 ui/；禁止在仓库根 src/ 下新增或保留 TS/TSX 文件。
    $legacyRootSrcSources = @($tsxSources | Where-Object { $_ -match '^src/' })
    if ($legacyRootSrcSources.Count -gt 0) {
        $tsxViolations.Add("根 src/ 已迁移至 ui/，禁止在 src/ 下新增或保留 TS/TSX 源码：$($legacyRootSrcSources -join ', ')")
    }

    foreach ($file in $tsxSources) {
        $lines = Get-Content -LiteralPath $file -Encoding UTF8
        $isTokenSource = $file -eq 'ui/design/tokens.ts'
        $isSharedComponent = $file -eq 'ui/design/components.tsx'
        $isIconSet = $file -eq 'ui/design/icons.ts'
        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $code = $lines[$idx]
            $lineNo = $idx + 1

            # 1. 颜色单源：只有 ui/design/tokens.ts 可以声明字面色值。
            if (-not $isTokenSource) {
                if ($code -match '#[0-9a-fA-F]{3,8}\b') {
                    $tsxViolations.Add("${file}:${lineNo}: 禁止 TSX 硬编码十六进制颜色，请消费 ui/design/tokens.ts 的语义令牌")
                }
                if ($code -match '\b(?:rgba?|hsla?)\s*\(') {
                    $tsxViolations.Add("${file}:${lineNo}: 禁止 TSX 使用 rgb()/rgba()/hsl()/hsla() 颜色逃逸，请消费 ui/design/tokens.ts")
                }
                if ($code -match '\b(?:bg|text|border|ring|fill|stroke)-\[[^\]]*(?:#|rgb|hsl)') {
                    $tsxViolations.Add("${file}:${lineNo}: 禁止 TSX Tailwind 任意颜色值逃逸，请消费 ui/design/tokens.ts")
                }
            }

            # 2. 7 档桌面字号白名单（11/12/13/14/16/20/30px）。
            foreach ($fm in [regex]::Matches($code, 'fontSize\s*:\s*([0-9]+(?:\.[0-9]+)?)')) {
                $size = [double]$fm.Groups[1].Value
                if ($size -notin $allowedTsxFontSizes) {
                    $tsxViolations.Add("${file}:${lineNo}: TSX 字号 ${size}px 不在桌面端 7 档白名单（11/12/13/14/16/20/30px）内")
                }
            }
            foreach ($fm in [regex]::Matches($code, 'text-\[([0-9]+(?:\.[0-9]+)?)px\]')) {
                $size = [double]$fm.Groups[1].Value
                if ($size -notin $allowedTsxFontSizes) {
                    $tsxViolations.Add("${file}:${lineNo}: TSX 任意字号 ${size}px 不在桌面端 7 档白名单内")
                }
            }

            # 3. 4px 间距网格：内边距/外边距/间隙仅允许 0/1/2px 细件或 4 的倍数。
            foreach ($sm in [regex]::Matches($code, '\b(?:padding|paddingTop|paddingRight|paddingBottom|paddingLeft|paddingHorizontal|paddingVertical|margin|marginTop|marginRight|marginBottom|marginLeft|marginHorizontal|marginVertical|gap|rowGap|columnGap)\s*:\s*(-?[0-9]+(?:\.[0-9]+)?)')) {
                $val = [Math]::Abs([double]$sm.Groups[1].Value)
                if ($val -gt 2 -and ($val % 4) -ne 0) {
                    $tsxViolations.Add("${file}:${lineNo}: TSX 间距 ${val}px 不在 4px 网格内")
                }
            }
            foreach ($sm in [regex]::Matches($code, '\b(?:p|px|py|pt|pr|pb|pl|m|mx|my|mt|mr|mb|ml|gap|gap-x|gap-y)-\[(-?[0-9]+(?:\.[0-9]+)?)px\]')) {
                $val = [Math]::Abs([double]$sm.Groups[1].Value)
                if ($val -gt 2 -and ($val % 4) -ne 0) {
                    $tsxViolations.Add("${file}:${lineNo}: TSX 间距类 ${val}px 不在 4px 网格内")
                }
            }

            # 4. 圆角 <= 6px；胶囊 999px 仅共享设计系统原语（ui/design/components.tsx）可声明。
            foreach ($rm in [regex]::Matches($code, '\b(?:borderRadius|borderTopLeftRadius|borderTopRightRadius|borderBottomLeftRadius|borderBottomRightRadius)\s*:\s*([0-9]+(?:\.[0-9]+)?)')) {
                $radius = [double]$rm.Groups[1].Value
                if ($radius -gt 6 -and -not ($isSharedComponent -and $radius -eq 999)) {
                    $tsxViolations.Add("${file}:${lineNo}: TSX 圆角 ${radius}px 超过 6px 上限（胶囊仅限 ui/design/components.tsx 共享原语）")
                }
            }
            if ($code -match '\brounded-(?:lg|xl|2xl|3xl)\b') {
                $tsxViolations.Add("${file}:${lineNo}: 禁止 TSX 使用大于 6px 的圆角类（rounded-lg/xl/2xl/3xl）")
            }
            foreach ($rm in [regex]::Matches($code, '\brounded-\[([0-9]+(?:\.[0-9]+)?)px\]')) {
                $radius = [double]$rm.Groups[1].Value
                if ($radius -gt 6) {
                    $tsxViolations.Add("${file}:${lineNo}: TSX 任意圆角 ${radius}px 超过 6px 上限")
                }
            }

            # 5. 禁止 Unicode 字符伪图标，统一使用 ui/design/icons.ts 的 stroke-width=2 SVG 图标集。
            if ($code -match $pseudoIcons) {
                $tsxViolations.Add("${file}:${lineNo}: 禁止 TSX 使用 Unicode 伪图标，请使用 ui/design/icons.ts 的 SVG 图标集")
            }

            # 6. 高危确认弹窗必须复用 ConfirmDialog，禁止业务 TSX 绕过。
            if (-not $isSharedComponent) {
                if ($code -match '\bAlertDialog\b') {
                    $tsxViolations.Add("${file}:${lineNo}: 禁止业务 TSX 直接调用 AlertDialog，请复用 ui/design/components.tsx 的 ConfirmDialog")
                }
                if ($code -match '<\s*Dialog\b') {
                    $tsxViolations.Add("${file}:${lineNo}: 禁止业务 TSX 直接挂载 Dialog，请复用 ui/design/components.tsx 的 ConfirmDialog")
                }
            }
        }

        # 7. TSX 共享图标集的每个 SVG 必须统一 stroke-width="2"。
        if ($isIconSet) {
            for ($idx = 0; $idx -lt $lines.Count; $idx++) {
                if ($lines[$idx] -notmatch '<svg') { continue }
                if ($lines[$idx] -notmatch 'stroke-width="2"') {
                    $tsxViolations.Add("${file}:$($idx + 1): TSX SVG 图标必须使用 stroke-width=""2""")
                }
            }
        }
    }

    if ($tsxViolations.Count) {
        $tsxViolations | ForEach-Object { Write-Host $_ }
        throw "检测到 $($tsxViolations.Count) 处 TSX 设计与组件规范违规"
    }

    Write-Host '测试与脚本真实数据目录隔离检查'
    $isolationViolations = [Collections.Generic.List[string]]::new()

    # 1. 脚本（.ps1）禁止默认指向用户真实数据目录；显式 -UseLiveData 分支用 live-ok 标记豁免。
    $scriptFiles = @(
        git ls-files '*.ps1'
        git ls-files --others --exclude-standard '*.ps1'
    ) | Select-Object -Unique | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf }
    foreach ($file in $scriptFiles) {
        if ($file -eq 'scripts/check-static.ps1') { continue }
        $lines = @(Get-Content -LiteralPath $file -Encoding UTF8)
        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $line = $lines[$idx]
            $lineNo = $idx + 1
            if ($line -match 'live-ok' -or $line -match 'UseLiveData') { continue }
            if ($line -match '\$env:LOCALAPPDATA\b' -and $line -match 'Genshin-Go|launcher\.sqlite3') {
                $isolationViolations.Add("${file}:${lineNo}: 禁止脚本默认指向用户真实数据目录，请改用隔离临时目录或显式 -UseLiveData 分支")
            }
            if ($line -match 'AppData[/\\]Local[/\\]Genshin-Go') {
                $isolationViolations.Add("${file}:${lineNo}: 禁止硬编码用户真实数据目录绝对路径")
            }
        }
    }

    # 2. Rust：只有生产默认解析（local_db/files.rs）可引用 LOCALAPPDATA；
    #    测试源码禁止 resolve_default / WorkbenchRuntime::native()（会落到真实目录）。
    foreach ($file in $rustSources) {
        $isTestSource = $file -match '(^|/)tests\.rs$' -or $file -match '(^|/)tests/'
        $lines = @(Get-Content -LiteralPath $file -Encoding UTF8)
        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $code = Strip-RustLineComment $lines[$idx]
            $lineNo = $idx + 1
            if ($file -ne 'crates/core/src/local_db/files.rs' -and $code -match '"LOCALAPPDATA"') {
                $isolationViolations.Add("${file}:${lineNo}: 禁止在生产默认解析之外引用 LOCALAPPDATA，测试应使用隔离临时目录")
            }
            if ($isTestSource -and $code -match '\bresolve_default\b') {
                $isolationViolations.Add("${file}:${lineNo}: 测试源码禁止调用 AppDataDir::resolve_default，请用 AppDataDir::new(临时目录)")
            }
            if ($isTestSource -and $code -match 'WorkbenchRuntime::native\s*\(\s*\)') {
                $isolationViolations.Add("${file}:${lineNo}: 测试源码禁止 WorkbenchRuntime::native()，请用 headless(Ok(AppDataDir::new(临时目录)))")
            }
            if ($code -match 'AppData[/\\]Local[/\\]Genshin-Go') {
                $isolationViolations.Add("${file}:${lineNo}: 禁止硬编码用户真实数据目录绝对路径")
            }
        }
    }

    # 3. TS/TSX 测试禁止引用真实数据目录。
    foreach ($file in ($allFiles | Where-Object { $_ -match '\.(ts|tsx)$' })) {
        $lines = @(Get-Content -LiteralPath $file -Encoding UTF8)
        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $line = $lines[$idx]
            $lineNo = $idx + 1
            if ($line -match '\bLOCALAPPDATA\b' -or $line -match 'AppData[/\\]Local[/\\]Genshin-Go') {
                $isolationViolations.Add("${file}:${lineNo}: TS 测试禁止指向用户真实数据目录，请由宿主注入隔离目录")
            }
        }
    }

    # 4. 正向守卫：关键脚本的隔离/显式开关不得被删改。
    $inspectRaw = Get-Content -LiteralPath 'scripts/inspect-sqlite.ps1' -Raw -Encoding UTF8
    if ($inspectRaw -notmatch '\[switch\]\$UseLiveData') {
        $isolationViolations.Add('scripts/inspect-sqlite.ps1 必须提供显式 -UseLiveData 开关')
    }
    if ($inspectRaw -notmatch 'OpenReadOnly') {
        $isolationViolations.Add('scripts/inspect-sqlite.ps1 必须以只读方式打开数据库')
    }
    $checkWindowsRaw = Get-Content -LiteralPath 'scripts/check-windows.ps1' -Raw -Encoding UTF8
    if ($checkWindowsRaw -notmatch '\$env:GENSHIN_GO_DATA_DIR\s*=') {
        $isolationViolations.Add('scripts/check-windows.ps1 必须用隔离 GENSHIN_GO_DATA_DIR 运行根测试')
    }
    if ($checkWindowsRaw -notmatch '\$env:APPDATA\s*=' -or $checkWindowsRaw -notmatch 'APPDATA\s*=\s*\$parallelRootRoamingDir') {
        $isolationViolations.Add('scripts/check-windows.ps1 必须为根项目与隔离夹具分别隔离 APPDATA（NSH 运行器日志目录）')
    }
    $measureRaw = Get-Content -LiteralPath 'scripts/measure-memory.ps1' -Raw -Encoding UTF8
    $measureAssign = $measureRaw.IndexOf('$env:GENSHIN_GO_DATA_DIR =')
    if ($measureAssign -lt 0 -or $measureAssign -gt $measureRaw.IndexOf('Start-Process')) {
        $isolationViolations.Add('scripts/measure-memory.ps1 必须在启动应用前设置隔离 GENSHIN_GO_DATA_DIR')
    }
    $devLaunchRaw = Get-Content -LiteralPath 'scripts/dev-launch.ps1' -Raw -Encoding UTF8
    $devLaunchAssign = $devLaunchRaw.IndexOf('$env:GENSHIN_GO_DATA_DIR =')
    if ($devLaunchAssign -lt 0 -or $devLaunchAssign -gt $devLaunchRaw.IndexOf('Start-Process')) {
        $isolationViolations.Add('scripts/dev-launch.ps1 必须在启动应用前设置隔离 GENSHIN_GO_DATA_DIR')
    }
    if ($devLaunchRaw -notmatch '拒绝使用用户真实数据目录') {
        $isolationViolations.Add('scripts/dev-launch.ps1 必须显式拒绝真实用户数据目录')
    }
    if ($devLaunchRaw -notmatch '\$env:APPDATA\s*=\s*\$isolatedAppData') {
        $isolationViolations.Add('scripts/dev-launch.ps1 必须隔离 APPDATA 以覆盖 NSH 运行器日志目录')
    }

    if ($isolationViolations.Count) {
        $isolationViolations | ForEach-Object { Write-Host $_ }
        throw "检测到 $($isolationViolations.Count) 处真实数据目录隔离违规"
    }

    Write-Host 'NSH 版本与 MCP 配置同步检查'
    $syncViolations = [Collections.Generic.List[string]]::new()

    $nshVersions = [Collections.Generic.HashSet[string]]::new()
    foreach ($manifest in @('apps/desktop/Cargo.toml', 'crates/ui/Cargo.toml', 'crates/workbench/Cargo.toml', 'tests/.fixture/Cargo.toml')) {
        if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) { continue }
        $content = Get-Content -LiteralPath $manifest -Raw -Encoding UTF8
        foreach ($m in [regex]::Matches($content, '(?m)^\s*nsh-[a-z0-9-]+\s*=\s*\{[^}]*version\s*=\s*"=?([0-9]+\.[0-9]+\.[0-9]+)"|^\s*nsh-[a-z0-9-]+\s*=\s*"=?([0-9]+\.[0-9]+\.[0-9]+)"')) {
            $ver = if ($m.Groups[1].Success) { $m.Groups[1].Value } else { $m.Groups[2].Value }
            [void]$nshVersions.Add($ver)
        }
    }
    if ($nshVersions.Count -gt 1) {
        $syncViolations.Add("工作区 Cargo.toml 中 nsh-* 依赖版本不一致：$($nshVersions -join ', ')")
    } elseif ($nshVersions.Count -eq 1 -and (Get-Command nsh -ErrorAction SilentlyContinue)) {
        $cliVerOut = (& nsh --version 2>$null | Out-String).Trim()
        if ($cliVerOut -match '([0-9]+\.[0-9]+\.[0-9]+)') {
            $cliVer = $Matches[1]
            $depVer = @($nshVersions)[0]
            if ($cliVer -ne $depVer) {
                $syncViolations.Add("nsh CLI 版本 ($cliVer) 与 Cargo.toml 中 nsh-* 依赖版本 ($depVer) 不一致")
            }
        }
    }

    if ((Test-Path -LiteralPath '.agents/mcp.json' -PathType Leaf) -and (Test-Path -LiteralPath 'opencode.jsonc' -PathType Leaf)) {
        $mcpAuth = Get-Content -LiteralPath '.agents/mcp.json' -Raw -Encoding UTF8 | ConvertFrom-Json -AsHashtable
        $opencodeRaw = Get-Content -LiteralPath 'opencode.jsonc' -Raw -Encoding UTF8
        $opencodeJson = [regex]::Replace($opencodeRaw, '(?m)^\s*//.*$', '') | ConvertFrom-Json -AsHashtable
        $authKeys = @($mcpAuth.servers.Keys | Sort-Object) -join ','
        $ocKeys = @($opencodeJson.mcp.servers.Keys | Sort-Object) -join ','
        if ($authKeys -ne $ocKeys) {
            $syncViolations.Add("opencode.jsonc MCP servers ($ocKeys) 与 .agents/mcp.json ($authKeys) 不一致，请运行 ./scripts/sync-mcp.ps1")
        }
    }

    if ($syncViolations.Count) {
        $syncViolations | ForEach-Object { Write-Host $_ }
        throw "检测到 $($syncViolations.Count) 处配置同步违规"
    }

    Write-Host '应用版本一致性检查'
    $versionViolations = [Collections.Generic.List[string]]::new()

    $nshManifest = Get-Content -LiteralPath 'nsh.json' -Raw -Encoding UTF8 | ConvertFrom-Json
    $appVersion = [string]$nshManifest.version
    if (-not (Test-SemVer $appVersion)) {
        $versionViolations.Add("nsh.json version 不是合法 semver：$appVersion")
    }
    if (-not ($nshManifest.build -is [int] -or $nshManifest.build -is [long]) -or [long]$nshManifest.build -lt 1) {
        $versionViolations.Add("nsh.json build 必须是正整数：$($nshManifest.build)")
    }

    foreach ($manifest in @('apps/desktop/Cargo.toml', 'crates/workbench/Cargo.toml')) {
        $manifestVersion = Get-CargoPackageVersion (Get-Content -LiteralPath $manifest -Raw -Encoding UTF8)
        if ($null -eq $manifestVersion) {
            $versionViolations.Add("$manifest 缺少 [package] 的 version")
        } elseif ($manifestVersion -ne $appVersion) {
            $versionViolations.Add("$manifest 的版本 $manifestVersion 与 nsh.json 的 $appVersion 不一致")
        }
    }

    $lockContent = Get-Content -LiteralPath 'Cargo.lock' -Raw -Encoding UTF8
    foreach ($packageName in @('nsh-app-genshin-go', 'genshin-go-workbench')) {
        $lockVersion = Get-CargoLockVersion $lockContent $packageName
        if ($null -eq $lockVersion) {
            $versionViolations.Add("Cargo.lock 缺少 $packageName 的 version")
        } elseif ($lockVersion -ne $appVersion) {
            $versionViolations.Add("Cargo.lock 中 $packageName 的版本 $lockVersion 与 nsh.json 的 $appVersion 不一致")
        }
    }

    if ($versionViolations.Count) {
        $versionViolations | ForEach-Object { Write-Host $_ }
        throw "检测到 $($versionViolations.Count) 处应用版本不一致"
    }

    Write-Host 'TSX 打包布局检查'
    . ./scripts/package-layout.ps1
    $expectedLayout = @(
        'Genshin-Go.exe',
        'nsh/bundle.nshc',
        'nsh/app.json',
        'nsh/assets/nsh-updater.json',
        'nsh/icon.ico',
        'GenshinGoAgent/GenshinGoAgent.dll')
    if ($PackageLayoutAppRoot -ne 'Genshin-Go') {
        throw "package-layout.ps1 根目录应为 Genshin-Go，实际为 $PackageLayoutAppRoot"
    }
    foreach ($relative in $expectedLayout) {
        if ($PackageLayoutRequiredFiles.Values -notcontains $relative) {
            throw "package-layout.ps1 缺少 TSX 发布产物必需文件：$relative"
        }
    }

    Write-Host '协作与技能文档链接检查'
    $docCandidates = [Collections.Generic.List[string]]::new()
    foreach ($single in @('AGENTS.md', 'CODING_STANDARDS.md', 'DESIGN.md', 'GLOSSARY.md', 'README.md')) {
        if (Test-Path -LiteralPath $single -PathType Leaf) { $docCandidates.Add((Resolve-Path -LiteralPath $single).Path) }
    }
    foreach ($dir in @('docs/agents', 'docs/adr')) {
        if (Test-Path -LiteralPath $dir -PathType Container) {
            Get-ChildItem -LiteralPath $dir -Recurse -File -Filter '*.md' | ForEach-Object { $docCandidates.Add($_.FullName) }
        }
    }
    if (Test-Path -LiteralPath '.agents/skills' -PathType Container) {
        Get-ChildItem -LiteralPath '.agents/skills' -Recurse -File -Filter 'SKILL.md' | ForEach-Object { $docCandidates.Add($_.FullName) }
    }
    if (Test-Path -LiteralPath 'crates' -PathType Container) {
        Get-ChildItem -LiteralPath 'crates' -Recurse -File -Filter 'README.md' | ForEach-Object { $docCandidates.Add($_.FullName) }
    }

    $brokenLinks = [Collections.Generic.List[string]]::new()
    $linkPattern = '\]\((?!https?://|mailto:|conversation://|file://|#)([^)#\s]+)'
    foreach ($doc in $docCandidates) {
        $baseDir = Split-Path -Parent $doc
        $raw = Get-Content -LiteralPath $doc -Raw
        $stripped = [regex]::Replace($raw, '(?ms)^```.*?^```', '')
        $stripped = [regex]::Replace($stripped, '`[^`\r\n]*`', '')
        foreach ($match in [regex]::Matches($stripped, $linkPattern)) {
            $rel = $match.Groups[1].Value.Trim('<', '>')
            if ([string]::IsNullOrWhiteSpace($rel)) { continue }
            $resolved = [IO.Path]::GetFullPath((Join-Path $baseDir $rel))
            if (-not (Test-Path -LiteralPath $resolved)) {
                $brokenLinks.Add("${doc}: broken link '$rel' -> '$resolved'")
            }
        }
    }
    if ($brokenLinks.Count) {
        $brokenLinks | ForEach-Object { Write-Host $_ }
        throw "检测到 $($brokenLinks.Count) 处失效文档链接"
    }

    Write-Host 'TSX 类型检查（nsh check）'
    if (-not (Get-Command nsh -ErrorAction SilentlyContinue)) {
        throw '未找到 nsh（TSX 类型检查依赖 nsh check）'
    }
    nsh check
    if ($LASTEXITCODE -ne 0) {
        throw "nsh check 失败（退出码 $LASTEXITCODE）"
    }
} finally {
    Pop-Location
}
