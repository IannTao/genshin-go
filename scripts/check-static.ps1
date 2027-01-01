#requires -Version 7.2
param(
    [switch]$SelfTest
)
$ErrorActionPreference = 'Stop'

# Keep Chinese check output readable in Windows terminals.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

. (Join-Path $PSScriptRoot 'semver.ps1')

# Zero-allowlist player-copy rules shared by ui/ TSX and crates/workbench bridge projections.
$commentaryCopyRules = @(
    @{ Pattern = '下一步[：:]'; Message = '禁止教程式“下一步：”引导文案；空态只保留简洁原因与唯一主 CTA' },
    @{ Pattern = '点击(?:上方|下方|左侧|右侧|后可|即可|该|此)'; Message = '禁止替明显控件写点击式说明书' },
    @{ Pattern = '点击(?:查看|导入|添加)'; Message = '禁止在文案中写“点击查看/导入/添加”式操作说明' },
    @{ Pattern = '点击「'; Message = '禁止指示玩家点击某个控件的屏幕位置说明' },
    @{ Pattern = '保存位置由你选择|保存后立即生效|开启后将'; Message = '禁止解释显而易见控件用法或保存位置选择' },
    @{ Pattern = '会自动显示|会显示为一张卡片|才能查看|才能同步|才能记录'; Message = '禁止注释式结果预告或前置教程' },
    @{ Pattern = '自动扣除|自动扣除系统休眠|每\s*60\s*秒自动保存'; Message = '禁止在界面暴露计时/保存实现细节' },
    @{ Pattern = '默认关闭|默认折叠'; Message = '禁止在标签中追加默认状态或折叠实现说明；状态由控件自身表达' },
    @{ Pattern = '按需懒加载|离线占位|已缓存图片|懒加载'; Message = '禁止在玩家文案中暴露图片缓存/懒加载/占位实现细节' },
    @{ Pattern = '独立于\s*UID|不随\s*UID|数据空间隔离|UID\s*隔离'; Message = '禁止在玩家文案中解释 UID 隔离/存储实现细节' },
    @{ Pattern = '开发宿主|隔离数据目录|开发调试|环境变量覆盖'; Message = '禁止向玩家暴露开发宿主、隔离数据目录或环境变量等开发实现细节' },
    @{ Pattern = '仅显示前\s*\d+\s*行|仅保存\s*\d+\s*天'; Message = '禁止在界面暴露截断/保留策略等内部实现细节' }
)
$technicalCopyRules = @(
    @{ Pattern = '(?-i:\bGOOD\b|\bGUID\b)|(?i:goodKey|内部\s*ID|SQLite|DPAPI|普通启动|补签|保底上限)'; Message = '禁止向玩家暴露 GOOD/GUID/SQLite/DPAPI 等技术词或已废除词汇' },
    @{ Pattern = '角色资料|游戏登录|删除[^。？\n]{0,64}历史记录'; Message = '禁止使用 GLOSSARY 排除词：请使用「已拥有角色」「米游社授权」「移除账号/清除记录」等规范术语（含「删除…历史记录」等插值/间隔变体）' },
    @{ Pattern = '原神福利签到|米游币签到|实时便笺|米游社便笺|原神实时便笺|后台定时签到|批量签到|开机自启签到'; Message = '禁止使用 GLOSSARY 排除词：请使用「社区签到」「游戏签到」「实时便签」「自动签到」等规范术语' },
    @{ Pattern = '在线时长|角色游玩时长|游戏内活跃时间|游戏服务器成就修改'; Message = '禁止使用 GLOSSARY 排除词：请使用「游玩时间」「成就进度」等规范术语' },
    @{ Pattern = '成就分类|成就组|总抽数|累计抽数'; Message = '禁止使用 GLOSSARY 排除词：请使用「成就合辑」「已垫」「当次水位」等规范术语' },
    @{ Pattern = '物品编辑器|装备方案|配装模板|圣遗物方案|换装请求|物品\s*ID|装备槽'; Message = '禁止使用 GLOSSARY 排除词：请使用「背包仓库」「圣遗物预设」「预设穿戴」「预设绑定」等规范术语' },
    @{ Pattern = '内置扫描器|进程内扫描|外部数据服务|OCR\s*映射|完整上游数据|完整上游仓库|在线数据接口|外部百科|只读背包'; Message = '禁止使用 GLOSSARY 排除词：请使用「内置抓包」「游戏数据表」「游戏资料库」「游戏资料包」等规范术语' },
    @{ Pattern = '游戏本体修改|ApiServer|服务器代理|默认静默加载|Rust\s*工作台页面|嵌入式视图|QuickJS\s*临时页面|JS\s*后端|Rust\s*视图组件|测试后门|真实数据夹具'; Message = '禁止使用 GLOSSARY 排除词：请使用「游戏插件」「游戏内代理」「插件注入」「TSX 工作台」「原生桥接」「隔离夹具」等规范术语' }
)

