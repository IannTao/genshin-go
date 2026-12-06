#requires -Version 7.2
<#
.SYNOPSIS
    只读探测国服原神进程中的 IL2CPP 单例、模块链、解码表与圣遗物锚点。

.DESCRIPTION
    用于客户端更新后重新定位代理偏移。全程只用
    OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION) 与 ReadProcessMemory：
    不注入、不写入、不联网、不修改游戏文件。偏移、版本与锚点来自 profile JSON。

.PARAMETER ProfilePath
    偏移与锚点配置，默认 scripts/game-offsets.profile.json。

.PARAMETER ProcessName
    游戏进程名，默认取 profile 的 processName（YuanShen）。

.PARAMETER ProcessId
    直接指定进程 PID；为 0 时按进程名查找。

.PARAMETER ModuleBase
    直接指定 YuanShen.exe 基址（0x 前缀）；为空时枚举模块。

.PARAMETER GameVersion
    覆盖报告中的客户端版本，默认取 profile 的 version。

.PARAMETER ExpectedPeTimestamp
    覆盖期望的 PE TimeDateStamp（0x 前缀），默认取 profile 的 peTimestamp。

.PARAMETER OutputPath
    JSON 报告路径，默认 %TEMP%\genshin_go_offsets_probe.json。

.PARAMETER SkipPeCheck
    只记录 PE 时间戳，不因与 profile 不一致而判失败。

.PARAMETER AllowFailures
    存在失败项时仍以退出码 0 结束，便于先收集新版本现场。

.PARAMETER SelfTest
    不打开游戏进程，只用合成表验证 PowerShell 解码实现（S-box / SafeUInt32 / SafeDouble / NativeClass）。

.EXAMPLE
    pwsh -NoProfile -File scripts/probe-game-offsets.ps1

.EXAMPLE
    pwsh -NoProfile -File scripts/probe-game-offsets.ps1 -ProcessId 30788 -OutputPath .\probe.json
#>
[CmdletBinding()]
param(
    [string]$ProfilePath = (Join-Path $PSScriptRoot 'game-offsets.profile.json'),
    [string]$ProcessName = '',
    [uint32]$ProcessId = 0,
    [string]$ModuleBase = '',
    [string]$GameVersion = '',
    [string]$ExpectedPeTimestamp = '',
    [string]$OutputPath = (Join-Path $env:TEMP 'genshin_go_offsets_probe.json'),
    [switch]$SkipPeCheck,
    [switch]$AllowFailures,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

# Keep Chinese console output readable in Windows terminals.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

if (-not [Environment]::Is64BitProcess) {
    throw '请在 64 位 PowerShell 7.2+ 中运行本探针。'
}
if (-not (Test-Path -LiteralPath $ProfilePath -PathType Leaf)) {
    throw "未找到偏移 profile：$ProfilePath"
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

namespace GenshinGoProbe {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct MODULEENTRY32W {
        public uint dwSize;
        public uint th32ModuleID;
        public uint th32ProcessID;
        public uint GlblcntUsage;
        public uint ProccntUsage;
        public IntPtr modBaseAddr;
        public uint modBaseSize;
        public IntPtr hModule;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)]
        public string szModule;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)]
        public string szExePath;
    }

    public static class Native {
        [DllImport("kernel32.dll", SetLastError = true)]
        public static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
        [DllImport("kernel32.dll", SetLastError = true)]
        public static extern bool ReadProcessMemory(IntPtr handle, IntPtr address, byte[] buffer, UIntPtr size, out UIntPtr read);
        [DllImport("kernel32.dll", SetLastError = true)]
        public static extern bool CloseHandle(IntPtr handle);
        [DllImport("kernel32.dll", SetLastError = true)]
        public static extern IntPtr CreateToolhelp32Snapshot(uint flags, uint pid);
        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        public static extern bool Module32FirstW(IntPtr snapshot, ref MODULEENTRY32W entry);
        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        public static extern bool Module32NextW(IntPtr snapshot, ref MODULEENTRY32W entry);

        public static ulong Add64(ulong a, ulong b) { unchecked { return a + b; } }
        public static ulong Sub64(ulong a, ulong b) { unchecked { return a - b; } }
        public static ulong Shl64(ulong a, int n) { return a << n; }
        public static ulong Shr64(ulong a, int n) { return a >> n; }
        public static ulong And64(ulong a, ulong b) { return a & b; }
        public static ulong Or64(ulong a, ulong b) { return a | b; }
        public static ulong Xor64(ulong a, ulong b) { return a ^ b; }
        public static ulong FromI64(long value) { unchecked { return (ulong)value; } }
    }
}
'@ -ErrorAction Stop

$script:Profile = Get-Content -LiteralPath $ProfilePath -Raw | ConvertFrom-Json
if ([string]::IsNullOrWhiteSpace($ProcessName)) { $ProcessName = [string]$script:Profile.processName }
if ([string]::IsNullOrWhiteSpace($GameVersion)) { $GameVersion = [string]$script:Profile.version }
if ([string]::IsNullOrWhiteSpace($ExpectedPeTimestamp)) { $ExpectedPeTimestamp = [string]$script:Profile.peTimestamp }

$script:Checks = [Collections.Generic.List[object]]::new()
$script:ClassNames = @{}
$script:ClassFields = @{}
$script:DictLayouts = @{}
$script:ListLayouts = @{}
$script:Handle = [IntPtr]::Zero
$script:Base = [uint64]0
$script:GlobalStatic = [uint64]0
$script:PoolBase = [uint64]0
$script:NegBase = [uint64]0
$script:PositivePools = [uint64]0
$script:SboxKey = [uint32]0
$script:SboxTable = $null
$script:SafeU32Table = $null
$script:SafeF64Table = $null
$script:Failure = $null

$script:U64Max = [Convert]::ToUInt64('FFFFFFFFFFFFFFFF', 16)
$script:U32Mask = [uint64]4294967295

function ConvertTo-U32 {
    # PowerShell 的 [uint32] 直接 Cast 会拒绝负数；内存读到的 32 位值必须按位截断。
    param([Parameter(Mandatory = $false)] $Value)
    if ($null -eq $Value) { return [uint32]0 }
    if ($Value -is [uint32]) { return $Value }
    return [uint32]([int64]$Value -band [int64]4294967295)
}

function ConvertTo-U64 {
    param([Parameter(Mandatory = $false)] $Value)
    if ($null -eq $Value) { return [uint64]0 }
    if ($Value -is [string]) {
        $text = $Value.Trim()
        if ($text.StartsWith('0x', [StringComparison]::OrdinalIgnoreCase)) {
            return [Convert]::ToUInt64($text.Substring(2), 16)
        }
        return [uint64]::Parse($text)
    }
    if (($Value -is [int]) -or ($Value -is [long])) {
        $signed = [int64]$Value
        if ($signed -lt 0) { return [uint64]($signed -band [int64]4294967295) }
    }
    return [uint64]$Value
}

function Format-Hex64 {
    param([uint64]$Value)
    return ('0x{0:X}' -f $Value)
}

function Test-PlausiblePointer {
    param([uint64]$Address)
    return ($Address -ge [uint64]0x10000 -and $Address -le [uint64]0x00007FFFFFFFFFFF)
}

function Add-Address {
    param([uint64]$Address, [uint64]$Offset)
    return [GenshinGoProbe.Native]::Add64($Address, $Offset)
}

function Read-Bytes {
    param([uint64]$Address, [int]$Length)
    if (-not (Test-PlausiblePointer $Address) -or $Length -lt 0) { return $null }
    if ($Length -eq 0) { return ,([byte[]]::new(0)) }
    $buffer = [byte[]]::new($Length)
    $offset = 0
    while ($offset -lt $Length) {
        $cursor = Add-Address $Address ([uint64]$offset)
        $pageRemain = 4096 - [int]([GenshinGoProbe.Native]::And64($cursor, [uint64]0xFFF))
        $step = [Math]::Min($pageRemain, $Length - $offset)
        $chunk = [byte[]]::new($step)
        $read = [UIntPtr]::Zero
        $ok = [GenshinGoProbe.Native]::ReadProcessMemory(
            $script:Handle,
            [IntPtr][long]$cursor,
            $chunk,
            [UIntPtr]$step,
            [ref]$read
        )
        if (-not $ok -or $read.ToUInt64() -ne [uint64]$step) { return $null }
        [Array]::Copy($chunk, 0, $buffer, $offset, $step)
        $offset += $step
    }
    return ,$buffer
}

function Read-U8 {
    param([uint64]$Address)
    $bytes = Read-Bytes $Address 1
    if ($null -eq $bytes) { return $null }
    return $bytes[0]
}

function Read-U16 {
    param([uint64]$Address)
    $bytes = Read-Bytes $Address 2
    if ($null -eq $bytes) { return $null }
    return [BitConverter]::ToUInt16($bytes, 0)
}

function Read-U32 {
    param([uint64]$Address)
    $bytes = Read-Bytes $Address 4
    if ($null -eq $bytes) { return $null }
    return [BitConverter]::ToUInt32($bytes, 0)
}

function Read-I32 {
    param([uint64]$Address)
    $bytes = Read-Bytes $Address 4
    if ($null -eq $bytes) { return $null }
    return [BitConverter]::ToInt32($bytes, 0)
}

function Read-U64 {
    param([uint64]$Address)
    $bytes = Read-Bytes $Address 8
    if ($null -eq $bytes) { return $null }
    return [BitConverter]::ToUInt64($bytes, 0)
}

function Read-CString {
    param([uint64]$Address)
    if (-not (Test-PlausiblePointer $Address)) { return $null }
    $bytes = [Collections.Generic.List[byte]]::new()
    $cursor = $Address
    while ($bytes.Count -lt 128) {
        $pageRemain = 4096 - [int]([GenshinGoProbe.Native]::And64($cursor, [uint64]0xFFF))
        $step = [Math]::Min($pageRemain, 128 - $bytes.Count)
        $chunk = Read-Bytes $cursor ([int]$step)
        if ($null -eq $chunk) { return $null }
        for ($i = 0; $i -lt $chunk.Length; $i++) {
            if ($chunk[$i] -eq 0) {
                return [Text.Encoding]::UTF8.GetString($bytes.ToArray())
            }
            $bytes.Add($chunk[$i])
        }
        $cursor = Add-Address $cursor ([uint64]$step)
    }
    return $null
}

