#requires -Version 7.2
<#
.SYNOPSIS
    只读检查 Genshin-Go SQLite 数据库结构（UserVersion、各表列名，可选 UID 数据空间存在性）。

.DESCRIPTION
    脚本以 SQLITE_OPEN_READONLY 方式打开数据库，不写入、不建表、不修改任何数据，
    输出只包含结构版本、列名与存在性结论。默认不打开任何文件：必须显式传入
    -DatabasePath 指向隔离测试库或备份副本，或显式传入 -UseLiveData 只读打开
    用户真实库 %LOCALAPPDATA%\Genshin-Go\launcher.sqlite3（会打印警告）。
#>
param(
    [string]$DatabasePath,

    # 显式打开用户真实数据库（%LOCALAPPDATA%\Genshin-Go\launcher.sqlite3，只读）。
    [switch]$UseLiveData,

    [ValidatePattern('\A[1-9][0-9]{8,9}\z')]
    [string]$Uid
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw '此脚本需要 Windows 自带的 winsqlite3.dll' }
if ($UseLiveData -and $DatabasePath) { throw '-DatabasePath 与 -UseLiveData 不能同时使用' }
$liveDatabasePath = $null
if ($env:LOCALAPPDATA) {
    $liveDatabasePath = Join-Path $env:LOCALAPPDATA 'Genshin-Go/launcher.sqlite3' # live-ok: 仅 -UseLiveData 显式分支
}
if ($UseLiveData) {
    if (-not $liveDatabasePath) { throw '无法确定真实数据库路径：LOCALAPPDATA 未设置' }
    $DatabasePath = $liveDatabasePath
    Write-Warning "正在以只读方式打开用户真实数据库：$DatabasePath"
} elseif (-not $DatabasePath) {
    throw '默认不打开用户真实数据库。请通过 -DatabasePath 指定隔离测试库或备份路径，或显式传入 -UseLiveData 只读打开真实库'
}
$database = Get-Item -LiteralPath $DatabasePath
if ($database.PSIsContainer) { throw '请指定 SQLite 数据库文件' }
if ($liveDatabasePath -and [IO.Path]::GetFullPath($database.FullName).Equals(
        [IO.Path]::GetFullPath($liveDatabasePath), [StringComparison]::OrdinalIgnoreCase)) {
    Write-Warning "目标即用户真实数据库（只读打开）：$($database.FullName)"
}

if (-not ('GenshinGo.SqliteInspection' -as [type])) {
    Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace GenshinGo {
    public sealed class SqliteInspection : IDisposable {
        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_open_v2(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string path, out IntPtr db, int flags, IntPtr vfs);

        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_close(IntPtr db);

        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        private delegate int Callback(IntPtr context, int count, IntPtr values, IntPtr names);

        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_exec(IntPtr db,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string sql, Callback callback, IntPtr context, IntPtr error);

        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_prepare_v2(
            IntPtr db, [MarshalAs(UnmanagedType.LPUTF8Str)] string sql, int byteCount, out IntPtr statement, IntPtr tail);

        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_bind_text(
            IntPtr statement, int index, [MarshalAs(UnmanagedType.LPUTF8Str)] string value, int byteCount, IntPtr destructor);

        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_step(IntPtr statement);

        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_column_int(IntPtr statement, int column);

        [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)]
        private static extern int sqlite3_finalize(IntPtr statement);

        private const int OpenReadOnly = 0x01;
        private const int RowReady = 100;
        private static readonly IntPtr Transient = new IntPtr(-1);
        private IntPtr db;

        public SqliteInspection(string path) {
            int status = sqlite3_open_v2(path, out db, OpenReadOnly, IntPtr.Zero);
            if (status != 0) {
                Dispose();
                throw new InvalidOperationException("SQLite open failed (" + status + ")");
            }
        }

        public string[][] Read(string sql) {
            var rows = new List<string[]>();
            int status = sqlite3_exec(db, sql, (context, count, values, names) => {
                var row = new string[count];
                for (int i = 0; i < count; i++) {
                    row[i] = Marshal.PtrToStringUTF8(Marshal.ReadIntPtr(values, i * IntPtr.Size));
                }
                rows.Add(row);
                return 0;
            }, IntPtr.Zero, IntPtr.Zero);
            if (status != 0) throw new InvalidOperationException("SQLite read failed (" + status + ")");
            return rows.ToArray();
        }

        public bool UidSpaceExists(string uid) {
            IntPtr statement;
            int status = sqlite3_prepare_v2(
                db, "SELECT EXISTS(SELECT 1 FROM uid_spaces WHERE uid = ?1);", -1, out statement, IntPtr.Zero);
            if (status != 0) throw new InvalidOperationException("SQLite prepare failed (" + status + ")");
            try {
                status = sqlite3_bind_text(statement, 1, uid, -1, Transient);
                if (status != 0) throw new InvalidOperationException("SQLite bind failed (" + status + ")");
                status = sqlite3_step(statement);
                if (status != RowReady) throw new InvalidOperationException("SQLite step failed (" + status + ")");
                return sqlite3_column_int(statement, 0) != 0;
            } finally {
                sqlite3_finalize(statement);
            }
        }

        public void Dispose() {
            if (db != IntPtr.Zero) {
                sqlite3_close(db);
                db = IntPtr.Zero;
            }
        }
    }
}
'@
}

$reader = [GenshinGo.SqliteInspection]::new($database.FullName)
try {
    $rows = $reader.Read(@'
BEGIN;
PRAGMA user_version;
SELECT schema.name, info.name
FROM sqlite_master AS schema
JOIN pragma_table_info(schema.name) AS info
WHERE schema.type = 'table' AND schema.name NOT GLOB 'sqlite_*'
ORDER BY schema.name, info.cid;
'@)
    $tables = [ordered]@{}
    for ($index = 1; $index -lt $rows.Length; $index++) {
        $row = $rows[$index]
        $tables[$row[0]] += @($row[1])
    }
    $result = [ordered]@{
        UserVersion = [int]$rows[0][0]
        TableColumns = $tables
    }
    if ($Uid) {
        $result.UidSpaceExists = $false
        if ($tables['uid_spaces'] -ccontains 'uid') {
            $result.UidSpaceExists = $reader.UidSpaceExists($Uid)
        }
    }
    [pscustomobject]$result
} finally {
    $reader.Dispose()
}