function Get-CopyLintViolations([string]$line, [switch]$IncludeTechnicalTerms) {
    $violations = [Collections.Generic.List[string]]::new()
    $trimmed = $line.Trim()
    if ($trimmed.Length -eq 0) { return $violations }
    if ($trimmed.StartsWith('//') -or $trimmed.StartsWith('/*') -or $trimmed.StartsWith('*') -or $trimmed.StartsWith('#')) {
        return $violations
    }
    if ($line -match '(?m)\breason\s*=') { return $violations }
    if ($line -notmatch '[\u4e00-\u9fff]') { return $violations }
    $rules = if ($IncludeTechnicalTerms) { $commentaryCopyRules + $technicalCopyRules } else { $commentaryCopyRules }
    foreach ($rule in $rules) {
        if ($line -match $rule.Pattern) {
            $violations.Add($rule.Message)
        }
    }
    return $violations
}

function Get-HoistedThemeStyleViolations([string]$content) {
    $violations = [Collections.Generic.List[object]]::new()
    if ([string]::IsNullOrEmpty($content)) { return $violations }
    $declarationPattern = [regex]::new('\b(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*(?::([^=\r\n;]+))?=\s*\{')
    $reactivePattern = '\bp\s*\(\s*\)|\bfocusRing\s*\(\s*\)|\b(?:toneColors|alertColors|rarityIconColors)\s*\(\s*p\s*\(\s*\)'
    foreach ($match in $declarationPattern.Matches($content)) {
        $name = $match.Groups[1].Value
        $type = if ($match.Groups[2].Success) { $match.Groups[2].Value.Trim() } else { '' }
        $openIndex = $match.Index + $match.Length - 1
        $depth = 0
        $closeIndex = -1
        $quote = [char]0
        $escaped = $false
        $inLineComment = $false
        $inBlockComment = $false
        for ($i = $openIndex; $i -lt $content.Length; $i++) {
            $ch = $content[$i]
            $next = if (($i + 1) -lt $content.Length) { $content[$i + 1] } else { [char]0 }
            if ($inLineComment) {
                if ($ch -eq "`n") { $inLineComment = $false }
                continue
            }
            if ($inBlockComment) {
                if ($ch -eq '*' -and $next -eq '/') { $inBlockComment = $false; $i++ }
                continue
            }
            if ($quote -ne [char]0) {
                if ($escaped) { $escaped = $false; continue }
                if ($ch -eq '\') { $escaped = $true; continue }
                if ($ch -eq $quote) { $quote = [char]0 }
                continue
            }
            if ($ch -eq '/' -and $next -eq '/') { $inLineComment = $true; $i++; continue }
            if ($ch -eq '/' -and $next -eq '*') { $inBlockComment = $true; $i++; continue }
            if ($ch -eq '"' -or $ch -eq "'" -or $ch -eq '`') { $quote = $ch; continue }
            if ($ch -eq '{') {
                $depth++
            } elseif ($ch -eq '}') {
                $depth--
                if ($depth -eq 0) { $closeIndex = $i; break }
            }
        }
        if ($closeIndex -lt 0) { continue }
        $body = $content.Substring($openIndex + 1, $closeIndex - $openIndex - 1)
        if ($body -notmatch $reactivePattern) { continue }
        $isStyleCandidate = ($type -match '(?i)style') -or ($name -match '(?i)^(?:.*style|styles?)$')
        if (-not $isStyleCandidate) {
            $usagePattern = '(?i)\b\w*style\s*=\s*\{[^}]*\b' + [regex]::Escape($name) + '\b'
            if ($content -match $usagePattern) { $isStyleCandidate = $true }
        }
        if (-not $isStyleCandidate) { continue }
        $line = ($content.Substring(0, $match.Index) -split "`n").Count
        $violations.Add([pscustomobject]@{ Name = $name; Line = $line })
    }
    return $violations
}

function Get-FilterToolbarViolations([string]$file, [string]$content, [string[]]$Allowlist) {
    $violations = [Collections.Generic.List[string]]::new()
    if ([string]::IsNullOrEmpty($content)) { return $violations }
    if ($file -notmatch '^ui/') { return $violations }
    if ($file -eq 'ui/design/components.tsx' -or $file -match '^ui/design/components/') { return $violations }
    if ($Allowlist -contains $file) { return $violations }
    $lines = @($content -split "`r?`n")
    $toolbarTag = $null
    $toolbarDepth = 0
    for ($idx = 0; $idx -lt $lines.Count; $idx++) {
        $line = $lines[$idx]
        $lineNo = $idx + 1
        $trimmed = $line.Trim()
        if ($trimmed.StartsWith('//') -or $trimmed.StartsWith('*')) { continue }
        if ($line -match '<\s*(PageToolbar|ToolbarCard|FilterBar)\b') {
            $openTag = $Matches[1]
            if ($openTag -eq 'PageToolbar') {
                $violations.Add("${file}:${lineNo}: 业务页面禁止继续使用裸 PageToolbar，请改用共享 ToolbarCard/FilterBar 并按左右 ToolbarGroup 分组（未迁移页面在 check-static.ps1 的 #330 Phase 1 allowlist 中登记）")
            }
            if ($line -notmatch '/>\s*$') {
                $toolbarTag = $openTag
                $toolbarDepth = 1
            }
        } elseif ($toolbarTag -and $line -match "<\s*$([regex]::Escape($toolbarTag))\b") {
            $toolbarDepth++
        }
        if ($toolbarTag -and $line -match '<\s*CompactField\b') {
            $violations.Add("${file}:${lineNo}: 工具栏内禁止使用堆叠 CompactField，请改用共享 InlineField 保持 label 与控件同行")
        }
        if ($toolbarTag -and $line -match '</\s*([A-Za-z0-9_]+)\s*>') {
            if ($Matches[1] -eq $toolbarTag) {
                $toolbarDepth--
                if ($toolbarDepth -le 0) {
                    $toolbarTag = $null
                    $toolbarDepth = 0
                }
            }
        }
        if ($line -match '\bfunction\s+([A-Za-z0-9_]*(?:Toolbar|FilterBar|FilterChip|Chip))\s*\(') {
            $violations.Add("${file}:${lineNo}: 禁止页面自写 chip/工具栏组件 $($Matches[1])，请组合共享 FilterChip/ToolbarCard/ToolbarGroup/InlineField")
        }
        if ($line -match '\b(?:const|let)\s+([A-Za-z0-9_]*(?:chip|toolbar)[A-Za-z0-9_]*Style)\s*(?::[^=]+)?=') {
            $violations.Add("${file}:${lineNo}: 禁止页面自写 chip/工具栏样式 $($Matches[1])，请使用共享 FilterChip/ToolbarCard 原语")
        }
    }
    return $violations
}

if ($SelfTest) {
    $selftestCases = @(
        @{ Line = '"下一步：前往账号管理创建 UID。"'; Hit = $true; Name = '教程式下一步' },
        @{ Line = '"请点击上方「启动游戏」并登录。"'; Hit = $true; Name = '点击位置说明' },
        @{ Line = '"保存位置由你选择。"'; Hit = $true; Name = '保存位置说明' },
        @{ Line = '"按需懒加载图片，离线占位。"'; Hit = $true; Name = '实现细节泄露' },
        @{ Line = '"独立于 UID 数据空间，每 60 秒自动保存。"'; Hit = $true; Name = 'UID/保存实现泄露' },
        @{ Line = '"开发调试时可用环境变量覆盖此设置。"'; Hit = $true; Name = '开发术语泄露' },
        @{ Line = '"更新说明仅显示前 6 行。"'; Hit = $true; Name = '截断实现泄露' },
        @{ Line = '"全局自动穿戴（默认关闭）"'; Hit = $true; Name = '默认状态赘述' },
        @{ Line = '"确认清除 UID 123456789 的本地记录？"'; Hit = $false; Name = '高危确认标题保留' },
        @{ Line = '"删除后无法恢复，本机保存的抽卡记录将被清空。"'; Hit = $false; Name = '高危确认后果保留' },
        @{ Line = '"请输入 9–10 位数字 UID"'; Hit = $false; Name = '必要输入格式占位保留' },
        @{ Line = '"当前资料版本"'; Hit = $false; Name = '真实元信息保留' },
        @{ Line = '"无法读取成就数据"'; Hit = $false; Name = '错误原因保留' },
        @{ Line = '// 注释里的下一步：和保存位置由你选择不参与检查'; Hit = $false; Name = '注释行放行' }
    )
    $failed = $false
    foreach ($case in $selftestCases) {
        $hits = @(Get-CopyLintViolations $case.Line -IncludeTechnicalTerms)
        $matched = $hits.Count -gt 0
        if ($matched -ne $case.Hit) {
            Write-Host "自测失败（$($case.Name)）：期望 $($case.Hit)，实际 $matched"
            $failed = $true
        }
    }
    $technicalHit = @(Get-CopyLintViolations '"导入 GOOD 文件"' -IncludeTechnicalTerms)
    $technicalPass = @(Get-CopyLintViolations '"导入背包快照文件"' -IncludeTechnicalTerms)
    if ($technicalHit.Count -eq 0 -or $technicalPass.Count -ne 0) {
        Write-Host '自测失败（技术词规则）：应命中 GOOD 并放行规范术语'
        $failed = $true
    }
    $glossaryAvoidCases = @(
        @{ Line = '"角色资料页"'; Hit = $true; Name = '角色资料排除词' },
        @{ Line = '"本次游戏登录"'; Hit = $true; Name = '游戏登录排除词' },
        @{ Line = '"删除历史记录"'; Hit = $true; Name = '删除历史记录排除词' },
        @{ Line = '"删除 UID 123456789 的历史记录？"'; Hit = $true; Name = '删除 UID 间隔历史记录排除词' },
        @{ Line = '"删除 UID ${uid} 的历史记录？"'; Hit = $true; Name = '删除 UID 插值历史记录排除词' },
        @{ Line = '"删除 UID ${pendingClear() ?? ""} 的历史记录？"'; Hit = $true; Name = '删除 UID 长表达式插值历史记录排除词' },
        @{ Line = '"原神福利签到与米游币签到"'; Hit = $true; Name = '签到排除词' },
        @{ Line = '"实时便笺与米游社便笺"'; Hit = $true; Name = '便笺排除词' },
        @{ Line = '"后台定时签到/批量签到/开机自启签到"'; Hit = $true; Name = '自动签到排除词' },
        @{ Line = '"在线时长、角色游玩时长与游戏内活跃时间"'; Hit = $true; Name = '游玩时间排除词' },
        @{ Line = '"游戏服务器成就修改"'; Hit = $true; Name = '成就进度排除词' },
        @{ Line = '"成就分类与成就组"'; Hit = $true; Name = '成就合辑排除词' },
        @{ Line = '"总抽数与累计抽数"'; Hit = $true; Name = '祈愿排除词' },
        @{ Line = '"物品编辑器与装备方案"'; Hit = $true; Name = '背包/预设排除词' },
        @{ Line = '"默认配装模板与圣遗物方案"'; Hit = $true; Name = '预设配装排除词' },
        @{ Line = '"物品 ID 与装备槽"'; Hit = $true; Name = '预设绑定排除词' },
        @{ Line = '"内置扫描器与进程内扫描"'; Hit = $true; Name = '抓包排除词' },
        @{ Line = '"外部数据服务、OCR 映射与完整上游数据"'; Hit = $true; Name = '游戏数据排除词' },
        @{ Line = '"外部百科与只读背包"'; Hit = $true; Name = '资料库排除词' },
        @{ Line = '"游戏本体修改、ApiServer、服务器代理与默认静默加载"'; Hit = $true; Name = '代理/插件排除词' },
        @{ Line = '"Rust 工作台页面、嵌入式视图与 QuickJS 临时页面"'; Hit = $true; Name = 'TSX 工作台排除词' },
        @{ Line = '"JS 后端与 Rust 视图组件"'; Hit = $true; Name = '原生桥接排除词' },
        @{ Line = '"测试后门与真实数据夹具"'; Hit = $true; Name = '隔离夹具排除词' },
        @{ Line = '"米哈游账号与游戏角色"'; Hit = $false; Name = '规范术语保留' },
        @{ Line = '"UID 123456789"'; Hit = $false; Name = 'UID 规范术语保留' },
        @{ Line = '"清除 UID 123456789 的本地记录？"'; Hit = $false; Name = '清除 UID 本地记录规范术语保留' },
        @{ Line = '"清除记录"'; Hit = $false; Name = '清除记录规范术语保留' },
        @{ Line = '"清除 UID ${uid} 的记录"'; Hit = $false; Name = '清除 UID 插值记录规范术语保留' },
        @{ Line = '"删除后无法恢复，其他 UID 的记录会保留。"'; Hit = $false; Name = '删除后果中的其他记录不误伤' },
        @{ Line = '"社区签到与游戏签到"'; Hit = $false; Name = '两个签到规范术语保留' },
        @{ Line = '"当次水位"'; Hit = $false; Name = '当次水位规范术语保留' },
        @{ Line = '"游戏内代理、游戏资料包与游戏数据表"'; Hit = $false; Name = '抓包/资料规范术语保留' },
        @{ Line = '"同步祈愿记录并导入 UIGF"'; Hit = $false; Name = '同步/导入动作保留' },
        @{ Line = '"扩展与引用"'; Hit = $false; Name = '通用词不误伤' },
        @{ Line = '// 注释里的配装模板与角色资料不参与检查'; Hit = $false; Name = '注释行放行' }
    )
    foreach ($case in $glossaryAvoidCases) {
        $hits = @(Get-CopyLintViolations $case.Line -IncludeTechnicalTerms)
        $matched = $hits.Count -gt 0
        if ($matched -ne $case.Hit) {
            Write-Host "自测失败（$($case.Name)）：期望 $($case.Hit)，实际 $matched"
            $failed = $true
        }
    }
    $themeSelftestCases = @(
        @{
            Name = '提升含 p() 的类型化样式常量'
            Expected = 1
            Code = @'
const chipStyle: ViewStyle = {
  borderColor: p().border,
  backgroundColor: p().card,
};
const chip = () => <View style={chipStyle} />;
'@
        },
        @{
            Name = '提升含 p() 的模块级对象并被 style 引用'
            Expected = 1
            Code = @'
const panel = {
  backgroundColor: p().card,
  borderColor: p().border,
};
export function Panel() {
  return <View style={panel} />;
}
'@
        },
        @{
            Name = '提升含 focusRing() 的样式常量'
            Expected = 1
            Code = @'
const ringStyle: ViewStyle = { ...focusRing() };
const box = () => <View focusVisibleStyle={ringStyle} />;
'@
        },
        @{
            Name = 'JSX 内联响应式样式应放行'
            Expected = 0
            Code = @'
function Chip() {
  return <View style={{ borderColor: p().border, backgroundColor: p().card }} />;
}
'@
        },
        @{
            Name = '返回样式对象的响应式工厂函数应放行'
            Expected = 0
            Code = @'
const chipStyle = (): ViewStyle => ({
  borderColor: p().border,
  backgroundColor: p().card,
});
const chip = () => <View style={chipStyle()} />;
'@
        },
        @{
            Name = '不含 p() 的共享纯布局常量应放行'
            Expected = 0
            Code = @'
const chipBase: ViewStyle = {
  minHeight: 32,
  flexDirection: "row",
  paddingVertical: 8,
};
'@
        },
        @{
            Name = '助手函数内读取调色板应放行'
            Expected = 0
            Code = @'
function buttonColors(variant: string) {
  const c = p();
  return { background: c.primaryBg, border: c.border };
}
const colors = () => alertColors(p(), "neutral");
'@
        },
        @{
            Name = '列定义回调内 JSX 响应式样式应放行'
            Expected = 0
            Code = @'
const col: DataTableColumn<Row> = {
  key: "name",
  render: (row) => <Text style={{ color: p().ink }}>{row.name}</Text>,
};
'@
        }
    )
    foreach ($case in $themeSelftestCases) {
        $count = @(Get-HoistedThemeStyleViolations $case.Code).Count
        if ($count -ne $case.Expected) {
            Write-Host "自测失败（$($case.Name)）：期望 $($case.Expected) 处，实际 $count 处"
            $failed = $true
        }
    }
    $toolbarSelftestCases = @(
        @{
            Name = '禁止业务页面继续使用裸 PageToolbar'
            Expected = 1
            File = 'ui/example/Page.tsx'
            Allow = @()
            Code = @'
<PageToolbar testID="legacy">
  <Text>旧工具栏</Text>
</PageToolbar>
'@
        },
        @{
            Name = '禁止工具栏内堆叠 CompactField'
            Expected = 1
            File = 'ui/example/Page.tsx'
            Allow = @()
            Code = @'
<ToolbarCard>
  <CompactField label="搜索">
    <TextInput accessibilityLabel="搜索" value="" onChange={() => {}} />
  </CompactField>
</ToolbarCard>
'@
        },
        @{
            Name = '工具栏内使用 InlineField 与 ToolbarCard 应放行'
            Expected = 0
            File = 'ui/example/Page.tsx'
            Allow = @()
            Code = @'
<ToolbarCard>
  <ToolbarGroup>
    <InlineField label="搜索">
      <TextInput accessibilityLabel="搜索" value="" onChange={() => {}} />
    </InlineField>
  </ToolbarGroup>
</ToolbarCard>
'@
        },
        @{
            Name = 'allowlist 中未迁移页面暂时放行'
            Expected = 0
            File = 'ui/example/Legacy.tsx'
            Allow = @('ui/example/Legacy.tsx')
            Code = @'
<PageToolbar>
  <CompactField label="搜索">
    <TextInput accessibilityLabel="搜索" value="" onChange={() => {}} />
  </CompactField>
</PageToolbar>
'@
        },
        @{
            Name = '禁止页面自写工具栏组件'
            Expected = 1
            File = 'ui/example/Page.tsx'
            Allow = @()
            Code = @'
function LocalToolbar() {
  return <View />;
}
'@
        },
        @{
            Name = '禁止页面自写 chip 样式常量'
            Expected = 1
            File = 'ui/example/Page.tsx'
            Allow = @()
            Code = @'
const chipStyle = { height: 28 };
'@
        }
    )
    foreach ($case in $toolbarSelftestCases) {
        $count = @(Get-FilterToolbarViolations $case.File $case.Code $case.Allow).Count
        if ($count -ne $case.Expected) {
            Write-Host "自测失败（$($case.Name)）：期望 $($case.Expected) 处，实际 $count 处"
            $failed = $true
        }
    }
    if ($failed) { throw 'UI 文案与主题样式提升规则自测失败' }
    Write-Host 'UI 文案反注释性/反实现泄露规则自测通过'
    Write-Host 'UI 主题样式提升对象规则自测通过'
    Write-Host 'UI 筛选工具栏共享原语规则自测通过'
    $assetSelfTest = Join-Path $PSScriptRoot 'verify-generated-assets.mjs'
    if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
        throw '未找到 node（生成资产校验自测依赖 node）'
    }
    & node $assetSelfTest --self-test
    if ($LASTEXITCODE -ne 0) {
        throw "生成资产可复现校验自测失败（退出码 $LASTEXITCODE）"
    }
    Write-Host '架构护栏离线自测'
    & (Join-Path $PSScriptRoot 'check-architecture.ps1') -SelfTest
    if ($LASTEXITCODE -ne 0) {
        throw "架构护栏离线自测失败（退出码 $LASTEXITCODE）"
    }
    Write-Host '死代码与规模守卫离线自测'
    & (Join-Path $PSScriptRoot 'check-dead-code.ps1') -SelfTest
    if ($LASTEXITCODE -ne 0) {
        throw "死代码与规模守卫离线自测失败（退出码 $LASTEXITCODE）"
    }
    Write-Host 'Seam 边界守卫离线自测'
    & (Join-Path $PSScriptRoot 'check-seams.ps1') -SelfTest
    if ($LASTEXITCODE -ne 0) {
        throw "Seam 边界守卫离线自测失败（退出码 $LASTEXITCODE）"
    }
    foreach ($guard in @(
            'check-design-tokens.ps1',
            'check-design-index.ps1',
            'check-test-layout.ps1',
            'check-rust-standards.ps1'
        )) {
        Write-Host "文档与代码同步守卫离线自测（$guard）"
        & (Join-Path $PSScriptRoot $guard) -SelfTest
        if ($LASTEXITCODE -ne 0) {
            throw "文档与代码同步守卫离线自测失败：$guard（退出码 $LASTEXITCODE）"
        }
    }
    exit 0
}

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

    # 2b. crates/artifact-engine 保持纯计算层：只允许纯计算基础依赖，不得依赖 UI、核心、数据库或平台 crate
    $artifactEngineManifest = 'crates/artifact-engine/Cargo.toml'
    if (Test-Path -LiteralPath $artifactEngineManifest -PathType Leaf) {
        $artifactEngineRaw = Get-Content -LiteralPath $artifactEngineManifest -Raw -Encoding UTF8
        $forbiddenArtifactDependencies = '(?m)^\s*(nsh-[a-z0-9-]+|genshin-go-core|rusqlite|libsqlite3-sys|reqwest|hyper|tokio|winit|windows|winapi|objc2|cocoa|gtk4?|glib|webkit2gtk|zbus)\s*='
        if ($artifactEngineRaw -match $forbiddenArtifactDependencies) {
            $archViolations.Add('crates/artifact-engine 只允许纯计算基础依赖，不得依赖 UI、核心、数据库或平台特定 crate（见 crates/artifact-engine/README.md）')
        }
        if ($artifactEngineRaw -match '(?m)^\s*\[target\.') {
            $archViolations.Add('crates/artifact-engine 不得声明平台特定的 [target.*] 依赖')
        }
        $artifactTree = (& cargo tree --locked -p artifact-engine -e normal --prefix none 2>$null | Out-String)
        if ($LASTEXITCODE -ne 0) {
            $archViolations.Add('cargo tree -p artifact-engine 失败，无法确认纯计算依赖边界')
        }
        elseif ($artifactTree -match '(?m)^(nsh-[a-z0-9-]+|genshin-go-core|rusqlite|windows|winapi|tokio|reqwest)\s') {
            $archViolations.Add('artifact-engine 的运行时依赖图包含被禁止的 UI、核心、数据库或平台 crate')
        }
    }

    # 2c. genshin-data-gen 保持独立：桌面启动器与工作台不得依赖生成器
    $generatorManifest = 'crates/genshin-data-gen/Cargo.toml'
    if (Test-Path -LiteralPath $generatorManifest -PathType Leaf) {
        foreach ($manifest in @('apps/desktop/Cargo.toml', 'crates/workbench/Cargo.toml', 'crates/core/Cargo.toml', 'tests/.fixture/Cargo.toml')) {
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
        $isCoreOrWorkbench = $file.StartsWith('crates/core/src/') -or $file.StartsWith('crates/workbench/src/')
        $isPluginInjector = $file -eq 'crates/workbench/src/native_environment/inject.rs'
        $isLocalDb = $file -eq 'crates/core/src/local_db.rs' -or $file.StartsWith('crates/core/src/local_db/')
        $isGameInstall = $file -eq 'crates/workbench/src/game_install.rs' -or $file.StartsWith('crates/workbench/src/game_install/')
        $isGenshinData = $file.StartsWith('crates/genshin-data/')
        $isArtifactEngine = $file.StartsWith('crates/artifact-engine/')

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
            if ($isArtifactEngine -and $code -match '\bstd::(fs|net|process)\b') {
                $archViolations.Add("${file}:${lineNo}: artifact-engine 是纯计算层，不得使用 std::fs / std::net / std::process（见 crates/artifact-engine/README.md）")
            }
            if ($isArtifactEngine -and $code -match '\b(rusqlite|Connection\b|std::os::)') {
                $archViolations.Add("${file}:${lineNo}: artifact-engine 不得依赖 SQLite 或操作系统 API")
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

    Write-Host '架构适应度函数检查（C1-C8 图标/响应式/Profile/强类型/死代码/圣遗物/隔离/米游社）'
    try {
        & (Join-Path $PSScriptRoot 'check-architecture.ps1')
    } catch {
        throw "架构护栏检查失败：$($_.Exception.Message)`n修复：先读 docs/architecture/README.md 与违规项对应的 docs/architecture/*.md；脚本位于 scripts/check-architecture.ps1（可用 -SelfTest 离线验证规则），禁止加 allowlist 或删规则。"
    }
    Write-Host '死代码、规模与设计原语守卫检查（C5/C9）'
    try {
        & (Join-Path $PSScriptRoot 'check-dead-code.ps1')
    } catch {
        throw "死代码、规模与设计原语守卫检查失败：$($_.Exception.Message)`n修复：见 docs/architecture/inventory-workspace.md、docs/architecture/seams.md 与 docs/agents/seam-review-checklist.md；脚本位于 scripts/check-dead-code.ps1（可用 -SelfTest 离线验证）。"
    }
    Write-Host 'Seam 边界与删除测试检查（C9）'
    try {
        & (Join-Path $PSScriptRoot 'check-seams.ps1')
    } catch {
        throw "Seam 边界与删除测试检查失败：$($_.Exception.Message)`n修复：先读 docs/architecture/seams.md 与 docs/agents/seam-review-checklist.md；删除纯透传重导出文件、为单实现 dyn trait 补第二 adapter 或测试 fake、保持 read_preset 主键 SQL 与查询计划测试；脚本位于 scripts/check-seams.ps1（可用 -SelfTest 离线验证）。"
    }
    Write-Host '文档与代码同步、测试布局与 Rust 约束检查'
    foreach ($guard in @(
            'check-design-tokens.ps1',
            'check-design-index.ps1',
            'check-test-layout.ps1',
            'check-rust-standards.ps1'
        )) {
        try {
            & (Join-Path $PSScriptRoot $guard)
        } catch {
            throw "$guard 检查失败：$($_.Exception.Message)`n修复：按脚本报错同步文档/代码或移动测试位置（脚本位于 scripts/$guard，可用 -SelfTest 离线验证）。"
        }
    }

    $pseudoIcons = '[▴▾▸▹►▲▼☑☐☒★☆✓✔✕✖●○□◆◇]'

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
        $isSharedComponent = $file -eq 'ui/design/components.tsx' -or $file -match '^ui/design/components/[^/]+\.tsx$'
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

            # 4. 圆角 <= 6px；胶囊 999px 仅共享设计系统原语（ui/design/components.tsx 与 ui/design/components/）可声明。
            foreach ($rm in [regex]::Matches($code, '\b(?:borderRadius|borderTopLeftRadius|borderTopRightRadius|borderBottomLeftRadius|borderBottomRightRadius)\s*:\s*([0-9]+(?:\.[0-9]+)?)')) {
                $radius = [double]$rm.Groups[1].Value
                if ($radius -gt 6 -and -not ($isSharedComponent -and $radius -eq 999)) {
                    $tsxViolations.Add("${file}:${lineNo}: TSX 圆角 ${radius}px 超过 6px 上限（胶囊仅限 ui/design/components.tsx 与 ui/design/components/ 共享原语）")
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

            # 6b. 输入框与焦点环单源：业务 TSX 必须经共享 TextInput 与 design/components 导出的 focusRing。
            $isBusinessTsx = $file.StartsWith('ui/') -and $file -ne 'ui/design/components.tsx' -and $file -notmatch '^ui/design/components/'
            if ($isBusinessTsx) {
                if ($code -match '<\s*Input\b') {
                    $tsxViolations.Add("${file}:${lineNo}: 业务 TSX 禁止直接挂载 Input，请复用 ui/design/components.tsx 的 TextInput")
                }
                if ($code -match '\bfunction\s+focusRing\s*\(') {
                    $tsxViolations.Add("${file}:${lineNo}: 业务 TSX 禁止复制 focusRing 实现，请使用 ui/design/components.tsx 导出的 focusRing")
                }
                if ($code -match 'outlineColor\s*:\s*p\(\)\.focusRing') {
                    $tsxViolations.Add("${file}:${lineNo}: 业务 TSX 禁止手写焦点环 outline，请使用共享原语与 focusRing()")
                }
                if ($code -match '\bfocusStyle\s*=\s*\{\{\s*borderColor\s*:\s*p\(\)\.focusRing') {
                    $tsxViolations.Add("${file}:${lineNo}: 输入焦点环禁止仅改 1px 边框色，请复用共享 TextInput 的 2px FOCUS_RING")
                }
                # 6c. 通知与键值行单源：业务 TSX 禁止复制 NoticeBanner/PropertyRow 适配器与 tone 映射。
                if ($code -match '\bfunction\s+NoticeBanner\s*\(') {
                    $tsxViolations.Add("${file}:${lineNo}: 业务 TSX 禁止复制 NoticeBanner 适配器，请使用 ui/design/components.tsx 导出的 NoticeBanner")
                }
                if ($code -match '\bfunction\s+(?:PropertyRow|PropertyLine|DetailRow|StatRow)\s*\(') {
                    $tsxViolations.Add("${file}:${lineNo}: 业务 TSX 禁止复制属性行实现，请使用 ui/design/components.tsx 导出的 PropertyRow")
                }
                if ($code -match '\bfunction\s+(?:noticeTone|toAlertTone|toneForNotice|alertTone)\s*\(') {
                    $tsxViolations.Add("${file}:${lineNo}: 业务 TSX 禁止复制通知 tone 映射，请使用 ui/design/components.tsx 导出的 NoticeBanner")
                }
            }
        }

        # 6e. 动效硬红线：禁 ease-in（ease-in-out 允许）、scale(0)、box-shadow/drop-shadow、transition: all。
        if ($code -notmatch '^\s*(?://|/\*)') {
            if ($code -match '(?<![\w-])ease-in(?!-out)') {
                $tsxViolations.Add("${file}:${lineNo}: 动效禁止使用 ease-in，统一使用 motion.ts 的 EASE_OUT_STRONG / EASE_OUT_SOFT")
            }
            if ($code -match '\bscale\(\s*0(?:\.0*)?\s*\)') {
                $tsxViolations.Add("${file}:${lineNo}: 动效禁止 scale(0)，最小缩放为 0.95/0.96")
            }
            if ($code -match '\b(?:box-shadow|drop-shadow)\b') {
                $tsxViolations.Add("${file}:${lineNo}: 禁止使用 box-shadow/drop-shadow，统一走纯平 1px BORDER 层级")
            }
            if ($code -match 'transitionProperty\s*:\s*["'']all["'']') {
                $tsxViolations.Add("${file}:${lineNo}: 禁止 transitionProperty: all，仅显式列出 GPU 通道")
            }
        }

        # 6d. 禁止把含响应式主题读取（p()/focusRing()）的样式对象提升为 JSX 外的普通常量。
        if ($file.StartsWith('ui/') -and $file -match '\.(ts|tsx)$') {
            $rawContent = $lines -join "`n"
            foreach ($hoisted in @(Get-HoistedThemeStyleViolations $rawContent)) {
                $tsxViolations.Add("${file}:$($hoisted.Line): 禁止将含响应式主题读取（p()/focusRing()）的样式对象提升为非响应式常量 $($hoisted.Name)，请在 JSX 内联或改用返回样式对象的响应式函数")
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

    # 8. 筛选工具栏共享原语门禁（#330 Phase 1）：禁止裸 PageToolbar、工具栏内堆叠
    #    CompactField 与页面自写 chip/工具栏样式。未迁移页面由下面的 allowlist 登记，
    #    Phase 2 每迁移一页即删除一条，最终清空。
    $filterToolbarAllowlist = @{}
    $filterToolbarAllowlistFiles = @($filterToolbarAllowlist.Keys)
    foreach ($file in $tsxSources) {
        $rawContent = Get-Content -LiteralPath $file -Raw -Encoding UTF8
        foreach ($message in @(Get-FilterToolbarViolations $file $rawContent $filterToolbarAllowlistFiles)) {
            $tsxViolations.Add($message)
        }
    }

    if ($tsxViolations.Count) {
        $tsxViolations | ForEach-Object { Write-Host $_ }
        throw "检测到 $($tsxViolations.Count) 处 TSX 设计与组件规范违规"
    }

    Write-Host 'UI 玩家文案反注释性/反实现泄露检查'
    $copyViolations = [Collections.Generic.List[string]]::new()
    foreach ($file in $tsxSources) {
        if (-not $file.StartsWith('ui/')) { continue }
        $lines = Get-Content -LiteralPath $file -Encoding UTF8
        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $hits = @(Get-CopyLintViolations $lines[$idx] -IncludeTechnicalTerms)
            foreach ($message in $hits) {
                if ($message) { $copyViolations.Add("${file}:$($idx + 1): $message") }
            }
        }
    }
    $bridgeSources = @($rustSources | Where-Object {
            $_ -match '^crates/workbench/src/.*\.rs$' -and
            $_ -notmatch '(^|/)tests\.rs$' -and
            $_ -notmatch '(^|/)tests/'
        })
    foreach ($file in $bridgeSources) {
        $lines = @(Get-Content -LiteralPath $file -Encoding UTF8)
        $inTestModule = $false
        for ($idx = 0; $idx -lt $lines.Count; $idx++) {
            $trimmed = $lines[$idx].Trim()
            if (-not $inTestModule -and $trimmed -match '^#\[cfg\(.*\btest\b.*\)\]$') {
                for ($look = $idx + 1; $look -lt $lines.Count; $look++) {
                    $next = $lines[$look].Trim()
                    if ($next.Length -eq 0 -or $next.StartsWith('//')) { continue }
                    if ($next.StartsWith('#[')) { continue }
                    if ($next -match '^mod\s+[A-Za-z0-9_]*tests?\b') { $inTestModule = $true }
                    break
                }
            }
            if ($inTestModule) { continue }
            if ($lines[$idx] -match '^\s*(log::|eprintln!)') { continue }
            $hits = @(Get-CopyLintViolations $lines[$idx] -IncludeTechnicalTerms)
            foreach ($message in $hits) {
                if ($message) { $copyViolations.Add("${file}:$($idx + 1): $message") }
            }
        }
    }
    if ($copyViolations.Count) {
        $copyViolations | ForEach-Object { Write-Host $_ }
        throw "检测到 $($copyViolations.Count) 处注释性或实现泄露玩家文案"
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
    foreach ($manifest in @('apps/desktop/Cargo.toml', 'crates/workbench/Cargo.toml', 'tests/.fixture/Cargo.toml')) {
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
                $syncViolations.Add("nsh CLI 版本 ($cliVer) 与 Cargo.toml 中 nsh-* 依赖版本 ($depVer) 不一致；请安装与仓库固定的 nsh $depVer 匹配的 CLI，不要升级 nsh-* 依赖（见 README.md 与 docs/agents/testing-seams.md）")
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

    Write-Host '生成资产可复现与可信来源校验（encyclopedia-v3 / official-icon-overrides）'
    if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
        throw '未找到 node（生成资产校验依赖 node）'
    }
    & node (Join-Path $PSScriptRoot 'verify-generated-assets.mjs')
    if ($LASTEXITCODE -ne 0) {
        throw "生成资产可复现与可信来源校验失败（退出码 $LASTEXITCODE）"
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
    foreach ($single in @('AGENTS.md', 'CODING_STANDARDS.md', 'DESIGN.md', 'GLOSSARY.md', 'README.md', 'docs/design/README.md')) {
        if (Test-Path -LiteralPath $single -PathType Leaf) { $docCandidates.Add((Resolve-Path -LiteralPath $single).Path) }
    }
    foreach ($dir in @('docs/agents', 'docs/adr', 'docs/architecture')) {
        if (Test-Path -LiteralPath $dir -PathType Container) {
            Get-ChildItem -LiteralPath $dir -Recurse -File -Filter '*.md' | ForEach-Object { $docCandidates.Add($_.FullName) }
        }
    }
    if (Test-Path -LiteralPath '.agents/skills' -PathType Container) {
        Get-ChildItem -LiteralPath '.agents/skills' -Recurse -File -Filter 'SKILL.md' | ForEach-Object { $docCandidates.Add($_.FullName) }
    }
    if (Test-Path -LiteralPath '.agents/skills/ui-design-workflow/references' -PathType Container) {
        Get-ChildItem -LiteralPath '.agents/skills/ui-design-workflow/references' -File -Filter '*.md' | ForEach-Object { $docCandidates.Add($_.FullName) }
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
    Write-Host '原生桥接生成类型快照校验（check-native-types.ps1 -Check）'
    try {
        & (Join-Path $PSScriptRoot 'check-native-types.ps1') -Check
        if ($LASTEXITCODE -ne 0) {
            throw "check-native-types.ps1 -Check 失败（退出码 $LASTEXITCODE）"
        }
    } catch {
        throw "生成类型快照校验失败：$($_.Exception.Message)`n修复：运行 nsh check 后执行 ./scripts/check-native-types.ps1 -Sync 并提交 types/genshin-go-native.d.ts（见 docs/architecture/native-bridge-typing.md）。"
    }
} finally {
    Pop-Location
}