function Read-Il2CppString {
    param([uint64]$Address)
    if (-not (Test-PlausiblePointer $Address)) { return $null }
    $rawLength = Read-I32 (Add-Address $Address ([uint64]0x10))
    if ($null -eq $rawLength -or $rawLength -lt 0 -or $rawLength -gt 256) { return $null }
    if ($rawLength -eq 0) { return '' }
    $bytes = Read-Bytes (Add-Address $Address ([uint64]0x14)) ([int]$rawLength * 2)
    if ($null -eq $bytes) { return $null }
    return [Text.Encoding]::Unicode.GetString($bytes)
}

function Add-Check {
    param(
        [string]$Name,
        [bool]$Ok,
        $Expected = $null,
        $Actual = $null,
        [string]$Detail = '',
        [ValidateSet('critical', 'advisory')][string]$Severity = 'critical'
    )
    $script:Checks.Add([pscustomobject]@{
            name     = $Name
            ok       = $Ok
            severity = $Severity
            expected = $Expected
            actual   = $Actual
            detail   = $Detail
        })
    if ($Ok) {
        Write-Host ("  [ok]   {0}" -f $Name)
    }
    else {
        Write-Host ("  [fail] {0}：期望 {1}，实际 {2} {3}" -f $Name, $Expected, $Actual, $Detail)
    }
}

