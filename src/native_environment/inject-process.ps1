$ErrorActionPreference = 'Stop'
$connection = [Net.Sockets.TcpClient]::new()
try {
    $connection.Connect([Net.IPAddress]::Loopback, $port)
    $stream = $connection.GetStream()
    $stream.ReadTimeout = 15000
    $utf8NoBom = [Text.UTF8Encoding]::new($false)
    $reader = [IO.StreamReader]::new($stream, $utf8NoBom, $false, 1024, $true)
    $writer = [IO.StreamWriter]::new($stream, $utf8NoBom, 1024, $true)

    if ($reader.ReadLine() -cne $token) { return }
    $requestLine = $reader.ReadLine()
    if ([string]::IsNullOrWhiteSpace($requestLine)) { return }
    $request = $requestLine | ConvertFrom-Json

    $csharp = @'
using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

public static class GenshinGoInjector {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct STARTUPINFOW {
        public uint cb;
        public string lpReserved;
        public string lpDesktop;
        public string lpTitle;
        public uint dwX;
        public uint dwY;
        public uint dwXSize;
        public uint dwYSize;
        public uint dwXCountChars;
        public uint dwYCountChars;
        public uint dwFillAttribute;
        public uint dwFlags;
        public ushort wShowWindow;
        public ushort cbReserved2;
        public IntPtr lpReserved2;
        public IntPtr hStdInput;
        public IntPtr hStdOutput;
        public IntPtr hStdError;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct PROCESS_INFORMATION {
        public IntPtr hProcess;
        public IntPtr hThread;
        public uint dwProcessId;
        public uint dwThreadId;
    }

    const uint CREATE_SUSPENDED = 0x00000004;
    const uint CREATE_UNICODE_ENVIRONMENT = 0x00000400;
    const uint MEM_COMMIT = 0x1000;
    const uint MEM_RESERVE = 0x2000;
    const uint MEM_RELEASE = 0x8000;
    const uint PAGE_READWRITE = 0x04;
    const uint WAIT_OBJECT_0 = 0x00000000;
    const uint WAIT_TIMEOUT = 0x00000102;
    const uint PROCESS_DUP_HANDLE = 0x0040;
    const uint SYNCHRONIZE = 0x00100000;
    const uint DUPLICATE_CLOSE_SOURCE = 0x00000001;

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CreateProcessW(
        string lpApplicationName,
        StringBuilder lpCommandLine,
        IntPtr lpProcessAttributes,
        IntPtr lpThreadAttributes,
        bool bInheritHandles,
        uint dwCreationFlags,
        IntPtr lpEnvironment,
        string lpCurrentDirectory,
        ref STARTUPINFOW lpStartupInfo,
        out PROCESS_INFORMATION lpProcessInformation);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern uint ResumeThread(IntPtr hThread);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool TerminateProcess(IntPtr hProcess, uint uExitCode);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool CloseHandle(IntPtr hObject);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern IntPtr VirtualAllocEx(IntPtr hProcess, IntPtr lpAddress, UIntPtr dwSize, uint flAllocationType, uint flProtect);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool VirtualFreeEx(IntPtr hProcess, IntPtr lpAddress, UIntPtr dwSize, uint dwFreeType);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool WriteProcessMemory(IntPtr hProcess, IntPtr lpBaseAddress, byte[] lpBuffer, UIntPtr nSize, out UIntPtr lpNumberOfBytesWritten);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr GetModuleHandleW(string lpModuleName);

    [DllImport("kernel32.dll", CharSet = CharSet.Ansi, ExactSpelling = true, SetLastError = true)]
    static extern IntPtr GetProcAddress(IntPtr hModule, string lpProcName);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern IntPtr CreateRemoteThread(IntPtr hProcess, IntPtr lpThreadAttributes, UIntPtr dwStackSize, IntPtr lpStartAddress, IntPtr lpParameter, uint dwCreationFlags, IntPtr lpThreadId);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern uint WaitForSingleObject(IntPtr hHandle, uint dwMilliseconds);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool GetExitCodeThread(IntPtr hThread, out uint lpExitCode);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern uint GetShortPathNameW(string lpszLongPath, StringBuilder lpszShortPath, uint cchBuffer);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern IntPtr OpenProcess(uint dwDesiredAccess, bool bInheritHandle, uint dwProcessId);

    [DllImport("kernel32.dll")]
    static extern IntPtr GetCurrentProcess();

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool DuplicateHandle(
        IntPtr hSourceProcessHandle,
        IntPtr hSourceHandle,
        IntPtr hTargetProcessHandle,
        out IntPtr lpTargetHandle,
        uint dwDesiredAccess,
        bool bInheritHandle,
        uint dwOptions);

    static string NormalizePath(string rawPath) {
        string full = Path.GetFullPath(rawPath);
        uint needed = GetShortPathNameW(full, null, 0);
        if (needed > 0) {
            var sb = new StringBuilder((int)needed);
            uint written = GetShortPathNameW(full, sb, needed);
            if (written > 0 && written < needed) {
                return sb.ToString();
            }
        }
        return full;
    }

    static int RemoteCall(IntPtr hProcess, string procName, string wideArg) {
        IntPtr k32 = GetModuleHandleW("kernel32.dll");
        if (k32 == IntPtr.Zero) return -1;
        IntPtr fn = GetProcAddress(k32, procName);
        if (fn == IntPtr.Zero) return -1;

        IntPtr remoteMem = IntPtr.Zero;
        if (wideArg != null) {
            byte[] bytes = Encoding.Unicode.GetBytes(wideArg + "\0");
            remoteMem = VirtualAllocEx(hProcess, IntPtr.Zero, (UIntPtr)bytes.Length, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            if (remoteMem == IntPtr.Zero) return -1;
            UIntPtr written;
            if (!WriteProcessMemory(hProcess, remoteMem, bytes, (UIntPtr)bytes.Length, out written)) {
                VirtualFreeEx(hProcess, remoteMem, UIntPtr.Zero, MEM_RELEASE);
                return -1;
            }
        }

        IntPtr hThread = CreateRemoteThread(hProcess, IntPtr.Zero, UIntPtr.Zero, fn, remoteMem, 0, IntPtr.Zero);
        if (hThread == IntPtr.Zero) {
            if (remoteMem != IntPtr.Zero) VirtualFreeEx(hProcess, remoteMem, UIntPtr.Zero, MEM_RELEASE);
            return -1;
        }
        try {
            uint wait = WaitForSingleObject(hThread, 15000);
            if (wait != WAIT_OBJECT_0) {
                return wait == WAIT_TIMEOUT ? -2 : -1;
            }
            if (remoteMem != IntPtr.Zero) VirtualFreeEx(hProcess, remoteMem, UIntPtr.Zero, MEM_RELEASE);
            uint exitCode;
            return (GetExitCodeThread(hThread, out exitCode) && exitCode != 0) ? 1 : -1;
        } finally {
            CloseHandle(hThread);
        }
    }

    public static ulong LaunchAndInject(string directory, string[] plugins, uint parentPid) {
        string exe = Path.Combine(directory, "YuanShen.exe");
        if (!File.Exists(exe)) throw new FileNotFoundException("Missing YuanShen.exe", exe);

        var si = new STARTUPINFOW();
        si.cb = (uint)Marshal.SizeOf(typeof(STARTUPINFOW));
        var cmd = new StringBuilder("\"" + exe + "\"");
        PROCESS_INFORMATION pi;
        if (!CreateProcessW(exe, cmd, IntPtr.Zero, IntPtr.Zero, false, CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT, IntPtr.Zero, directory, ref si, out pi)) {
            throw new Win32Exception(Marshal.GetLastWin32Error(), "CreateProcessW failed");
        }

        bool resumed = false;
        IntPtr duplicated = IntPtr.Zero;
        try {
            if (plugins != null) {
                foreach (string dll in plugins) {
                    if (!File.Exists(dll)) continue;
                    bool dirSet = false;
                    string parentDir = Path.GetDirectoryName(dll);
                    if (!string.IsNullOrEmpty(parentDir)) {
                        dirSet = RemoteCall(pi.hProcess, "SetDllDirectoryW", NormalizePath(parentDir)) == 1;
                    }
                    int loadOutcome = RemoteCall(pi.hProcess, "LoadLibraryW", NormalizePath(dll));
                    if (dirSet && loadOutcome != -2) {
                        RemoteCall(pi.hProcess, "SetDllDirectoryW", null);
                    }
                }
            }

            if (WaitForSingleObject(pi.hProcess, 0) != WAIT_TIMEOUT) {
                throw new InvalidOperationException("Target process exited during plugin loading");
            }

            IntPtr hParent = OpenProcess(PROCESS_DUP_HANDLE, false, parentPid);
            if (hParent == IntPtr.Zero) {
                throw new Win32Exception(Marshal.GetLastWin32Error(), "OpenProcess(parent) failed");
            }
            try {
                if (!DuplicateHandle(GetCurrentProcess(), pi.hProcess, hParent, out duplicated, SYNCHRONIZE, false, 0)) {
                    throw new Win32Exception(Marshal.GetLastWin32Error(), "DuplicateHandle failed");
                }
            } finally {
                CloseHandle(hParent);
            }

            if (ResumeThread(pi.hThread) == 0xFFFFFFFF) {
                int err = Marshal.GetLastWin32Error();
                if (duplicated != IntPtr.Zero) {
                    IntPtr hp = OpenProcess(PROCESS_DUP_HANDLE, false, parentPid);
                    if (hp != IntPtr.Zero) {
                        IntPtr unused;
                        DuplicateHandle(hp, duplicated, IntPtr.Zero, out unused, 0, false, DUPLICATE_CLOSE_SOURCE);
                        CloseHandle(hp);
                    }
                }
                throw new Win32Exception(err, "ResumeThread failed");
            }
            resumed = true;
            return (ulong)duplicated.ToInt64();
        } finally {
            if (!resumed && pi.hProcess != IntPtr.Zero) {
                TerminateProcess(pi.hProcess, 1);
            }
            if (pi.hThread != IntPtr.Zero) CloseHandle(pi.hThread);
            if (pi.hProcess != IntPtr.Zero) CloseHandle(pi.hProcess);
        }
    }
}
'@

    $response = $null
    try {
        Add-Type -TypeDefinition $csharp -Language CSharp
        $plugins = @($request.plugins)
        $handle = [GenshinGoInjector]::LaunchAndInject([string]$request.directory, [string[]]$plugins, [uint32]$request.parent_pid)
        $response = [ordered]@{ ok = $true; handle = [uint64]$handle; error = $null }
    } catch {
        $response = [ordered]@{ ok = $false; handle = [uint64]0; error = $_.Exception.Message }
    }

    $writer.WriteLine(($response | ConvertTo-Json -Compress))
    $writer.Flush()
} finally {
    $connection.Dispose()
}