function Get-ProcessModuleBase {
    param([uint32]$Id, [string]$Name)
    $snapshot = [GenshinGoProbe.Native]::CreateToolhelp32Snapshot(0x18, $Id)
    if ($snapshot.ToInt64() -eq -1 -or $snapshot -eq [IntPtr]::Zero) {
        throw "无法枚举进程 $Id 的模块：Win32 错误 $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    }
    try {
        $entry = New-Object GenshinGoProbe.MODULEENTRY32W
        $entry.dwSize = [uint32][Runtime.InteropServices.Marshal]::SizeOf([type][GenshinGoProbe.MODULEENTRY32W])
        if (-not [GenshinGoProbe.Native]::Module32FirstW($snapshot, [ref]$entry)) {
            throw "Module32FirstW 失败：Win32 错误 $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
        }
        do {
            if ($entry.szModule -ieq $Name) {
                return [uint64]$entry.modBaseAddr.ToInt64()
            }
        } while ([GenshinGoProbe.Native]::Module32NextW($snapshot, [ref]$entry))
        throw "进程 $Id 中未找到模块 $Name"
    }
    finally {
        [void][GenshinGoProbe.Native]::CloseHandle($snapshot)
    }
}

function Get-Class-Name {
    param([uint64]$Klass)
    if (-not (Test-PlausiblePointer $Klass)) { return $null }
    $cacheKey = $Klass.ToString()
    if ($script:ClassNames.ContainsKey($cacheKey)) { return $script:ClassNames[$cacheKey] }
    $namePtr = Read-U64 (Add-Address $Klass ((ConvertTo-U64 $script:Profile.il2cpp.klassName)))
    $name = if ($null -eq $namePtr) { $null } else { Read-CString $namePtr }
    $script:ClassNames[$cacheKey] = $name
    return $name
}

function Get-ObjectClassName {
    param([uint64]$Object)
    if (-not (Test-PlausiblePointer $Object)) { return $null }
    $klass = Read-U64 $Object
    if ($null -eq $klass) { return $null }
    return Get-Class-Name $klass
}

function Get-ClassFields {
    param([uint64]$Klass)
    if (-not (Test-PlausiblePointer $Klass)) { return ,@() }
    $cacheKey = $Klass.ToString()
    if ($script:ClassFields.ContainsKey($cacheKey)) { return ,$script:ClassFields[$cacheKey] }

    $typeDef = Read-U64 (Add-Address $Klass ((ConvertTo-U64 $script:Profile.il2cpp.klassTypedef)))
    $fieldsPtr = Read-U64 (Add-Address $Klass ((ConvertTo-U64 $script:Profile.il2cpp.klassFields)))
    if ($null -eq $typeDef -or $null -eq $fieldsPtr -or
        -not (Test-PlausiblePointer $typeDef) -or -not (Test-PlausiblePointer $fieldsPtr)) {
        $script:ClassFields[$cacheKey] = @()
        return ,@()
    }
    $rawCount = Read-U16 (Add-Address $typeDef ((ConvertTo-U64 $script:Profile.il2cpp.typedefFieldCount)))
    if ($null -eq $rawCount) {
        $script:ClassFields[$cacheKey] = @()
        return ,@()
    }
    $count = [int](($rawCount + (ConvertTo-U64 $script:Profile.il2cpp.typedefFieldCountAdd)) -band 0xFFFF)
    if ($count -gt 256) {
        $script:ClassFields[$cacheKey] = @()
        return ,@()
    }

    $fields = [Collections.Generic.List[object]]::new()
    for ($index = 0; $index -lt $count; $index++) {
        $fieldAddr = Add-Address $fieldsPtr ([uint64]($index * 0x20))
        $rawName = Read-U64 $fieldAddr
        if ($null -eq $rawName) { continue }
        $namePtr = [GenshinGoProbe.Native]::Xor64($rawName, (ConvertTo-U64 $script:Profile.il2cpp.fieldNameXor))
        if (-not (Test-PlausiblePointer $namePtr)) { continue }
        $name = Read-CString $namePtr
        if ([string]::IsNullOrEmpty($name)) { continue }

        $rawType = Read-U64 (Add-Address $fieldAddr ([uint64]0x10))
        $flags = 0
        if ($null -ne $rawType) {
            $typePtr = [GenshinGoProbe.Native]::Add64($rawType, (ConvertTo-U64 $script:Profile.il2cpp.fieldTypeAdd))
            if (Test-PlausiblePointer $typePtr) {
                $value = Read-U16 (Add-Address $typePtr ([uint64]8))
                if ($null -ne $value) { $flags = [int]$value }
            }
        }
        if (($flags -band 0x40) -ne 0) { continue }

        $rawOffset = Read-U32 (Add-Address $fieldAddr ([uint64]0x18))
        if ($null -eq $rawOffset) { continue }
        $offset = [uint64](($rawOffset + (ConvertTo-U64 $script:Profile.il2cpp.fieldOffsetAdd)) -band 0xFFFFFF)
        $fields.Add([pscustomobject]@{
                name     = $name
                offset   = $offset
                isStatic = (($flags -band 0x10) -ne 0)
            })
    }

    $script:ClassFields[$cacheKey] = $fields.ToArray()
    return ,$script:ClassFields[$cacheKey]
}

function Find-FieldOffset {
    param($Fields, [string]$Name, [switch]$InstanceOnly)
    foreach ($field in @($Fields)) {
        if ($field.name -eq $Name -and ((-not $InstanceOnly) -or (-not $field.isStatic))) {
            return [uint64]$field.offset
        }
    }
    return $null
}

function Get-DictLayout {
    param([uint64]$DictObject)
    if ($DictObject -eq 0 -or -not (Test-PlausiblePointer $DictObject)) { return $null }
    $klass = Read-U64 $DictObject
    if ($null -eq $klass) { return $null }
    $cacheKey = $klass.ToString()
    if ($script:DictLayouts.ContainsKey($cacheKey)) { return $script:DictLayouts[$cacheKey] }

    $className = Get-Class-Name $klass
    if ([string]::IsNullOrEmpty($className) -or -not $className.StartsWith('Dictionary`')) { return $null }
    $fields = Get-ClassFields $klass
    $entriesOff = Find-FieldOffset $fields 'entries' -InstanceOnly
    $countOff = Find-FieldOffset $fields 'count' -InstanceOnly
    if ($null -eq $entriesOff -or $null -eq $countOff) { return $null }

    $entriesArray = Read-U64 (Add-Address $DictObject $entriesOff)
    if ($null -eq $entriesArray -or -not (Test-PlausiblePointer $entriesArray)) { return $null }
    $arrayKlass = Read-U64 $entriesArray
    if ($null -eq $arrayKlass) { return $null }
    $stride = Read-U16 (Add-Address $arrayKlass ((ConvertTo-U64 $script:Profile.il2cpp.klassArrayElemSize)))
    $elemOffset = Read-U32 (Add-Address $arrayKlass ((ConvertTo-U64 $script:Profile.il2cpp.klassElemClass)))
    if ($null -eq $stride -or $null -eq $elemOffset -or $stride -lt 12 -or $stride -gt 0x100) { return $null }
    $entryKlass = Add-Address $script:PoolBase ([uint64]$elemOffset)
    if (-not (Test-PlausiblePointer $entryKlass)) { return $null }
    $entryFields = Get-ClassFields $entryKlass

    $hashOff = Find-FieldOffset $entryFields 'hashCode'
    $keyOff = Find-FieldOffset $entryFields 'key'
    $valueOff = Find-FieldOffset $entryFields 'value'
    if ($null -eq $hashOff -or $null -eq $keyOff -or $null -eq $valueOff) { return $null }
    if ($hashOff -lt 0x10 -or $keyOff -lt 0x10 -or $valueOff -lt 0x10) { return $null }

    $layout = [pscustomobject]@{
        entriesOff = $entriesOff
        countOff   = $countOff
        stride     = [uint64]$stride
        hashOff    = [uint64]($hashOff - 0x10)
        keyOff     = [uint64]($keyOff - 0x10)
        valueOff   = [uint64]($valueOff - 0x10)
    }
    $script:DictLayouts[$cacheKey] = $layout
    return $layout
}

function Get-DictEntries {
    param([uint64]$DictObject, [int]$Max = 65536)
    if ($DictObject -eq 0 -or -not (Test-PlausiblePointer $DictObject)) { return $null }
    $layout = Get-DictLayout $DictObject
    if ($null -eq $layout) { return $null }
    $rawCount = Read-I32 (Add-Address $DictObject $layout.countOff)
    if ($null -eq $rawCount -or $rawCount -le 0) {
        return [pscustomobject]@{ layout = $layout; entries = @() }
    }
    $entriesArray = Read-U64 (Add-Address $DictObject $layout.entriesOff)
    if ($null -eq $entriesArray -or -not (Test-PlausiblePointer $entriesArray)) {
        return [pscustomobject]@{ layout = $layout; entries = @() }
    }
    $arrayLength = Read-U32 (Add-Address $entriesArray ([uint64]0x18))
    if ($null -eq $arrayLength) {
        return [pscustomobject]@{ layout = $layout; entries = @() }
    }
    $count = [Math]::Min([int]$rawCount, [Math]::Min([int]$arrayLength, $Max))
    $stride = [int]$layout.stride
    $data = Read-Bytes (Add-Address $entriesArray ([uint64]0x20)) ($count * $stride)
    if ($null -eq $data) { return $null }

    $entries = [Collections.Generic.List[object]]::new()
    for ($index = 0; $index -lt $count; $index++) {
        $base = $index * $stride
        if ($base + $stride -gt $data.Length) { break }
        $hash = [BitConverter]::ToInt32($data, $base + [int]$layout.hashOff)
        if ($hash -lt 0) { continue }
        if ($base + [int]$layout.keyOff + 8 -gt $data.Length -or $base + [int]$layout.valueOff + 8 -gt $data.Length) { break }
        $key = [BitConverter]::ToUInt64($data, $base + [int]$layout.keyOff)
        $value = [BitConverter]::ToUInt64($data, $base + [int]$layout.valueOff)
        $entryAddress = Add-Address $entriesArray ([uint64](0x20 + $base))
        $entries.Add([pscustomobject]@{
                address = $entryAddress
                key     = $key
                value   = $value
            })
    }
    return [pscustomobject]@{ layout = $layout; entries = $entries.ToArray() }
}

function Get-ListLayout {
    param([uint64]$ListObject)
    if ($ListObject -eq 0 -or -not (Test-PlausiblePointer $ListObject)) { return $null }
    $klass = Read-U64 $ListObject
    if ($null -eq $klass) { return $null }
    $cacheKey = $klass.ToString()
    if ($script:ListLayouts.ContainsKey($cacheKey)) { return $script:ListLayouts[$cacheKey] }

    $className = Get-Class-Name $klass
    if ([string]::IsNullOrEmpty($className)) { return $null }
    if ($className.StartsWith('RepeatedField`')) {
        $layout = [pscustomobject]@{ itemsOff = [uint64]0x10; sizeOff = [uint64]0x18 }
        $script:ListLayouts[$cacheKey] = $layout
        return $layout
    }
    if (-not $className.StartsWith('List`')) { return $null }
    $fields = Get-ClassFields $klass
    $itemsOff = Find-FieldOffset $fields '_items' -InstanceOnly
    $sizeOff = Find-FieldOffset $fields '_size' -InstanceOnly
    if ($null -eq $itemsOff -or $null -eq $sizeOff) { return $null }
    $layout = [pscustomobject]@{ itemsOff = $itemsOff; sizeOff = $sizeOff }
    $script:ListLayouts[$cacheKey] = $layout
    return $layout
}

function Get-ListU64 {
    param([uint64]$ListObject, [int]$Max = 512)
    $layout = Get-ListLayout $ListObject
    if ($null -eq $layout) { return ,@() }
    $rawSize = Read-I32 (Add-Address $ListObject $layout.sizeOff)
    if ($null -eq $rawSize -or $rawSize -le 0) { return ,@() }
    $items = Read-U64 (Add-Address $ListObject $layout.itemsOff)
    if ($null -eq $items -or -not (Test-PlausiblePointer $items)) { return ,@() }
    $arrayLength = Read-U32 (Add-Address $items ([uint64]0x18))
    if ($null -eq $arrayLength) { return ,@() }
    $count = [Math]::Min([int]$rawSize, [Math]::Min([int]$arrayLength, $Max))
    $data = Read-Bytes (Add-Address $items ([uint64]0x20)) ($count * 8)
    if ($null -eq $data) { return ,@() }
    $values = [Collections.Generic.List[uint64]]::new()
    for ($index = 0; $index -lt $count; $index++) {
        $values.Add([BitConverter]::ToUInt64($data, $index * 8))
    }
    return ,$values.ToArray()
}

function Get-U32Array {
    param([uint64]$ArrayObject, [int]$Max = 16)
    if (-not (Test-PlausiblePointer $ArrayObject)) { return ,@() }
    $arrayLength = Read-U32 (Add-Address $ArrayObject ([uint64]0x18))
    if ($null -eq $arrayLength) { return ,@() }
    $count = [Math]::Min([int]$arrayLength, $Max)
    $data = Read-Bytes (Add-Address $ArrayObject ([uint64]0x20)) ($count * 4)
    if ($null -eq $data) { return ,@() }
    $values = [Collections.Generic.List[uint32]]::new()
    for ($index = 0; $index -lt $count; $index++) {
        $values.Add([BitConverter]::ToUInt32($data, $index * 4))
    }
    return ,$values.ToArray()
}

function Wrap-Mod12 {
    param([int]$Value)
    $remainder = $Value % 12
    if ($remainder -lt 0) { $remainder += 12 }
    return $remainder
}

function Decode-SboxU32 {
    param([uint32]$Raw)
    $xored = $Raw -bxor $script:SboxKey
    $b3 = [uint64]$script:SboxTable[0x400 -bor [int](($xored -shr 24) -band 0xFF)]
    $b2 = [uint64]$script:SboxTable[0x500 -bor [int](($xored -shr 16) -band 0xFF)]
    $b1 = [uint64]$script:SboxTable[0x600 -bor [int](($xored -shr 8) -band 0xFF)]
    $b0 = [uint64]$script:SboxTable[0x700 -bor [int]($xored -band 0xFF)]
    return ConvertTo-U32 (($b3 -shl 24) -bor ($b2 -shl 16) -bor ($b1 -shl 8) -bor $b0)
}

function Decode-SboxF32 {
    param([uint32]$Raw)
    $decoded = Decode-SboxU32 $Raw
    return [BitConverter]::ToSingle([BitConverter]::GetBytes((ConvertTo-U32 $decoded)), 0)
}

function Decode-SafeU32 {
    param([byte[]]$Raw)
    if ($null -eq $Raw -or $Raw.Length -lt 16) { return $null }
    $nonZero = $false
    foreach ($byte in $Raw) { if ($byte -ne 0) { $nonZero = $true; break } }
    if (-not $nonZero) { return [uint32]0 }

    $k1 = [byte[]]::new(4)
    for ($i = 0; $i -lt 4; $i++) {
        $k1[$i] = $script:SafeU32Table[((8 + $i) -shl 8) -bor $Raw[$i]]
    }
    $key = [BitConverter]::ToInt32($k1, 0)
    $rotation = Wrap-Mod12 $key

    $k2 = [byte[]]::new(4)
    $v1 = [byte[]]::new(4)
    $v2 = [byte[]]::new(4)
    for ($i = 0; $i -lt 4; $i++) {
        $k2[$i] = $script:SafeU32Table[((8 + $i) -shl 8) -bor $Raw[4 + (Wrap-Mod12 ($rotation + $i))]]
        $v1[$i] = $script:SafeU32Table[((8 + $i) -shl 8) -bor $Raw[4 + (Wrap-Mod12 ($rotation + $i + 4))]]
        $v2[$i] = $script:SafeU32Table[((8 + $i) -shl 8) -bor $Raw[4 + (Wrap-Mod12 ($rotation + $i + 8))]]
    }
    $value = [BitConverter]::ToUInt32($k1, 0) -bxor [BitConverter]::ToUInt32($v1, 0)
    $expected = [BitConverter]::ToUInt32($k2, 0) -bxor $value
    if ($expected -ne [BitConverter]::ToUInt32($v2, 0)) { return $null }
    return ConvertTo-U32 $value
}

function Decode-SafeF64 {
    param([byte[]]$Raw)
    if ($null -eq $Raw -or $Raw.Length -lt 16) { return $null }
    $nonZero = $false
    foreach ($byte in $Raw) { if ($byte -ne 0) { $nonZero = $true; break } }
    if (-not $nonZero) { return [double]0 }

    $keyBytes = [byte[]]::new(4)
    for ($i = 0; $i -lt 4; $i++) {
        $keyBytes[$i] = $script:SafeF64Table[((8 + $i) -shl 8) -bor $Raw[$i]]
    }
    $key = [BitConverter]::ToInt32($keyBytes, 0)
    $rotation = Wrap-Mod12 $key

    $payload = [byte[]]::new(8)
    for ($i = 0; $i -lt 8; $i++) {
        $payload[$i] = $script:SafeF64Table[((8 + $i) -shl 8) -bor $Raw[4 + (Wrap-Mod12 ($rotation + $i))]]
    }
    $check = [byte[]]::new(4)
    for ($i = 0; $i -lt 4; $i++) {
        $check[$i] = $script:SafeF64Table[((8 + $i) -shl 8) -bor $Raw[4 + (Wrap-Mod12 ($rotation + 8 + $i))]]
    }

    $keyU64 = [GenshinGoProbe.Native]::FromI64([int64]$key)
    $mask = [GenshinGoProbe.Native]::Add64([GenshinGoProbe.Native]::Shl64($keyU64, 32), $keyU64)
    $bits = [GenshinGoProbe.Native]::Xor64([BitConverter]::ToUInt64($payload, 0), $mask)
    $low = [uint32][GenshinGoProbe.Native]::And64($bits, $script:U32Mask)
    $high = [uint32][GenshinGoProbe.Native]::Shr64($bits, 32)
    $expected = [uint32][GenshinGoProbe.Native]::Xor64(
        [GenshinGoProbe.Native]::Xor64($low, [BitConverter]::ToUInt32($keyBytes, 0)),
        $high
    )
    if ($expected -ne [BitConverter]::ToUInt32($check, 0)) { return $null }
    return [BitConverter]::ToDouble([BitConverter]::GetBytes($bits), 0)
}

function Read-SafeU32 {
    param([uint64]$Address)
    $raw = Read-Bytes $Address 16
    if ($null -eq $raw) { return $null }
    return Decode-SafeU32 $raw
}

function Read-SafeF64 {
    param([uint64]$Address)
    $raw = Read-Bytes $Address 16
    if ($null -eq $raw) { return $null }
    return Decode-SafeF64 $raw
}

function Get-GStaticPointer {
    param([string]$Offset)
    return Read-U64 (Add-Address $script:GlobalStatic ([uint64](ConvertTo-U64 $Offset)))
}

function Load-SafeTable {
    param([string]$Offset, [string]$Name)
    $tableObject = Get-GStaticPointer $Offset
    if ($null -eq $tableObject -or -not (Test-PlausiblePointer $tableObject)) { return $null }
    $bounds = Read-U64 (Add-Address $tableObject ([uint64]0x10))
    if ($null -eq $bounds -or -not (Test-PlausiblePointer $bounds)) { return $null }
    $rows = Read-U32 $bounds
    $columns = Read-U32 (Add-Address $bounds ([uint64]0x10))
    if ($null -eq $rows -or $null -eq $columns -or $rows -ne 16 -or $columns -ne 256) {
        throw "$Name 表尺寸异常：$rows x $columns（期望 16 x 256）"
    }
    $flat = Read-Bytes (Add-Address $tableObject ([uint64]0x20)) (16 * 256)
    if ($null -eq $flat) { throw "$Name 表数据不可读" }
    return ,$flat
}

function Initialize-DecodeTables {
    $sboxObject = Get-GStaticPointer $script:Profile.globalStaticOffsets.sboxTable
    if ($null -eq $sboxObject -or -not (Test-PlausiblePointer $sboxObject)) { throw 'S-box 表对象不可读' }
    $script:SboxTable = Read-Bytes (Add-Address $sboxObject ([uint64]0x20)) 2048
    if ($null -eq $script:SboxTable) { throw 'S-box 表数据不可读' }
    $script:SboxKey = Read-U32 (Add-Address $script:Base ([uint64](ConvertTo-U64 $script:Profile.rvAs.sboxXorKey)))
    if ($null -eq $script:SboxKey) { throw 'S-box XOR 密钥不可读' }
    $script:SafeU32Table = Load-SafeTable $script:Profile.globalStaticOffsets.safeU32Table 'SafeUInt32'
    $script:SafeF64Table = Load-SafeTable $script:Profile.globalStaticOffsets.safeF64Table 'SafeDouble'
}

function Resolve-NativeHandle {
    param([uint64]$RawHandle)
    $handle = [GenshinGoProbe.Native]::And64($RawHandle, [Convert]::ToUInt64('FFFFFFFFFFFFFF00', 16))
    if ($handle -eq 0) { return $null }
    if ([GenshinGoProbe.Native]::Shr64($handle, 63) -ne 0) {
        $delta = [GenshinGoProbe.Native]::And64(
            [GenshinGoProbe.Native]::Shr64($handle, 8),
            [Convert]::ToUInt64('003FFFFFFFFFFFFF', 16)
        )
        $signedDelta = if ([GenshinGoProbe.Native]::And64([GenshinGoProbe.Native]::Shr64($handle, 62), [uint64]1) -ne 0) {
            [GenshinGoProbe.Native]::FromI64(-[int64]$delta)
        }
        else {
            $delta
        }
        $address = Add-Address $script:NegBase $signedDelta
        if (Test-PlausiblePointer $address) { return $address }
        return $null
    }

    if (-not (Test-PlausiblePointer $script:PositivePools)) { return $null }
    $poolIndex = [GenshinGoProbe.Native]::And64([GenshinGoProbe.Native]::Shr64($handle, 58), [uint64]0x3F)
    $blockIndex = [GenshinGoProbe.Native]::And64([GenshinGoProbe.Native]::Shr64($handle, 37), [uint64]0x1FFFFF)
    $byteOffset = [GenshinGoProbe.Native]::And64([GenshinGoProbe.Native]::Shr64($handle, 8), [uint64]0x1FFFFFFF)

    $poolCount = Read-U32 (Add-Address $script:PositivePools ([uint64]0x18))
    if ($null -eq $poolCount -or $poolIndex -ge $poolCount) { return $null }
    $pool = Read-U64 (Add-Address (Add-Address $script:PositivePools ([uint64]0x20)) ([uint64]($poolIndex * 8)))
    if ($null -eq $pool) { return $null }
    $chunkTable = Read-U64 (Add-Address $pool ([uint64]0x40))
    if ($null -eq $chunkTable) { return $null }
    $outer = Read-U64 (Add-Address $chunkTable ([uint64]0x10))
    if ($null -eq $outer) { return $null }
    $outerIndex = [GenshinGoProbe.Native]::Shr64($blockIndex, 8)
    $outerLength = Read-U32 (Add-Address $outer ([uint64]0x18))
    if ($null -eq $outerLength -or $outerIndex -ge $outerLength) { return $null }
    $inner = Read-U64 (Add-Address (Add-Address $outer ([uint64]0x20)) ([uint64]($outerIndex * 8)))
    if ($null -eq $inner) { return $null }
    $innerIndex = [GenshinGoProbe.Native]::And64($blockIndex, [uint64]0xFF)
    $innerLength = Read-U32 (Add-Address $inner ([uint64]0x18))
    if ($null -eq $innerLength -or $innerIndex -ge $innerLength) { return $null }
    $block = Read-U64 (Add-Address (Add-Address $inner ([uint64]0x20)) ([uint64]($innerIndex * 8)))
    if ($null -eq $block) { return $null }
    $byteArray = Read-U64 (Add-Address $block ([uint64]0x10))
    if ($null -eq $byteArray) { return $null }
    $address = Add-Address (Add-Address $byteArray ([uint64]0x20)) $byteOffset
    if (Test-PlausiblePointer $address) { return $address }
    return $null
}

function Get-DictMapByU32Key {
    param($DictEntries)
    $map = @{}
    if ($null -eq $DictEntries) { return $map }
    foreach ($entry in @($DictEntries.entries)) {
        $map[[uint32]($entry.key -band $script:U32Mask)] = $entry.value
    }
    return $map
}

function Get-DictMapByU64Key {
    param($DictEntries)
    $map = @{}
    if ($null -eq $DictEntries) { return $map }
    foreach ($entry in @($DictEntries.entries)) {
        $map[[uint64]$entry.key] = $entry.value
    }
    return $map
}

function Get-AffixMap {
    $dict = Get-GStaticPointer $script:Profile.globalStaticOffsets.affixExcel
    if ($null -eq $dict) { return @{} }
    $entries = Get-DictEntries $dict 32768
    $map = @{}
    foreach ($entry in @($entries.entries)) {
        $valueObject = [uint64]$entry.value
        if (-not (Test-PlausiblePointer $valueObject)) { continue }
        $fightProp = Read-U32 (Add-Address $valueObject ([uint64](ConvertTo-U64 $script:Profile.affixExcelFields.fightProp)))
        $rawValue = Read-U32 (Add-Address $valueObject ([uint64](ConvertTo-U64 $script:Profile.affixExcelFields.propValue)))
        if ($null -eq $fightProp -or $null -eq $rawValue) { continue }
        $map[[uint32]($entry.key -band $script:U32Mask)] = @{
            fightProp = ConvertTo-U32 $fightProp
            value     = Decode-SboxF32 (ConvertTo-U32 $rawValue)
        }
    }
    return $map
}

function Get-MainPropMap {
    $dict = Get-GStaticPointer $script:Profile.globalStaticOffsets.mainPropExcel
    if ($null -eq $dict) { return @{} }
    $entries = Get-DictEntries $dict 32768
    $map = @{}
    foreach ($entry in @($entries.entries)) {
        $valueObject = [uint64]$entry.value
        if (-not (Test-PlausiblePointer $valueObject)) { continue }
        $fightProp = Read-U32 (Add-Address $valueObject ([uint64](ConvertTo-U64 $script:Profile.mainPropExcelFields.fightProp)))
        if ($null -ne $fightProp) { $map[[uint32]($entry.key -band $script:U32Mask)] = (ConvertTo-U32 $fightProp) }
    }
    return $map
}

function Get-RarelyUsedTables {
    $reliquaryDict = Get-GStaticPointer $script:Profile.globalStaticOffsets.reliquaryExcel
    $avatarDict = Get-GStaticPointer $script:Profile.globalStaticOffsets.avatarExcel
    $skillDict = Get-GStaticPointer $script:Profile.globalStaticOffsets.skillDepotExcel
    return [pscustomobject]@{
        reliquary = Get-DictMapByU32Key (Get-DictEntries $reliquaryDict 32768)
        avatar    = Get-DictMapByU32Key (Get-DictEntries $avatarDict 32768)
        skill     = Get-DictMapByU32Key (Get-DictEntries $skillDict 32768)
    }
}

function Read-RepeatedFieldU32 {
    param([uint64]$ListObject, [int]$Max = 16)
    if (-not (Test-PlausiblePointer $ListObject)) { return ,@() }
    $rawCount = Read-I32 (Add-Address $ListObject ([uint64]0x18))
    if ($null -eq $rawCount -or $rawCount -le 0) { return ,@() }
    $items = Read-U64 (Add-Address $ListObject ([uint64]0x10))
    if ($null -eq $items -or -not (Test-PlausiblePointer $items)) { return ,@() }
    $arrayLength = Read-U32 (Add-Address $items ([uint64]0x18))
    if ($null -eq $arrayLength) { return ,@() }
    $count = [Math]::Min([int]$rawCount, [Math]::Min([int]$arrayLength, $Max))
    $data = Read-Bytes (Add-Address $items ([uint64]0x20)) ($count * 4)
    if ($null -eq $data) { return ,@() }
    $values = [Collections.Generic.List[uint32]]::new()
    for ($index = 0; $index -lt $count; $index++) {
        $values.Add([BitConverter]::ToUInt32($data, $index * 4))
    }
    return ,$values.ToArray()
}

function Get-FightPropKey {
    param([uint32]$FightProp)
    switch ($FightProp) {
        2 { return 'hp' }
        3 { return 'hp_' }
        5 { return 'atk' }
        6 { return 'atk_' }
        8 { return 'def' }
        9 { return 'def_' }
        20 { return 'critRate_' }
        22 { return 'critDMG_' }
        23 { return 'enerRech_' }
        26 { return 'heal_' }
        28 { return 'eleMas' }
        30 { return 'physical_dmg_' }
        40 { return 'pyro_dmg_' }
        41 { return 'electro_dmg_' }
        42 { return 'hydro_dmg_' }
        43 { return 'dendro_dmg_' }
        44 { return 'anemo_dmg_' }
        45 { return 'geo_dmg_' }
        46 { return 'cryo_dmg_' }
        default { return $null }
    }
}

function Format-SubStat {
    param([uint32]$FightProp, [double]$Sum)
    switch ($FightProp) {
        2 { return ('hp:{0}' -f [Math]::Round($Sum)) }
        3 { return ('hp_:{0:N1}%' -f ($Sum * 100)) }
        5 { return ('atk:{0}' -f [Math]::Round($Sum)) }
        6 { return ('atk_:{0:N1}%' -f ($Sum * 100)) }
        8 { return ('def:{0}' -f [Math]::Round($Sum)) }
        9 { return ('def_:{0:N1}%' -f ($Sum * 100)) }
        20 { return ('critRate_:{0:N1}%' -f ($Sum * 100)) }
        22 { return ('critDMG_:{0:N1}%' -f ($Sum * 100)) }
        23 { return ('enerRech_:{0:N1}%' -f ($Sum * 100)) }
        26 { return ('heal_:{0:N1}%' -f ($Sum * 100)) }
        28 { return ('eleMas:{0}' -f [Math]::Round($Sum)) }
        30 { return ('physical_dmg_:{0:N1}%' -f ($Sum * 100)) }
        40 { return ('pyro_dmg_:{0:N1}%' -f ($Sum * 100)) }
        41 { return ('electro_dmg_:{0:N1}%' -f ($Sum * 100)) }
        42 { return ('hydro_dmg_:{0:N1}%' -f ($Sum * 100)) }
        43 { return ('dendro_dmg_:{0:N1}%' -f ($Sum * 100)) }
        44 { return ('anemo_dmg_:{0:N1}%' -f ($Sum * 100)) }
        45 { return ('geo_dmg_:{0:N1}%' -f ($Sum * 100)) }
        46 { return ('cryo_dmg_:{0:N1}%' -f ($Sum * 100)) }
        default { return ('prop_{0}:{1}' -f $FightProp, $Sum) }
    }
}

function Get-SubStats {
    param([uint64]$RelData, $AffixMap)
    $appendList = Read-U64 (Add-Address $RelData ([uint64](ConvertTo-U64 $script:Profile.reliquaryDataFields.appendProps)))
    if ($null -eq $appendList) { return ,@() }
    $ids = Read-RepeatedFieldU32 $appendList 16
    $totals = [Collections.Generic.List[object]]::new()
    foreach ($affixId in $ids) {
        $affixKey = ConvertTo-U32 $affixId
        if (-not $AffixMap.ContainsKey($affixKey)) { continue }
        $affix = $AffixMap[$affixKey]
        $existing = $null
        for ($i = 0; $i -lt $totals.Count; $i++) {
            if ($totals[$i].fightProp -eq $affix.fightProp) { $existing = $i; break }
        }
        if ($null -ne $existing) {
            $totals[$existing].sum += [double]$affix.value
        }
        else {
            $totals.Add([pscustomobject]@{ fightProp = (ConvertTo-U32 $affix.fightProp); sum = [double]$affix.value })
        }
    }
    $formatted = [Collections.Generic.List[string]]::new()
    foreach ($total in $totals) {
        $formatted.Add((Format-SubStat $total.fightProp $total.sum))
    }
    return ,$formatted.ToArray()
}

function Assert-ArtifactAnchor {
    param($Anchor, $ItemMap, $AffixMap, $MainPropMap, $ReliquaryMap)
    $guid = ConvertTo-U64 $Anchor.guid
    $name = "圣遗物锚点 $(Format-Hex64 $guid)"
    if (-not $ItemMap.ContainsKey($guid)) {
        Add-Check $name $false '背包中存在该 GUID' '未找到'
        return $null
    }
    $wrapper = [uint64]$ItemMap[$guid]
    $itemObject = Read-U64 (Add-Address $wrapper ([uint64](ConvertTo-U64 $script:Profile.itemModule.wrapperInner)))
    if ($null -eq $itemObject -or -not (Test-PlausiblePointer $itemObject)) {
        Add-Check $name $false 'ReliquaryItem 对象可读' '包装对象不可读'
        return $null
    }
    $className = Get-ObjectClassName $itemObject
    if ($className -ne $script:Profile.itemModule.reliquaryClass) {
        Add-Check $name $false $script:Profile.itemModule.reliquaryClass $className
        return $null
    }

    $configId = Read-U32 (Add-Address $itemObject ([uint64](ConvertTo-U64 $script:Profile.reliquaryFields.configId)))
    $lockRaw = Read-U32 (Add-Address $itemObject ([uint64](ConvertTo-U64 $script:Profile.reliquaryFields.lockState)))
    $relData = Read-U64 (Add-Address $itemObject ([uint64](ConvertTo-U64 $script:Profile.reliquaryFields.data)))
    $mainPropId = $null
    $mainStat = $null
    $level = $null
    $subStats = @()
    if ($null -ne $relData -and (Test-PlausiblePointer $relData)) {
        $mainPropId = Read-U32 (Add-Address $relData ([uint64](ConvertTo-U64 $script:Profile.reliquaryDataFields.mainPropId)))
        if ($null -ne $mainPropId -and $MainPropMap.ContainsKey([uint32]$mainPropId)) {
            $mainStat = Get-FightPropKey ([uint32]$MainPropMap[[uint32]$mainPropId])
        }
        $rawLevel = Read-U32 (Add-Address $relData ([uint64](ConvertTo-U64 $script:Profile.reliquaryDataFields.level)))
        if ($null -ne $rawLevel) { $level = if ($rawLevel -gt 0) { [uint32]($rawLevel - 1) } else { [uint32]0 } }
        $subStats = Get-SubStats $relData $AffixMap
    }

    $relCfg = Read-U64 (Add-Address $itemObject ([uint64](ConvertTo-U64 $script:Profile.reliquaryFields.cfg)))
    if ($null -eq $relCfg -or -not (Test-PlausiblePointer $relCfg)) {
        $relCfg = Read-U64 (Add-Address $itemObject ([uint64](ConvertTo-U64 $script:Profile.reliquaryFields.itemCfgFallback)))
    }
    if (($null -eq $relCfg -or -not (Test-PlausiblePointer $relCfg)) -and $ReliquaryMap.ContainsKey([uint32]$configId)) {
        $relCfg = [uint64]$ReliquaryMap[[uint32]$configId]
    }

    $setId = $null
    $slotId = $null
    $rarity = $null
    $cfgPath = 'none'
    if ($null -ne $relCfg -and (Test-PlausiblePointer $relCfg)) {
        $managed = Read-U64 (Add-Address $relCfg ([uint64](ConvertTo-U64 $script:Profile.reliquaryCfgFields.managed)))
        if ($null -ne $managed -and (Test-PlausiblePointer $managed)) {
            $cfgPath = 'managed'
            $rawRank = Read-U32 (Add-Address $managed ([uint64](ConvertTo-U64 $script:Profile.reliquaryCfgFields.managedRank)))
            $rawSlot = Read-U32 (Add-Address $managed ([uint64](ConvertTo-U64 $script:Profile.reliquaryCfgFields.managedEquipType)))
            $rawSet = Read-U32 (Add-Address $managed ([uint64](ConvertTo-U64 $script:Profile.reliquaryCfgFields.managedSetId)))
            if ($null -ne $rawRank) { $rarity = Decode-SboxU32 ([uint32]$rawRank) }
            if ($null -ne $rawSlot) { $slotId = [uint32]$rawSlot }
            if ($null -ne $rawSet) { $setId = Decode-SboxU32 ([uint32]$rawSet) }
        }
        else {
            $rawHandle = Read-U64 (Add-Address $relCfg ([uint64](ConvertTo-U64 $script:Profile.reliquaryCfgFields.handle)))
            if ($null -ne $rawHandle) {
                $native = Resolve-NativeHandle $rawHandle
                if ($null -ne $native) {
                    $cfgPath = 'native'
                    $rawRank = Read-U32 (Add-Address $native ([uint64](ConvertTo-U64 $script:Profile.reliquaryCfgFields.nativeRank)))
                    $rawSlot = Read-U32 (Add-Address $native ([uint64](ConvertTo-U64 $script:Profile.reliquaryCfgFields.nativeEquipType)))
                    $rawSet = Read-U32 (Add-Address $native ([uint64](ConvertTo-U64 $script:Profile.reliquaryCfgFields.nativeSetId)))
                    if ($null -ne $rawRank) { $rarity = Decode-SboxU32 ([uint32]$rawRank) }
                    if ($null -ne $rawSlot) { $slotId = [uint32]$rawSlot }
                    if ($null -ne $rawSet) { $setId = Decode-SboxU32 ([uint32]$rawSet) }
                }
            }
        }
    }

    $actual = [pscustomobject]@{
        guid      = Format-Hex64 $guid
        configId  = if ($null -eq $configId) { $null } else { [uint32]$configId }
        setId     = if ($null -eq $setId) { $null } else { [uint32]$setId }
        slotId    = if ($null -eq $slotId) { $null } else { [uint32]$slotId }
        slot      = if ($null -eq $slotId) { $null } else {
            switch ([uint32]$slotId) { 1 { 'Flower' } 2 { 'Plume' } 3 { 'Sands' } 4 { 'Goblet' } 5 { 'Circlet' } default { 'Unknown' } }
        }
        rarity    = if ($null -eq $rarity) { $null } else { [uint32]$rarity }
        level     = if ($null -eq $level) { $null } else { [uint32]$level }
        mainProp  = if ($null -eq $mainPropId) { $null } else { [uint32]$mainPropId }
        mainStat  = $mainStat
        locked    = ($lockRaw -eq 2)
        subStats  = @($subStats)
        cfgPath   = $cfgPath
    }

    $ok = $true
    $details = [Collections.Generic.List[string]]::new()
    if ($null -ne $Anchor.configId -and $actual.configId -ne (ConvertTo-U32 $Anchor.configId)) { $ok = $false; $details.Add("configId=$($actual.configId)") }
    if ($null -ne $Anchor.setId -and $actual.setId -ne (ConvertTo-U32 $Anchor.setId)) { $ok = $false; $details.Add("setId=$($actual.setId)") }
    if ($null -ne $Anchor.slotId -and $actual.slotId -ne (ConvertTo-U32 $Anchor.slotId)) { $ok = $false; $details.Add("slot=$($actual.slot)") }
    if ($null -ne $Anchor.level -and $actual.level -ne (ConvertTo-U32 $Anchor.level)) { $ok = $false; $details.Add("level=$($actual.level)") }
    if ($null -ne $Anchor.rarity -and $actual.rarity -ne (ConvertTo-U32 $Anchor.rarity)) { $ok = $false; $details.Add("rarity=$($actual.rarity)") }
    if ($null -ne $Anchor.mainStat -and $actual.mainStat -ne [string]$Anchor.mainStat) { $ok = $false; $details.Add("mainStat=$($actual.mainStat)") }
    if ($null -ne $Anchor.locked -and $actual.locked -ne [bool]$Anchor.locked) { $ok = $false; $details.Add("locked=$($actual.locked)") }
    Add-Check $name $ok 'GUID/config/set/slot/level/rarity/lock 一致' ($actual | ConvertTo-Json -Compress) ($details -join ', ')

    if ($null -ne $Anchor.subStats -and @($Anchor.subStats).Count -gt 0) {
        $expectedSubs = @($Anchor.subStats | ForEach-Object { [string]$_ } | Sort-Object)
        $actualSubs = @($actual.subStats | Sort-Object)
        $subsOk = ($actualSubs.Count -eq $expectedSubs.Count) -and -not (Compare-Object $expectedSubs $actualSubs)
        Add-Check "$name 副词条" $subsOk ($expectedSubs -join '|') ($actualSubs -join '|') '参考值为 2026-11-22 导出；期间强化会正常导致差异' 'advisory'
    }
    return $actual
}

function Invoke-Probe {
    $script:Base = if ([string]::IsNullOrWhiteSpace($ModuleBase)) {
        Get-ProcessModuleBase $ProcessId $script:Profile.moduleName
    }
    else {
        ConvertTo-U64 $ModuleBase
    }
    Add-Check 'YuanShen.exe 基址' (Test-PlausiblePointer $script:Base) '可读模块基址' (Format-Hex64 $script:Base)

    $pe = Read-U16 $script:Base
    $peSignature = if ($null -eq $pe) { $null } else {
        $peOffset = Read-U32 (Add-Address $script:Base ([uint64]0x3C))
        if ($null -eq $peOffset) { $null } else {
            $header = Add-Address $script:Base ([uint64]$peOffset)
            $signature = Read-U32 $header
            if ($signature -ne 0x00004550) { $null } else { Read-U32 (Add-Address $header ([uint64]8)) }
        }
    }
    $expectedPe = ConvertTo-U64 $ExpectedPeTimestamp
    $peOk = ($pe -eq 0x5A4D) -and ($null -ne $peSignature) -and ($peSignature -eq $expectedPe)
    if ($SkipPeCheck) {
        Add-Check 'PE TimeDateStamp' ($null -ne $peSignature) "可读（参考 $(Format-Hex64 $expectedPe)，仅记录）" $(if ($null -eq $peSignature) { '不可读' } else { Format-Hex64 $peSignature })
    }
    else {
        Add-Check 'PE TimeDateStamp' $peOk (Format-Hex64 $expectedPe) $(if ($null -eq $peSignature) { '不可读' } else { Format-Hex64 $peSignature }) '客户端更新后请同步 profile 与 crates/agent/src/live/schema.rs'
    }

    $script:GlobalStatic = Read-U64 (Add-Address $script:Base ((ConvertTo-U64 $script:Profile.rvAs.globalStatic)))
    Add-Check 'globalStatic' ($null -ne $script:GlobalStatic -and (Test-PlausiblePointer $script:GlobalStatic)) '可读指针' (Format-Hex64 ([uint64]$script:GlobalStatic))

    $script:NegBase = Read-U64 (Add-Address $script:Base ((ConvertTo-U64 $script:Profile.rvAs.nativeNegBase)))
    $script:PositivePools = if ($null -eq $script:GlobalStatic) { [uint64]0 } else {
        Read-U64 (Add-Address $script:GlobalStatic ((ConvertTo-U64 $script:Profile.globalStaticOffsets.nativePools)))
    }
    Add-Check 'NativeClass 负句柄基址' ($null -ne $script:NegBase -and (Test-PlausiblePointer $script:NegBase)) '可读' (Format-Hex64 ([uint64]$script:NegBase))
    Add-Check 'NativeClass 正句柄池' ($null -ne $script:PositivePools -and (Test-PlausiblePointer $script:PositivePools)) '可读' (Format-Hex64 ([uint64]$script:PositivePools))

    $poolFirst = Read-U64 (Add-Address $script:Base ([uint64](ConvertTo-U64 $script:Profile.rvAs.pool0)))
    $script:PoolBase = if ($null -eq $poolFirst) { [uint64]0 } else { Read-U64 $poolFirst }
    Add-Check 'pool0 二次解引用' ($null -ne $script:PoolBase -and (Test-PlausiblePointer $script:PoolBase)) '可读池基址' (Format-Hex64 ([uint64]$script:PoolBase)) '只解一次会让 Dictionary/List 布局解析失败'

    Initialize-DecodeTables
    Add-Check 'S-box 表' ($null -ne $script:SboxTable) '2048 字节' $(if ($null -eq $script:SboxTable) { '不可读' } else { "$($script:SboxTable.Length) 字节" })
    Add-Check 'S-box XOR 密钥' ($script:SboxKey -ne 0) '非零' (Format-Hex64 ([uint64]$script:SboxKey))
    Add-Check 'SafeUInt32 二维表' ($null -ne $script:SafeU32Table) '16 x 256' $(if ($null -eq $script:SafeU32Table) { '不可读' } else { "$($script:SafeU32Table.Length) 字节" })
    Add-Check 'SafeDouble 二维表' ($null -ne $script:SafeF64Table) '16 x 256' $(if ($null -eq $script:SafeF64Table) { '不可读' } else { "$($script:SafeF64Table.Length) 字节" })

    $playerClass = [string]$script:Profile.singletons.player
    $teamClass = [string]$script:Profile.singletons.team
    $entityClass = [string]$script:Profile.singletons.entity
    $itemClass = [string]$script:Profile.singletons.item

    $manager = Read-U64 (Add-Address $script:GlobalStatic ([uint64](ConvertTo-U64 $script:Profile.globalStaticOffsets.singletonManager)))
    $singletonDict = if ($null -eq $manager) { $null } else {
        Read-U64 (Add-Address $manager ([uint64](ConvertTo-U64 $script:Profile.singletons.managerDict)))
    }
    Add-Check 'SingletonManager' ($null -ne $singletonDict -and (Test-PlausiblePointer $singletonDict)) '可读单例字典' (Format-Hex64 ([uint64]$singletonDict))

    $singletons = @{}
    $singletonEntries = if ($null -eq $singletonDict -or -not (Test-PlausiblePointer ([uint64]$singletonDict))) {
        $null
    }
    else {
        Get-DictEntries ([uint64]$singletonDict) 2048
    }
    if ($null -eq $singletonEntries) {
        Add-Check 'SingletonManager 字典布局' $false 'Dictionary<string, object> 可解析' '布局解析失败' '检查 pool0、Il2CppClass 字段偏移与 Dictionary 动态布局'
    }
    else {
        foreach ($entry in @($singletonEntries.entries)) {
            $key = Read-Il2CppString ([uint64]$entry.key)
            if ([string]::IsNullOrEmpty($key)) { continue }
            $singletons[$key] = [uint64]$entry.value
        }
        Add-Check 'SingletonManager 字典布局' $true '可解析' ("{0} 个单例" -f $singletons.Count)
    }

    $moduleObjects = @{}
    foreach ($pair in @(
            @{ name = 'player'; key = $playerClass },
            @{ name = 'team'; key = $teamClass },
            @{ name = 'entity'; key = $entityClass },
            @{ name = 'item'; key = $itemClass }
        )) {
        $object = if ($singletons.ContainsKey($pair.key)) { [uint64]$singletons[$pair.key] } else { [uint64]0 }
        $moduleObjects[$pair.name] = $object
        Add-Check "单例 $($pair.key)" (Test-PlausiblePointer $object) '存在' (Format-Hex64 $object)
    }

    $uidModule = if (Test-PlausiblePointer $moduleObjects.player) {
        Read-U32 (Add-Address $moduleObjects.player ([uint64](ConvertTo-U64 $script:Profile.playerModule.uid)))
    }
    else { $null }
    $sceneId = if (Test-PlausiblePointer $moduleObjects.player) {
        Read-U32 (Add-Address $moduleObjects.player ([uint64](ConvertTo-U64 $script:Profile.playerModule.sceneId)))
    }
    else { $null }
    $playerData = if (Test-PlausiblePointer $moduleObjects.player) {
        Read-U64 (Add-Address $moduleObjects.player ([uint64](ConvertTo-U64 $script:Profile.playerModule.data)))
    }
    else { $null }
    $dataUid = if ($null -ne $playerData -and (Test-PlausiblePointer $playerData)) {
        Read-U32 (Add-Address $playerData ([uint64](ConvertTo-U64 $script:Profile.playerModule.playerDataUid)))
    }
    else { $null }
    $uidVerified = ($null -ne $dataUid -and [uint32]$dataUid -ne 0 -and ($null -eq $uidModule -or [uint32]$uidModule -eq 0 -or [uint32]$uidModule -eq [uint32]$dataUid))
    Add-Check 'UID / 场景' $uidVerified '非零且模块与 PlayerData 一致' ("uid=$dataUid module_uid=$uidModule scene=$sceneId")

    $team = if (Test-PlausiblePointer $moduleObjects.team) {
        Get-ListU64 (Read-U64 (Add-Address $moduleObjects.team ([uint64](ConvertTo-U64 $script:Profile.teamModule.activeTeam)))) 16
    }
    else { ,@() }
    $owned = if (Test-PlausiblePointer $moduleObjects.team) {
        Get-ListU64 (Read-U64 (Add-Address $moduleObjects.team ([uint64](ConvertTo-U64 $script:Profile.teamModule.ownedAvatars)))) 512
    }
    else { ,@() }
    Add-Check '当前队伍' ($team.Count -gt 0) '至少 1 人' ("{0} 人" -f $team.Count) '未登录或仍在加载时可能为空' 'advisory'
    Add-Check '已拥有角色列表' ($owned.Count -gt 0) '至少 1 人' ("{0} 人" -f $owned.Count) '未登录或仍在加载时可能为空' 'advisory'

    $avatarConfigIds = [Collections.Generic.List[uint32]]::new()
    $skillDepotIds = [Collections.Generic.List[uint32]]::new()
    $avatarCount = 0
    $levelMismatch = 0
    if (Test-PlausiblePointer $moduleObjects.entity) {
        $entityDict = Read-U64 (Add-Address $moduleObjects.entity ([uint64](ConvertTo-U64 $script:Profile.entityModule.dict)))
        $entityEntries = Get-DictEntries $entityDict 4096
        $ownedSet = [Collections.Generic.HashSet[uint64]]::new()
        foreach ($guid in $owned) { [void]$ownedSet.Add([uint64]$guid) }
        if ($null -ne $entityEntries) {
            foreach ($entry in @($entityEntries.entries)) {
                $object = [uint64]$entry.value
                if (-not (Test-PlausiblePointer $object)) { continue }
                if ((Get-ObjectClassName $object) -ne $script:Profile.entityModule.avatarClass) { continue }
                $guid = Read-U64 (Add-Address $object ([uint64](ConvertTo-U64 $script:Profile.avatarFields.guid)))
                if ($null -eq $guid -or $guid -eq 0) { $guid = [uint64]$entry.key }
                if ($ownedSet.Count -gt 0 -and -not $ownedSet.Contains($guid)) { continue }
                $avatarCount++
                $configId = Read-SafeU32 (Add-Address $object ([uint64](ConvertTo-U64 $script:Profile.avatarFields.configId)))
                if ($null -ne $configId) { $avatarConfigIds.Add((ConvertTo-U32 $configId)) }
                $depotId = Read-SafeU32 (Add-Address $object ([uint64](ConvertTo-U64 $script:Profile.avatarFields.skillDepotId)))
                if ($null -ne $depotId) { $skillDepotIds.Add((ConvertTo-U32 $depotId)) }

                $propMap = Read-U64 (Add-Address $object ([uint64](ConvertTo-U64 $script:Profile.avatarFields.propMap)))
                $propEntries = Get-DictEntries $propMap 128
                if ($null -ne $propEntries) {
                    $level = $null
                    foreach ($prop in @($propEntries.entries)) {
                        $key = Decode-SafeU32 (Read-Bytes ($prop.address + [uint64]$propEntries.layout.keyOff) 16)
                        if ($key -ne [uint32]$script:Profile.avatarFields.propLevelKey) { continue }
                        $level = Decode-SafeF64 (Read-Bytes ($prop.address + [uint64]$propEntries.layout.valueOff) 16)
                        break
                    }
                    if ($null -eq $level -or $level -lt 1 -or $level -gt 120) { $levelMismatch++ }
                }
            }
        }
    }
    Add-Check '角色实体枚举' ($avatarCount -gt 0) '至少 1 名已拥有角色' ("{0} 名" -f $avatarCount)
    Add-Check 'SafeUInt32 解 configId' (@($avatarConfigIds).Count -gt 0) '全部通过校验和' ("{0} 个" -f @($avatarConfigIds).Count) '解码失败通常意味着 SafeUInt32 表或布局偏移失效'
    Add-Check 'SafeDouble 解等级' ($levelMismatch -eq 0) '全部在 1..120' ("异常 {0} 名" -f $levelMismatch) '等级来自 propMap[4001] 的 SafeDouble'

    foreach ($expectedConfigId in @($script:Profile.anchors.avatarConfigIds)) {
        $expectedKey = ConvertTo-U32 $expectedConfigId
        $found = @($avatarConfigIds | Where-Object { $_ -eq $expectedKey }).Count -gt 0
        Add-Check "角色 configId $expectedConfigId" $found '已拥有角色中出现' '未找到' '若账号未拥有该角色，请替换 profile 锚点'
    }
    foreach ($expectedDepotId in @($script:Profile.anchors.skillDepotIds)) {
        $expectedKey = ConvertTo-U32 $expectedDepotId
        $found = @($skillDepotIds | Where-Object { $_ -eq $expectedKey }).Count -gt 0
        Add-Check "技能库 $expectedDepotId" $found '已拥有角色中出现' '未找到' '若账号未拥有对应角色，请替换 profile 锚点'
    }

    $tables = Get-RarelyUsedTables
    $affixMap = Get-AffixMap
    $mainPropMap = Get-MainPropMap
    foreach ($expectedConfigId in @($script:Profile.anchors.avatarConfigIds)) {
        $expectedKey = ConvertTo-U32 $expectedConfigId
        Add-Check "AvatarExcelConfig $expectedConfigId" $tables.avatar.ContainsKey($expectedKey) 'Excel 表中存在' '未找到'
    }
    foreach ($anchor in @($script:Profile.anchors.affixes)) {
        $affixId = ConvertTo-U32 $anchor.id
        if (-not $affixMap.ContainsKey($affixId)) {
            Add-Check "Affix $affixId" $false '表中存在' '未找到'
            continue
        }
        $actual = $affixMap[$affixId]
        $valueOk = [Math]::Abs([double]$actual.value - [double]$anchor.value) -lt 0.0005
        Add-Check "Affix $affixId" (($actual.fightProp -eq (ConvertTo-U32 $anchor.fightProp)) -and $valueOk) `
            ("prop={0} value={1}" -f $anchor.fightProp, $anchor.value) `
            ("prop={0} value={1}" -f $actual.fightProp, $actual.value) `
            'S-box u32/f32 自检'
    }
    foreach ($depotId in @($script:Profile.anchors.skillDepotIds)) {
        $depotKey = ConvertTo-U32 $depotId
        if (-not $tables.skill.ContainsKey($depotKey)) {
            Add-Check "技能库表 $depotId" $false 'Excel 表中存在' '未找到'
            continue
        }
        $valueObject = [uint64]$tables.skill[$depotKey]
        if (-not (Test-PlausiblePointer $valueObject)) {
            Add-Check "技能库表 $depotId" $false '记录对象可读' '不可读'
            continue
        }
        $rawEnergy = Read-U32 (Add-Address $valueObject ([uint64](ConvertTo-U64 $script:Profile.skillDepotFields.energySkill)))
        $energy = if ($null -eq $rawEnergy) { $null } else { Decode-SboxU32 ([uint32]$rawEnergy) }
        $arrays = @()
        foreach ($offset in @($script:Profile.skillDepotFields.arrays)) {
            $arrayObject = Read-U64 (Add-Address $valueObject ([uint64](ConvertTo-U64 $offset)))
            $rawValues = Get-U32Array $arrayObject 16
            $arrays += , @($rawValues | ForEach-Object { Decode-SboxU32 ([uint32]$_) })
        }
        Add-Check "技能库表 $depotId" ($null -ne $energy -and [uint32]$energy -ne 0) 'S-box 解出非零爆发技能' ("energy=$energy arrays=$($arrays | ConvertTo-Json -Compress)")
    }

    $itemEntries = $null
    $itemMap = @{}
    $artifactCount = 0
    if (Test-PlausiblePointer $moduleObjects.item) {
        $itemDict = Read-U64 (Add-Address $moduleObjects.item ([uint64](ConvertTo-U64 $script:Profile.itemModule.dict)))
        $itemEntries = Get-DictEntries $itemDict 32768
        if ($null -ne $itemEntries) {
            $itemMap = Get-DictMapByU64Key $itemEntries
            foreach ($entry in @($itemEntries.entries)) {
                $wrapper = [uint64]$entry.value
                if (-not (Test-PlausiblePointer $wrapper)) { continue }
                $inner = Read-U64 (Add-Address $wrapper ([uint64](ConvertTo-U64 $script:Profile.itemModule.wrapperInner)))
                if ($null -eq $inner -or -not (Test-PlausiblePointer $inner)) { continue }
                if ((Get-ObjectClassName $inner) -eq $script:Profile.itemModule.reliquaryClass) { $artifactCount++ }
            }
        }
    }
    Add-Check '物品字典条目' ($itemMap.Count -gt 0) '至少 1 条' ("{0} 条" -f $itemMap.Count)
    Add-Check '圣遗物数量' ($artifactCount -gt 0) '至少 1 件' ("{0} 件" -f $artifactCount)

    $anchorResults = [Collections.Generic.List[object]]::new()
    foreach ($anchor in @($script:Profile.anchors.artifacts)) {
        $result = Assert-ArtifactAnchor $anchor $itemMap $affixMap $mainPropMap $tables.reliquary
        if ($null -ne $result) { $anchorResults.Add($result) }
    }

    $textMapObject = Get-GStaticPointer $script:Profile.globalStaticOffsets.textMapDelegate
    $textMapValue = if ($null -eq $textMapObject) { [uint64]0 } else { [uint64]$textMapObject }
    $textMapClass = if (Test-PlausiblePointer $textMapValue) { Get-ObjectClassName $textMapValue } else { $null }
    Add-Check 'TextMap 全局委托' (Test-PlausiblePointer $textMapValue) '可读全局静态' ("class=$textMapClass") 'TextMap 在 globalStatic，不在 SingletonManager'

    return [pscustomobject]@{
        version                  = $GameVersion
        processName              = $ProcessName
        processId                = $ProcessId
        moduleBase               = Format-Hex64 $script:Base
        peTimestamp              = if ($null -eq $peSignature) { $null } else { Format-Hex64 $peSignature }
        expectedPeTimestamp      = Format-Hex64 $expectedPe
        globalStatic             = Format-Hex64 $script:GlobalStatic
        poolBase                 = Format-Hex64 $script:PoolBase
        sboxXorKey               = Format-Hex64 ([uint64]$script:SboxKey)
        singletonCount           = $singletons.Count
        singletonNames           = @($singletons.Keys | Sort-Object)
        modules                  = [pscustomobject]@{
            player = Format-Hex64 ([uint64]$moduleObjects.player)
            team   = Format-Hex64 ([uint64]$moduleObjects.team)
            entity = Format-Hex64 ([uint64]$moduleObjects.entity)
            item   = Format-Hex64 ([uint64]$moduleObjects.item)
        }
        uid                      = $dataUid
        uidModule                = $uidModule
        sceneId                  = $sceneId
        teamCount                = $team.Count
        ownedAvatarCount         = $owned.Count
        avatarCount              = $avatarCount
        avatarConfigIds          = @($avatarConfigIds | Sort-Object -Unique)
        skillDepotIds            = @($skillDepotIds | Sort-Object -Unique)
        itemCount                = $itemMap.Count
        artifactCount            = $artifactCount
        textMapDelegateClass     = $textMapClass
        anchors                  = $anchorResults.ToArray()
        checks                   = $script:Checks.ToArray()
    }
}

$process = $null
if ($SelfTest) {
    $script:SboxTable = [byte[]]::new(2048)
    for ($lane = 0; $lane -lt 4; $lane++) {
        for ($b = 0; $b -lt 256; $b++) {
            $script:SboxTable[0x400 + $lane * 0x100 + $b] = [byte]($b -bxor 0x5A)
        }
    }
    $script:SboxKey = [uint32]0x328FC119
    $rawU32 = [uint32](([uint32]501201) -bxor ([uint32]0x5A5A5A5A) -bxor ([uint32]$script:SboxKey))
    Add-Check 'SelfTest S-box u32' ((Decode-SboxU32 $rawU32) -eq [uint32]501201) '501201' (Decode-SboxU32 $rawU32)
    # 高位置 1 的解码结果必须按无符号 32 位返回，不能被 PowerShell 的 Int32 移位变成负数。
    $highBitValue = [Convert]::ToUInt32('80000001', 16)
    $highBitXored = [uint32]($highBitValue -bxor [uint32]0x5A5A5A5A)
    $highBitRaw = [uint32]($highBitXored -bxor [uint32]$script:SboxKey)
    Add-Check 'SelfTest S-box 高位' ((Decode-SboxU32 $highBitRaw) -eq $highBitValue) '0x80000001' (Decode-SboxU32 $highBitRaw)
    $allOnes = [Convert]::ToUInt32('FFFFFFFF', 16)
    Add-Check 'SelfTest u32 负值截断' ((ConvertTo-U32 (-1)) -eq $allOnes) '0xFFFFFFFF' (ConvertTo-U32 (-1))
    Add-Check 'SelfTest u64 负值截断' ((ConvertTo-U64 (-1)) -eq [Convert]::ToUInt64('FFFFFFFF', 16)) '0xFFFFFFFF' (ConvertTo-U64 (-1))
    $expectedF32 = [single]0.0272
    $rawF32Bits = [BitConverter]::ToUInt32([BitConverter]::GetBytes($expectedF32), 0)
    $rawF32 = [uint32](($rawF32Bits -bxor ([uint32]0x5A5A5A5A)) -bxor ([uint32]$script:SboxKey))
    $decodedF32 = Decode-SboxF32 $rawF32
    Add-Check 'SelfTest S-box f32' ([Math]::Abs([double]$decodedF32 - [double]$expectedF32) -lt 0.000001) '0.0272' $decodedF32

    $flat = [byte[]]::new(4096)
    for ($row = 0; $row -lt 16; $row++) {
        for ($column = 0; $column -lt 256; $column++) {
            $flat[($row -shl 8) -bor $column] = [byte]$column
        }
    }
    $script:SafeU32Table = $flat
    $script:SafeF64Table = $flat

    foreach ($case in @(
            @(0x12345678, [Convert]::ToUInt32('CAFEBABE', 16), 10000106),
            @([Convert]::ToUInt32('FEDCBA98', 16), 0x01020304, 702),
            @([Convert]::ToUInt32('80000001', 16), 0x7FFFFFFF, 4001)
        )) {
        $k1 = [uint32]$case[0]
        $k2 = [uint32]$case[1]
        $value = [uint32]$case[2]
        $encoded = [byte[]]::new(16)
        $k1Bytes = [BitConverter]::GetBytes($k1)
        $k2Bytes = [BitConverter]::GetBytes($k2)
        $v1Bytes = [BitConverter]::GetBytes([uint32]($value -bxor $k1))
        $v2Bytes = [BitConverter]::GetBytes([uint32]($value -bxor $k2))
        [Array]::Copy($k1Bytes, 0, $encoded, 0, 4)
        $rotation = Wrap-Mod12 ([BitConverter]::ToInt32($k1Bytes, 0))
        for ($i = 0; $i -lt 4; $i++) {
            $encoded[4 + (Wrap-Mod12 ($rotation + $i))] = $k2Bytes[$i]
            $encoded[4 + (Wrap-Mod12 ($rotation + $i + 4))] = $v1Bytes[$i]
            $encoded[4 + (Wrap-Mod12 ($rotation + $i + 8))] = $v2Bytes[$i]
        }
        $decoded = Decode-SafeU32 $encoded
        Add-Check "SelfTest SafeUInt32 $value" ($decoded -eq $value) $value $decoded
        $broken = [byte[]]$encoded.Clone()
        $broken[7] = [byte]($broken[7] -bxor 1)
        Add-Check "SelfTest SafeUInt32 $value 校验和拒绝" ($null -eq (Decode-SafeU32 $broken)) 'null' (Decode-SafeU32 $broken)
    }

    foreach ($case in @(
            @(123456789, 90.0),
            @(-987654321, 80.0),
            @(-1, 1.0)
        )) {
        $key = [int32]$case[0]
        $value = [double]$case[1]
        $keyBytes = [BitConverter]::GetBytes($key)
        $encoded = [byte[]]::new(16)
        [Array]::Copy($keyBytes, 0, $encoded, 0, 4)
        $keyU64 = [GenshinGoProbe.Native]::FromI64([int64]$key)
        $mask = [GenshinGoProbe.Native]::Add64([GenshinGoProbe.Native]::Shl64($keyU64, 32), $keyU64)
        $bits = [BitConverter]::ToUInt64([BitConverter]::GetBytes($value), 0)
        $payload = [GenshinGoProbe.Native]::Xor64($bits, $mask)
        $check = [uint32][GenshinGoProbe.Native]::Xor64(
            [GenshinGoProbe.Native]::Xor64([uint32][GenshinGoProbe.Native]::And64($bits, $script:U32Mask), [BitConverter]::ToUInt32($keyBytes, 0)),
            [uint32][GenshinGoProbe.Native]::Shr64($bits, 32)
        )
        $rotation = Wrap-Mod12 $key
        $payloadBytes = [BitConverter]::GetBytes($payload)
        $checkBytes = [BitConverter]::GetBytes($check)
        for ($i = 0; $i -lt 8; $i++) {
            $encoded[4 + (Wrap-Mod12 ($rotation + $i))] = $payloadBytes[$i]
        }
        for ($i = 0; $i -lt 4; $i++) {
            $encoded[4 + (Wrap-Mod12 ($rotation + 8 + $i))] = $checkBytes[$i]
        }
        $decoded = Decode-SafeF64 $encoded
        Add-Check "SelfTest SafeDouble $value" ($null -ne $decoded -and [Math]::Abs([double]$decoded - $value) -lt 1e-12) $value $decoded
        $broken = [byte[]]$encoded.Clone()
        $broken[9] = [byte]($broken[9] -bxor 1)
        Add-Check "SelfTest SafeDouble $value 校验和拒绝" ($null -eq (Decode-SafeF64 $broken)) 'null' (Decode-SafeF64 $broken)
    }

    $script:NegBase = [uint64]0x0000020000100000
    $positiveHandle = [GenshinGoProbe.Native]::Or64(
        [GenshinGoProbe.Native]::Or64([GenshinGoProbe.Native]::Shl64([uint64]1, 63), [GenshinGoProbe.Native]::Shl64([uint64]0x1234, 8)),
        [uint64]0x42
    )
    $positiveAddress = Resolve-NativeHandle $positiveHandle
    Add-Check 'SelfTest NativeClass 正向负句柄' ($positiveAddress -eq [uint64]0x0000020000101234) '0x20000101234' (Format-Hex64 ([uint64]$positiveAddress))
    $negativeHandle = [GenshinGoProbe.Native]::Or64(
        [GenshinGoProbe.Native]::Or64([GenshinGoProbe.Native]::Shl64([uint64]1, 63), [GenshinGoProbe.Native]::Shl64([uint64]1, 62)),
        [GenshinGoProbe.Native]::Or64([GenshinGoProbe.Native]::Shl64([uint64]0x1000, 8), [uint64]0x11)
    )
    $negativeAddress = Resolve-NativeHandle $negativeHandle
    Add-Check 'SelfTest NativeClass 负向负句柄' ($negativeAddress -eq [uint64]0x00000200000FF000) '0x200000FF000' (Format-Hex64 ([uint64]$negativeAddress))

    $selfTestFailures = @($script:Checks | Where-Object { -not $_.ok })
    $selfTestReport = [pscustomobject]@{
        status = if ($selfTestFailures.Count -eq 0) { 'ok' } else { 'failed' }
        mode   = 'self-test'
        checks = $script:Checks.ToArray()
    }
    [IO.File]::WriteAllText([IO.Path]::GetFullPath($OutputPath), ($selfTestReport | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false))
    Write-Host ("SelfTest 结论：{0}（失败 {1} 项），报告 {2}" -f $selfTestReport.status, $selfTestFailures.Count, [IO.Path]::GetFullPath($OutputPath))
    if ($selfTestFailures.Count -gt 0 -and -not $AllowFailures) { exit 1 }
    exit 0
}

try {
    if ($ProcessId -ne 0) {
        $process = Get-Process -Id $ProcessId -ErrorAction Stop
    }
    else {
        $process = Get-Process -Name $ProcessName -ErrorAction Stop | Select-Object -First 1
        $ProcessId = [uint32]$process.Id
    }
}
catch {
    $message = "未找到游戏进程 $ProcessName：$($_.Exception.Message)"
    Write-Host $message -ForegroundColor Red
    $report = [pscustomobject]@{ status = 'failed'; error = $message; checks = @() }
    [IO.File]::WriteAllText($OutputPath, ($report | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false))
    exit 3
}

$script:Handle = [GenshinGoProbe.Native]::OpenProcess(0x0410, $false, [uint32]$process.Id)
if ($script:Handle -eq [IntPtr]::Zero) {
    $code = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
    $message = "无法以只读方式打开进程 $($process.Id)（Win32 错误 $code）。请在管理员 PowerShell 中重新运行。"
    Write-Host $message -ForegroundColor Red
    $report = [pscustomobject]@{ status = 'failed'; error = $message; processId = $process.Id; checks = @() }
    [IO.File]::WriteAllText($OutputPath, ($report | ConvertTo-Json -Depth 8), [Text.UTF8Encoding]::new($false))
    exit 4
}

try {
    Write-Host ("== 原神只读偏移探针 == 进程 {0} (PID {1})，profile {2} ==" -f $ProcessName, $process.Id, $script:Profile.version)
    $probe = Invoke-Probe
    $criticalFailures = @($script:Checks | Where-Object { -not $_.ok -and $_.severity -eq 'critical' })
    $advisoryFailures = @($script:Checks | Where-Object { -not $_.ok -and $_.severity -eq 'advisory' })
    $status = if ($criticalFailures.Count -gt 0) { 'failed' } else { 'ok' }
    $report = [pscustomobject]@{
        status            = $status
        generatedAt       = (Get-Date).ToString('o')
        error             = $null
        criticalFailures  = $criticalFailures.Count
        advisoryFailures  = $advisoryFailures.Count
        result            = $probe
        checks            = $script:Checks.ToArray()
    }
}
catch {
    $script:Failure = $_.Exception.Message
    Write-Host ("探针执行失败：{0}" -f $script:Failure) -ForegroundColor Red
    $report = [pscustomobject]@{
        status  = 'failed'
        error   = $script:Failure
        checks  = $script:Checks.ToArray()
    }
}
finally {
    if ($script:Handle -ne [IntPtr]::Zero) {
        [void][GenshinGoProbe.Native]::CloseHandle($script:Handle)
        $script:Handle = [IntPtr]::Zero
    }
}

[IO.File]::WriteAllText(
    [IO.Path]::GetFullPath($OutputPath),
    ($report | ConvertTo-Json -Depth 10),
    [Text.UTF8Encoding]::new($false)
)
Write-Host ''
Write-Host ("结论：{0}（critical={1}，advisory={2}）" -f $report.status, $report.criticalFailures, $report.advisoryFailures)
Write-Host ("报告：{0}" -f [IO.Path]::GetFullPath($OutputPath))
if ($report.status -ne 'ok' -and -not $AllowFailures) { exit 1 }
exit 0
