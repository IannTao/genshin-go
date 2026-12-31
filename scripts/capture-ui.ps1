#requires -Version 7.2
param(
    [string[]]$Page = @('home'),
    [string]$OutDir = '.scratch/ui-review',
    [int]$Width = 1920,
    [int]$Height = 1280,
    [switch]$Seeded,
    [switch]$Foreground,
    [string]$BaselineRoot = 'tests/screenshots/golden',
    [switch]$CompareBaseline,
    [switch]$UpdateBaseline,
    [double]$MaxDiffRatio = 0.001,
    [int]$PixelTolerance = 8,
    [string[]]$MaskRegion = @(),
    [string[]]$State = @(),
    [switch]$Exact,
    [switch]$ReplayImages,
    [string]$ImageReplayDir = ''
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
# Each page's centered content ceiling at the 1920x1280 review viewport:
# settings uses the standard CONTENT_MAX_WIDTH (1440) two-column panels,
# standard pages use CONTENT_MAX_WIDTH (1440), and dense data pages use
# CONTENT_WIDE_MAX_WIDTH (1600).
$pageMaxWidth = @{
    home         = 1440
    game         = 1440
    account      = 1440
    profile      = 1600
    wishes       = 1600
    inventory    = 1600
    achievements = 1600
    encyclopedia = 1600
    plugins      = 1600
    settings     = 1440
}
$pageAliases = @{
    playtime  = 'game'
    community = 'account'
}
# Optional state matrix flows. Each state writes
# <out>/<page>/<page>-<state>-<light|dark>.png; the default state keeps the
# legacy <out>/<page>/<page>-<light|dark>.png paths.
$stateCatalog = [ordered]@{
    'achievements-filter-active' = @{ page = 'achievements'; driver = 'root' }
    'achievements-empty'         = @{ page = 'achievements'; driver = 'root' }
    'inventory-materials'        = @{ page = 'inventory';    driver = 'root' }
    'inventory-filter-active'    = @{ page = 'inventory';    driver = 'root' }
    'game-verify-filter-active'  = @{ page = 'game';         driver = 'fixture' }
    'game-session-filter-week'   = @{ page = 'game';         driver = 'root' }
    'game-session-filter-cross'  = @{ page = 'game';         driver = 'root' }
    'account-create-form'        = @{ page = 'account';      driver = 'root' }
    'home-narrow'                = @{ page = 'home';         driver = 'root'; width = 760; height = 600 }
    'home-risk-degraded'         = @{ page = 'home';         driver = 'fixture' }
    'home-notification-sync'     = @{ page = 'home';         driver = 'fixture' }
}
# Optional dynamic-region masks per page/variant ("x,y,w,h"). The seeded
# achievements page is fully deterministic and needs none today; the map lets
# future baselines mask clock or relative-time regions without weakening the
# toolbar area.
$goldenMasks = @{
    achievements = @{
        light = @()
        dark = @()
    }
    # Seeded Account embeds the live server failure timestamp in the community
    # sign-in failure-detail row; mask only that dynamic diagnostic row so the
    # rest of the card (including the renamed status label) stays compared.
    account = @{
        light = @('480,820,620,62')
        dark = @('480,820,620,62')
    }
    # Seeded Game Management embeds the temporary fixture directory GUID, the
    # host free-space readout, relative 7-day chart dates and session clock
    # stamps; mask only those dynamic text regions so the toolbar/card geometry
    # and clear button remain part of the pixel baseline.
    game = @{
        light = @(
            '470,242,1750,44',
            '470,290,520,30',
            '480,985,700,42',
            '1195,882,1000,350'
        )
        dark = @(
            '470,242,1750,44',
            '470,290,520,30',
            '480,985,700,42',
            '1195,882,1000,350'
        )
    }
}

if ($CompareBaseline -and $UpdateBaseline) {
    throw 'CompareBaseline 与 UpdateBaseline 不能同时使用'
}
if ($MaxDiffRatio -lt 0 -or $MaxDiffRatio -gt 1) {
    throw 'MaxDiffRatio 必须在 0..1 之间'
}
if ($PixelTolerance -lt 0) {
    throw 'PixelTolerance 不能为负数'
}
foreach ($region in $MaskRegion) {
    if ($region -notmatch '^\s*\d+\s*,\s*\d+\s*,\s*\d+\s*,\s*\d+\s*$') {
        throw "MaskRegion 格式应为 x,y,w,h：$region"
    }
}

$selectedKeys = [Collections.Generic.List[string]]::new()
foreach ($item in $Page) {
    foreach ($rawToken in ($item -split ',')) {
        $key = $rawToken.Trim().ToLowerInvariant()
        if (-not $key) { continue }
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
}
if ($selectedKeys.Count -eq 0) {
    throw '至少需要指定一个页面'
}
if ($Width -le 0 -or $Height -le 0) {
    throw '截图视口宽高必须为正整数'
}

$stateTokens = [Collections.Generic.List[string]]::new()
foreach ($item in $State) {
    foreach ($token in ($item -split ',')) {
        $normalized = $token.Trim().ToLowerInvariant()
        if ($normalized -and -not $stateTokens.Contains($normalized)) {
            $stateTokens.Add($normalized)
        }
    }
}
$stateExplicit = $stateTokens.Count -gt 0
# Omitted -State keeps legacy unseeded default-page capture; with -Seeded it
# expands to the full state matrix so `-Seeded -Page all` stays complete.
$stateAll = if ($stateExplicit) { $stateTokens.Contains('all') } else { [bool]$Seeded }
$includeDefault = -not $stateExplicit -or $stateAll -or $stateTokens.Contains('default')
$includeLegacyStates = $stateAll
$selectedNewStates = [Collections.Generic.List[hashtable]]::new()
$stateSelection = {
    param([string]$stateId)
    $entry = $stateCatalog[$stateId]
    if (-not $selectedKeys.Contains($entry.page)) {
        throw "状态 '$stateId' 属于页面 '$($entry.page)'，请将该页面加入 -Page"
    }
    $selectedNewStates.Add(@{
        id     = $stateId
        page   = $entry.page
        driver = $entry.driver
        width  = if ($entry.ContainsKey('width')) { [int]$entry.width } else { $Width }
        height = if ($entry.ContainsKey('height')) { [int]$entry.height } else { $Height }
    })
}
if ($stateAll) {
    foreach ($stateId in $stateCatalog.Keys) {
        if ($selectedKeys.Contains($stateCatalog[$stateId].page)) {
            & $stateSelection $stateId
        }
    }
} else {
    foreach ($token in $stateTokens) {
        if ($token -eq 'all' -or $token -eq 'default') { continue }
        if (-not $stateCatalog.Contains($token)) {
            $validStates = ($stateCatalog.Keys -join ', ')
            throw "未知状态标识 '$token'；可选值：$validStates, default, all"
        }
        & $stateSelection $token
    }
}
if (-not $includeDefault -and $selectedNewStates.Count -eq 0) {
    throw '至少需要捕获默认页面或一个状态'
}
if ($selectedNewStates.Count -gt 0 -and -not $Seeded) {
    throw '状态截图（-State）需要 -Seeded 隔离夹具数据；仅拍默认整页请用 -State default 或省略 -Seeded 下的 -State'
}
if (($UpdateBaseline -or $CompareBaseline) -and -not $includeDefault) {
    throw 'CompareBaseline/UpdateBaseline 需要默认页面截图（不要只选择状态）'
}
if (($UpdateBaseline -or $CompareBaseline) -and ($ReplayImages -or -not [string]::IsNullOrWhiteSpace($ImageReplayDir))) {
    throw '真实图片回放仅用于人工目视核验，不能与 CompareBaseline/UpdateBaseline 同时使用'
}

if (-not (Get-Command nsh -ErrorAction SilentlyContinue)) {
    throw '未找到 nsh（预期位于 PATH）'
}

Add-Type -AssemblyName System.Drawing
if (-not ('GenshinGoImageDiff' -as [type])) {
    $loadedAssemblies = @{}
    [AppDomain]::CurrentDomain.GetAssemblies() | ForEach-Object {
        $assemblyName = $_.GetName().Name
        if ($_.Location -and -not $loadedAssemblies.ContainsKey($assemblyName)) {
            $loadedAssemblies[$assemblyName] = $_.Location
        }
    }
    $drawingReferences = @(
        'System.Drawing.Common',
        'System.Drawing.Primitives',
        'System.Private.Windows.GdiPlus',
        'System.Private.Windows.Core',
        'System.Runtime',
        'System.Runtime.InteropServices'
    ) | ForEach-Object { $loadedAssemblies[$_] } | Where-Object { $_ }
    Add-Type -ReferencedAssemblies $drawingReferences -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public sealed class GenshinGoImageDiffResult
{
    public int Width;
    public int Height;
    public long DiffPixels;
    public long ComparedPixels;
    public double DiffRatio;
    public int MinX = -1;
    public int MinY = -1;
    public int MaxX = -1;
    public int MaxY = -1;
}

public static class GenshinGoImageDiff
{
    public static GenshinGoImageDiffResult Compare(string candidatePath, string baselinePath, int channelTolerance, string maskSpec)
    {
        using (Bitmap candidate = new Bitmap(candidatePath))
        using (Bitmap baseline = new Bitmap(baselinePath))
        {
            if (candidate.Width != baseline.Width || candidate.Height != baseline.Height)
            {
                throw new InvalidOperationException(
                    "尺寸不一致：candidate " + candidate.Width + "x" + candidate.Height +
                    " vs baseline " + baseline.Width + "x" + baseline.Height);
            }
            int width = candidate.Width;
            int height = candidate.Height;
            Rectangle full = new Rectangle(0, 0, width, height);
            BitmapData dataA = candidate.LockBits(full, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            BitmapData dataB = baseline.LockBits(full, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try
            {
                int strideA = Math.Abs(dataA.Stride);
                int strideB = Math.Abs(dataB.Stride);
                byte[] bytesA = new byte[strideA * height];
                byte[] bytesB = new byte[strideB * height];
                Marshal.Copy(dataA.Scan0, bytesA, 0, bytesA.Length);
                Marshal.Copy(dataB.Scan0, bytesB, 0, bytesB.Length);

                bool[] masked = new bool[width * height];
                if (!string.IsNullOrWhiteSpace(maskSpec))
                {
                    foreach (string raw in maskSpec.Split(new[] { ';' }, StringSplitOptions.RemoveEmptyEntries))
                    {
                        string[] parts = raw.Split(',');
                        if (parts.Length != 4) { throw new InvalidOperationException("掩码格式应为 x,y,w,h：" + raw); }
                        int mx = int.Parse(parts[0].Trim());
                        int my = int.Parse(parts[1].Trim());
                        int mw = int.Parse(parts[2].Trim());
                        int mh = int.Parse(parts[3].Trim());
                        for (int y = Math.Max(0, my); y < Math.Min(height, my + mh); y++)
                        {
                            for (int x = Math.Max(0, mx); x < Math.Min(width, mx + mw); x++)
                            {
                                masked[y * width + x] = true;
                            }
                        }
                    }
                }

                GenshinGoImageDiffResult result = new GenshinGoImageDiffResult { Width = width, Height = height };
                long compared = 0;
                long differs = 0;
                for (int y = 0; y < height; y++)
                {
                    int rowA = y * strideA;
                    int rowB = y * strideB;
                    for (int x = 0; x < width; x++)
                    {
                        if (masked[y * width + x]) { continue; }
                        compared++;
                        int ia = rowA + x * 4;
                        int ib = rowB + x * 4;
                        int deltaB = Math.Abs(bytesA[ia] - bytesB[ib]);
                        int deltaG = Math.Abs(bytesA[ia + 1] - bytesB[ib + 1]);
                        int deltaR = Math.Abs(bytesA[ia + 2] - bytesB[ib + 2]);
                        if (deltaB > channelTolerance || deltaG > channelTolerance || deltaR > channelTolerance)
                        {
                            differs++;
                            if (result.MinX < 0 || x < result.MinX) { result.MinX = x; }
                            if (result.MinY < 0 || y < result.MinY) { result.MinY = y; }
                            if (x > result.MaxX) { result.MaxX = x; }
                            if (y > result.MaxY) { result.MaxY = y; }
                        }
                    }
                }
                result.ComparedPixels = compared;
                result.DiffPixels = differs;
                result.DiffRatio = compared > 0 ? (double)differs / compared : 0.0;
                return result;
            }
            finally
            {
                candidate.UnlockBits(dataA);
                baseline.UnlockBits(dataB);
            }
        }
    }
}
'@
}
if (-not ('GenshinGoImageLoopback' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Sockets;
using System.Text;
using System.Threading;

public sealed class GenshinGoImageLoopback : IDisposable
{
    private readonly TcpListener listener;
    private readonly Thread thread;
    private volatile bool running = true;
    private readonly byte[] png;
    private readonly string replayDir;
    private readonly bool allowDownload;
    private readonly HttpClient http;
    private readonly Dictionary<string, string> routes = new Dictionary<string, string>(StringComparer.Ordinal);

    public string BaseUrl { get; private set; }

    public GenshinGoImageLoopback(byte[] png, string replayDir, bool allowDownload)
    {
        this.png = png;
        this.replayDir = string.IsNullOrWhiteSpace(replayDir) ? null : replayDir;
        this.allowDownload = allowDownload && this.replayDir != null;
        if (this.allowDownload)
        {
            this.http = new HttpClient();
            this.http.Timeout = TimeSpan.FromSeconds(20);
            this.http.DefaultRequestHeaders.TryAddWithoutValidation("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Genshin-Go capture replay");
            this.http.DefaultRequestHeaders.TryAddWithoutValidation("Referer", "https://wiki.hoyolab.com/");
        }
        this.listener = new TcpListener(IPAddress.Loopback, 0);
        this.listener.Start();
        int port = ((IPEndPoint)this.listener.LocalEndpoint).Port;
        this.BaseUrl = "http://127.0.0.1:" + port;
        this.thread = new Thread(this.AcceptLoop);
        this.thread.IsBackground = true;
        this.thread.Start();
    }

    public void SetRoutes(string[] paths, string[] urls)
    {
        if (paths == null || urls == null) { return; }
        int count = Math.Min(paths.Length, urls.Length);
        for (int i = 0; i < count; i++)
        {
            if (!string.IsNullOrEmpty(paths[i]) && !string.IsNullOrEmpty(urls[i]))
            {
                routes[paths[i]] = urls[i];
            }
        }
    }

    private void AcceptLoop()
    {
        while (running)
        {
            TcpClient client;
            try { client = listener.AcceptTcpClient(); }
            catch { break; }
            ThreadPool.QueueUserWorkItem(delegate { Handle(client); });
        }
    }

    private static bool IsKnownImage(byte[] bytes)
    {
        if (bytes == null || bytes.Length < 12) { return false; }
        bool png = bytes[0] == 0x89 && bytes[1] == 0x50 && bytes[2] == 0x4e && bytes[3] == 0x47;
        bool jpeg = bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff;
        bool gif = bytes[0] == (byte)'G' && bytes[1] == (byte)'I' && bytes[2] == (byte)'F';
        bool webp = bytes[0] == (byte)'R' && bytes[1] == (byte)'I' && bytes[2] == (byte)'F' && bytes[3] == (byte)'F'
            && bytes[8] == (byte)'W' && bytes[9] == (byte)'E' && bytes[10] == (byte)'B' && bytes[11] == (byte)'P';
        return png || jpeg || gif || webp;
    }

    private static string ContentTypeFor(byte[] bytes)
    {
        if (bytes == null || bytes.Length < 12) { return "image/png"; }
        if (bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff) { return "image/jpeg"; }
        if (bytes[0] == (byte)'G' && bytes[1] == (byte)'I' && bytes[2] == (byte)'F') { return "image/gif"; }
        if (bytes[0] == (byte)'R' && bytes[1] == (byte)'I' && bytes[2] == (byte)'F' && bytes[3] == (byte)'F'
            && bytes[8] == (byte)'W' && bytes[9] == (byte)'E' && bytes[10] == (byte)'B' && bytes[11] == (byte)'P')
        {
            return "image/webp";
        }
        return "image/png";
    }

    private string LocalPath(string decodedPath)
    {
        if (string.IsNullOrEmpty(replayDir) || string.IsNullOrEmpty(decodedPath)) { return null; }
        try
        {
            string relative = decodedPath.TrimStart('/').Replace('/', Path.DirectorySeparatorChar);
            string root = Path.GetFullPath(replayDir);
            string prefix = root.EndsWith(Path.DirectorySeparatorChar.ToString()) ? root : root + Path.DirectorySeparatorChar;
            string full = Path.GetFullPath(Path.Combine(root, relative));
            if (!full.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) { return null; }
            return full;
        }
        catch
        {
            return null;
        }
    }

    private string ResolveOfficialUrl(string rawPath, string decodedPath)
    {
        string mapped;
        if (routes.TryGetValue(decodedPath, out mapped)) { return mapped; }
        if (routes.TryGetValue(rawPath, out mapped)) { return mapped; }
        if (rawPath.StartsWith("/game_record/genshin/", StringComparison.Ordinal))
        {
            return "https://upload-os-bbs.mihoyo.com" + rawPath;
        }
        if (rawPath.StartsWith("/hoyowiki/picture/", StringComparison.Ordinal))
        {
            return "https://bbs.hoyolab.com" + rawPath;
        }
        if (rawPath.StartsWith("/hoyolab-wiki/", StringComparison.Ordinal))
        {
            return "https://upload-static.hoyoverse.com" + rawPath;
        }
        if (rawPath.StartsWith("/character_icon/", StringComparison.Ordinal)
            || rawPath.StartsWith("/equip/", StringComparison.Ordinal)
            || rawPath.StartsWith("/monster_icon/", StringComparison.Ordinal)
            || rawPath.StartsWith("/achievement_icon/", StringComparison.Ordinal))
        {
            return "https://upload-os-bbs.mihoyo.com/game_record/genshin" + rawPath;
        }
        return null;
    }

    private byte[] LoadReplayImage(string rawPath, string decodedPath)
    {
        string local = LocalPath(decodedPath);
        if (local == null) { return null; }
        try
        {
            if (File.Exists(local))
            {
                byte[] existing = File.ReadAllBytes(local);
                if (existing.Length > 0) { return existing; }
            }
        }
        catch
        {
        }
        if (!allowDownload || http == null) { return null; }
        string url = ResolveOfficialUrl(rawPath, decodedPath);
        if (string.IsNullOrEmpty(url)) { return null; }
        try
        {
            using (HttpResponseMessage response = http.GetAsync(url).GetAwaiter().GetResult())
            {
                if (!response.IsSuccessStatusCode) { return null; }
                byte[] bytes = response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();
                if (!IsKnownImage(bytes)) { return null; }
                string directory = Path.GetDirectoryName(local);
                if (!string.IsNullOrEmpty(directory)) { Directory.CreateDirectory(directory); }
                File.WriteAllBytes(local, bytes);
                return bytes;
            }
        }
        catch
        {
            return null;
        }
    }

    private void Handle(TcpClient client)
    {
        try
        {
            client.ReceiveTimeout = 5000;
            using (NetworkStream stream = client.GetStream())
            {
                byte[] buffer = new byte[4096];
                MemoryStream request = new MemoryStream();
                while (request.Length < 8192)
                {
                    int read = stream.Read(buffer, 0, buffer.Length);
                    if (read <= 0) { break; }
                    request.Write(buffer, 0, read);
                    string partial = Encoding.ASCII.GetString(request.ToArray());
                    if (partial.Contains("\r\n\r\n")) { break; }
                }
                string head = Encoding.ASCII.GetString(request.ToArray());
                string[] lines = head.Split(new string[] { "\r\n" }, StringSplitOptions.None);
                if (lines.Length == 0) { return; }
                string[] first = lines[0].Split(' ');
                if (first.Length < 2) { return; }
                string rawPath = first[1].Split('?')[0];
                string decodedPath = rawPath;
                try { decodedPath = Uri.UnescapeDataString(rawPath); } catch { }
                string lower = decodedPath.ToLowerInvariant();
                bool isImage = lower.EndsWith(".png") || lower.EndsWith(".jpg") || lower.EndsWith(".jpeg") || lower.EndsWith(".webp") || lower.EndsWith(".gif");
                int status = isImage ? 200 : 404;
                string reason = isImage ? "OK" : "Not Found";
                byte[] body = new byte[0];
                string contentType = "image/png";
                if (isImage)
                {
                    byte[] replay = LoadReplayImage(rawPath, decodedPath);
                    if (replay != null && replay.Length > 0)
                    {
                        body = replay;
                        contentType = ContentTypeFor(body);
                    }
                    else
                    {
                        body = png;
                    }
                }
                string header = "HTTP/1.1 " + status + " " + reason + "\r\nContent-Type: " + contentType + "\r\nContent-Length: " + body.Length + "\r\nConnection: close\r\n\r\n";
                byte[] headerBytes = Encoding.ASCII.GetBytes(header);
                stream.Write(headerBytes, 0, headerBytes.Length);
                if (body.Length > 0) { stream.Write(body, 0, body.Length); }
                stream.Flush();
            }
        }
        catch
        {
        }
        finally
        {
            client.Close();
        }
    }

    public void Dispose()
    {
        running = false;
        try { listener.Stop(); } catch { }
        try { thread.Join(1000); } catch { }
        try { if (http != null) { http.Dispose(); } } catch { }
    }
}
'@
}

$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$tempRoot = [IO.Path]::TrimEndingDirectorySeparator((Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName)
$pluginCatalog = Join-Path $repoRoot 'tests' 'data' 'plugin-catalog.json'
$gameData = Join-Path $repoRoot 'assets' 'game-data-v2.json'
$encyclopedia = Join-Path $repoRoot 'assets' 'encyclopedia-v3.json'
$captureFixture = Join-Path $repoRoot 'crates' 'core' 'src' 'capture' 'testdata' 'login_handshake.json'

foreach ($required in @($pluginCatalog, $gameData, $encyclopedia, $captureFixture)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        throw "缺少离线夹具文件：$required"
    }
}

$resolvedReplayDir = ''
if ($ReplayImages -or -not [string]::IsNullOrWhiteSpace($ImageReplayDir)) {
    $resolvedReplayDir = if (-not [string]::IsNullOrWhiteSpace($ImageReplayDir)) {
        if ([IO.Path]::IsPathRooted($ImageReplayDir)) {
            [IO.Path]::GetFullPath($ImageReplayDir)
        } else {
            [IO.Path]::GetFullPath((Join-Path $repoRoot $ImageReplayDir))
        }
    } else {
        Join-Path $tempRoot 'genshin-go-image-replay'
    }
    if ($ReplayImages) {
        New-Item -ItemType Directory -Path $resolvedReplayDir -Force | Out-Null
    } elseif (-not (Test-Path -LiteralPath $resolvedReplayDir -PathType Container)) {
        throw "ImageReplayDir 不存在：$resolvedReplayDir"
    }
}

$fixtureIconBitmap = [System.Drawing.Bitmap]::new(64, 64)
try {
    $fixtureGraphics = [System.Drawing.Graphics]::FromImage($fixtureIconBitmap)
    try {
        $fixtureGraphics.Clear([System.Drawing.Color]::FromArgb(52, 108, 168))
        $fixtureBrush = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(244, 196, 86))
        try {
            $fixtureGraphics.FillRectangle($fixtureBrush, 12, 12, 40, 40)
        } finally {
            $fixtureBrush.Dispose()
        }
    } finally {
        $fixtureGraphics.Dispose()
    }
    $fixtureStream = [System.IO.MemoryStream]::new()
    try {
        $fixtureIconBitmap.Save($fixtureStream, [System.Drawing.Imaging.ImageFormat]::Png)
        $fixtureImageBytes = $fixtureStream.ToArray()
    } finally {
        $fixtureStream.Dispose()
    }
} finally {
    $fixtureIconBitmap.Dispose()
}
$imageServer = [GenshinGoImageLoopback]::new($fixtureImageBytes, $resolvedReplayDir, $ReplayImages.IsPresent)
if ($ReplayImages) {
    $officialOverrides = Join-Path $repoRoot 'assets' 'official-icon-overrides.json'
    if (-not (Test-Path -LiteralPath $officialOverrides -PathType Leaf)) {
        throw "缺少官方图标映射文件：$officialOverrides"
    }
    $overrideDocument = Get-Content -LiteralPath $officialOverrides -Raw -Encoding UTF8 | ConvertFrom-Json
    $routePaths = [Collections.Generic.List[string]]::new()
    $routeUrls = [Collections.Generic.List[string]]::new()
    $routeSeen = @{}
    foreach ($section in $overrideDocument.PSObject.Properties) {
        if ($section.Value -isnot [pscustomobject]) { continue }
        foreach ($mapping in $section.Value.PSObject.Properties) {
            $url = $mapping.Value
            if ($url -isnot [string] -or $url -notmatch '^https://') { continue }
            $parsed = $null
            if (-not [Uri]::TryCreate($url, [UriKind]::Absolute, [ref]$parsed)) { continue }
            $decodedPath = [Uri]::UnescapeDataString($parsed.AbsolutePath)
            if (-not $routeSeen.ContainsKey($decodedPath)) {
                $routeSeen[$decodedPath] = $true
                $routePaths.Add($decodedPath)
                $routeUrls.Add($url)
            }
        }
    }
    $imageServer.SetRoutes($routePaths.ToArray(), $routeUrls.ToArray())
}

$resolvedOutRoot = if ([IO.Path]::IsPathRooted($OutDir)) {
    [IO.Path]::GetFullPath($OutDir)
} else {
    [IO.Path]::GetFullPath((Join-Path $repoRoot $OutDir))
}
$resolvedBaselineRoot = if ([IO.Path]::IsPathRooted($BaselineRoot)) {
    [IO.Path]::GetFullPath($BaselineRoot)
} else {
    [IO.Path]::GetFullPath((Join-Path $repoRoot $BaselineRoot))
}

$targets = [Collections.Generic.List[hashtable]]::new()
$generatedShots = [Collections.Generic.List[hashtable]]::new()
$relativePageDirs = @{}
foreach ($key in $selectedKeys) {
    $pageDir = Join-Path $resolvedOutRoot $key
    New-Item -ItemType Directory -Path $pageDir -Force | Out-Null
    $relDir = [IO.Path]::GetRelativePath($repoRoot, $pageDir).Replace('\', '/')
    $relativePageDirs[$key] = $relDir
    if ($includeDefault) {
        $targets.Add(@{
            key = $key
            nav = "id:$($pageCatalog[$key])"
            dir = $relDir
            maxWidth = $pageMaxWidth[$key]
        })
        foreach ($variant in @('light', 'dark')) {
            $generatedShots.Add(@{
                id       = $key
                page     = $key
                variant  = $variant
                path     = (Join-Path $pageDir "$key-$variant.png")
                width    = $Width
                height   = $Height
                baseline = $true
            })
        }
    }
}
foreach ($stateEntry in $selectedNewStates) {
    $pageDir = Join-Path $resolvedOutRoot $stateEntry.page
    foreach ($variant in @('light', 'dark')) {
        $generatedShots.Add(@{
            id       = $stateEntry.id
            page     = $stateEntry.page
            variant  = $variant
            path     = (Join-Path $pageDir "$($stateEntry.id)-$variant.png")
            width    = $stateEntry.width
            height   = $stateEntry.height
            baseline = $false
        })
    }
}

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
$previousAppUpdateAutoCheck = $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK
$previousFixedSignInDay = $env:GENSHIN_GO_FIXED_SIGN_IN_DAY
$previousFixedClock = $env:GENSHIN_GO_FIXED_CLOCK
$previousFixedUtcOffset = $env:GENSHIN_GO_FIXED_UTC_OFFSET

$runId = [guid]::NewGuid().ToString('N').Substring(0, 8)
$tempTestName = "_capture_ui_$runId.test.tsx"
$tempTestPath = Join-Path $repoRoot $tempTestName
$targetsJson = ConvertTo-Json -InputObject @($targets) -Compress
$seededJs = if ($Seeded) { 'true' } else { 'false' }
$includeLegacyJs = if ($includeLegacyStates) { 'true' } else { 'false' }

$tsx = @"
import { open, test } from "nsh/test";

test("capture ui wide dual-theme screenshots", async () => {
  // Open the production TSX application entry (nsh.json has no Rust root, so
  // "." is App.tsx): the native BridgeHost performs the Ready handshake before
  // AppShell mounts, and the viewport resizes that visible window for screenshots.
  const app = await open(".", { width: $Width, height: $Height, colorScheme: "light", clock: { time: new Date(2026, 11, 29, 12, 34, 56).getTime() } });
  const targets: Array<{ key: string; nav: string; dir: string; maxWidth: number }> = $targetsJson;
  const seeded = $seededJs;
  const legacyStates = $includeLegacyJs;
  for (const target of targets) {
    await app.setViewport($Width, $Height);
    await app.setColorScheme("light");
    await app.press(target.nav);
    await app.wait(120);

    const shell = app.layout("id:launcher-page-shell");
    const title = app.layout("id:launcher-page-title");
    const sidebar = app.layout("id:launcher-sidebar");
    if (!shell || !title) {
      throw new Error(target.key + ": review viewport shell or title layout missing");
    }
    const padding = title.x - shell.x;
    if (Math.abs(padding - 28) > 1.5) {
      throw new Error(target.key + ": desktop shell padding should be 28px, got " + padding + " (shell=" + JSON.stringify(shell) + ", title=" + JSON.stringify(title) + ")");
    }
    if (shell.width > target.maxWidth + 0.5) {
      throw new Error(target.key + ": shell width " + shell.width + " exceeds its content ceiling " + target.maxWidth);
    }
    if (sidebar && shell.x < sidebar.x + sidebar.width - 0.5) {
      throw new Error(target.key + ": page shell overlaps the sidebar: shell=" + JSON.stringify(shell) + ", sidebar=" + JSON.stringify(sidebar));
    }
    if (shell.x + shell.width > $Width + 0.5) {
      throw new Error(target.key + ": page shell overflows the window: " + JSON.stringify(shell));
    }
    if (seeded && target.key === "home") {
      const launch = app.layout("id:home-launch-bar");
      const daily = app.layout("id:home-daily-note-card");
      const signin = app.layout("id:home-signin-card");
      const playtime = app.layout("id:home-playtime-card");
      const space = app.layout("id:home-current-space-card");
      const preset = app.layout("id:home-preset-card");
      if (!launch || !daily || !signin || !playtime || !space || !preset) {
        throw new Error("home: launch bar or daily note / sign-in / three-column band layout missing");
      }
      if (app.shows("id:launcher-home-landscape") || app.shows("id:launcher-home-hero")) {
        throw new Error("home: legacy banner image hero must be removed");
      }
      if (!app.shows("id:home-note-lixing")) {
        throw new Error("home: permanent lixing row must stay visible");
      }
      if (launch.y + launch.height > daily.y + 0.5) {
        throw new Error("home: launch bar must sit above the 60:40 daily focus row: launch=" + JSON.stringify(launch) + ", daily=" + JSON.stringify(daily));
      }
      if (Math.abs(daily.y - signin.y) > 1.5 || signin.x < daily.x + daily.width - 0.5) {
        throw new Error("home: daily note and daily sign-in must share the 60:40 main row: " + JSON.stringify([daily, signin]));
      }
      const ratio = daily.width / (daily.width + signin.width);
      if (Math.abs(ratio - 0.6) > 0.03) {
        throw new Error("home: daily note to daily sign-in width ratio should be 60:40, got " + ratio.toFixed(3));
      }
      if (Math.abs(playtime.y - space.y) > 1.5 || Math.abs(space.y - preset.y) > 1.5 || space.x < playtime.x + playtime.width - 0.5 || preset.x < space.x + space.width - 0.5) {
        throw new Error("home: bottom band must keep three ordered columns: " + JSON.stringify([playtime, space, preset]));
      }
      if (playtime.y < Math.max(daily.y + daily.height, signin.y + signin.height) - 0.5) {
        throw new Error("home: bottom three-column band must follow the main row: " + JSON.stringify([daily, signin, playtime]));
      }
      if (Math.abs(playtime.height - space.height) > 1.5 || Math.abs(space.height - preset.height) > 1.5) {
        throw new Error("home: bottom three-column cards must stay equal height: " + JSON.stringify([playtime, space, preset]));
      }
    }
    if (seeded && target.key === "wishes") {
      const character = app.layout("id:wish-pool-character");
      const weapon = app.layout("id:wish-pool-weapon");
      const chronicled = app.layout("id:wish-pool-chronicled");
      const standard = app.layout("id:wish-pool-standard");
      if (!character || !weapon || !chronicled || !standard) {
        throw new Error("wishes: pool cards layout missing");
      }
      const cards = [character, weapon, chronicled, standard];
      const ys = cards.map((card) => card.y);
      const bottoms = cards.map((card) => card.y + card.height);
      if (Math.max(...ys) - Math.min(...ys) > 0.5 || weapon.x < character.x + character.width - 0.5 || chronicled.x < weapon.x + weapon.width - 0.5 || standard.x < chronicled.x + chronicled.width - 0.5 || Math.max(...bottoms) - Math.min(...bottoms) > 1) {
        throw new Error("wishes: wide desktop must keep four equal-height ordered pool cards: " + JSON.stringify(cards));
      }
    }
    if (seeded && target.key === "encyclopedia") {
      const card = app.layout("id:encyclopedia-card-characters-qiqi");
      if (!card || card.width < 280) {
        throw new Error("encyclopedia: wide desktop master grid should keep three columns: card=" + JSON.stringify(card));
      }
    }
    if (seeded && target.key === "achievements") {
      if (!app.shows("id:achievement-collection-sidebar") || app.shows("id:achievement-collection-switch")) {
        throw new Error("achievements: wide desktop must keep the collection sidebar and hide the narrow selector");
      }
      // Wait for the async achievement icons to resolve before capturing so
      // the golden baseline never races placeholder vs loaded image frames.
      await app.waitFor("id:achievement-collection-0-icon-image", { timeout: 15000 });
      await app.waitFor("id:achievement-collection-74-icon-image", { timeout: 15000 });
      await app.waitFor("id:achievement-kpi-earned-value-icon-image", { timeout: 15000 });
      await app.waitFor("id:achievement-row-reward-icon-80001-image", { timeout: 15000 });
      for (let collectionId = 0; collectionId < 160; collectionId += 1) {
        if (app.shows("id:achievement-collection-" + collectionId + "-icon-placeholder")) {
          await app.waitFor("id:achievement-collection-" + collectionId + "-icon-image", { timeout: 15000 });
        }
      }
    }
    if (seeded && target.key === "profile") {
      // 资料库跨页深链回归会停留在角色详情；单独截 profile 时先退回名册。
      if (app.shows("id:profile-character-detail-back")) {
        await app.press("id:profile-character-detail-back");
        await app.waitFor("id:profile-character-detail", { state: "gone" });
      }
      await app.waitFor("id:roster-character-icon-KamisatoAyaka-Cryo-image", { timeout: 15000 });
      if (app.shows("id:roster-character-icon-KamisatoAyaka-Cryo-placeholder")) {
        throw new Error("profile: real character icon stayed on a placeholder");
      }
    }

    await app.wait(40);
    await app.screenshot(target.dir + "/" + target.key + "-light.png");

    await app.setColorScheme("dark");
    await app.wait(120);
    await app.screenshot(target.dir + "/" + target.key + "-dark.png");

    if (legacyStates && seeded && target.key === "encyclopedia") {
      await app.setColorScheme("light");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-characters-light.png");

      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-characters-dark.png");

      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-tab-weapons");
      await app.waitFor("id:encyclopedia-card-weapons-tomeoftheeternalflow");
      await app.waitFor("id:encyclopedia-detail-weapons-tomeoftheeternalflow");
      await app.press("id:encyclopedia-weapon-appearance-ascension");
      await app.waitFor("id:encyclopedia-hero-weapon-ascension");
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-weapons-ascension-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-weapons-ascension-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-weapon-appearance-initial");
      await app.waitFor("id:encyclopedia-hero-weapon-initial");

      await app.press("id:encyclopedia-tab-artifacts");
      await app.waitFor("id:encyclopedia-filter-set");
      await app.press("id:encyclopedia-filter-set");
      await app.waitFor("id:encyclopedia-set-popover");
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-set-popover-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-set-popover-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-set-option-blizzardstrayer");
      await app.waitFor("id:encyclopedia-detail-artifact-sets-blizzardstrayer");
      await app.waitFor("id:encyclopedia-set-popover", { state: "gone" });
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-artifacts-detail-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-artifacts-detail-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-view-table");
      await app.waitFor("id:encyclopedia-table");
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-artifacts-table-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-artifacts-table-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-view-grid");
      await app.waitFor("id:encyclopedia-list");
      await app.press("id:encyclopedia-filter-clear");
      await app.waitFor("id:encyclopedia-filter-clear", { state: "gone" });

      await app.press("id:encyclopedia-tab-materials");
      await app.waitFor("id:encyclopedia-filter-purpose");
      await app.press("id:encyclopedia-filter-purpose");
      await app.waitFor("id:encyclopedia-filter-purpose-menu");
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-materials-purpose-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-materials-purpose-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.keyboard.press("escape");
      await app.waitFor("id:encyclopedia-filter-purpose-menu", { state: "gone" });

      await app.press("id:encyclopedia-tab-characters");
      await app.type("encyclopedia-search", "芙宁娜");
      await app.waitFor("id:encyclopedia-result-characters-furina");
      await app.press("id:encyclopedia-result-characters-furina");
      await app.waitFor("id:encyclopedia-detail-characters-furina");
      await app.waitFor("id:encyclopedia-detail-owned");
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-owned-furina-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-owned-furina-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.clear("encyclopedia-search");
      await app.waitFor("id:encyclopedia-card-characters-qiqi");
      await app.press("id:encyclopedia-only-owned");
      await app.waitFor("id:encyclopedia-card-characters-furina");
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-owned-filter-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-owned-filter-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-only-owned");
      await app.waitFor("id:encyclopedia-card-characters-qiqi");

      await app.type("encyclopedia-search", "旅行者");
      await app.waitFor("id:encyclopedia-result-characters-aether");
      await app.press("id:encyclopedia-result-characters-aether");
      await app.waitFor("id:encyclopedia-detail-characters-aether");
      await app.press("id:encyclopedia-character-tab-constellations");
      await app.waitFor("id:encyclopedia-constellation-1");
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-traveler-constellations-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-traveler-constellations-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-detail-expand");
      await app.waitFor("id:encyclopedia-master", { state: "gone" });
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-expanded-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-expanded-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-detail-expand");
      await app.waitFor("id:encyclopedia-master");
      await app.clear("encyclopedia-search");

      await app.press("id:encyclopedia-source-trigger");
      await app.waitFor("id:encyclopedia-source-popover");
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-source-popover-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-source-popover-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-reset-cache");
      await app.waitFor("id:encyclopedia-reset-dialog");
      await app.wait(180);
      await app.screenshot(target.dir + "/encyclopedia-reset-dialog-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-reset-dialog-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-reset-dialog-cancel");
      await app.waitFor("id:encyclopedia-reset-dialog", { state: "gone" });
      await app.waitFor("id:encyclopedia-source-popover", { state: "gone" });

      await app.press("id:encyclopedia-tab-achievements");
      await app.waitFor("id:encyclopedia-only-completed");
      await app.press("id:encyclopedia-only-completed");
      await app.wait(300);
      await app.screenshot(target.dir + "/encyclopedia-achievements-completed-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-achievements-completed-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-only-completed");

      // No-match search EmptyState and the cross-page deep-link return bar.
      await app.press("id:encyclopedia-tab-characters");
      await app.waitFor("id:encyclopedia-filter-bar");
      await app.type("encyclopedia-search", "不存在的资料zzz");
      await app.waitFor("id:encyclopedia-search-empty");
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-search-empty-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-search-empty-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:encyclopedia-search-empty-clear");
      await app.waitFor("id:encyclopedia-search-results", { state: "gone" });

      await app.press("id:nav-profile");
      await app.waitFor("id:profile-tab-roster");
      await app.press("id:profile-tab-roster");
      await app.scroll("id:launcher-profile-scroll", -2000);
      await app.wait(160);
      if (app.shows("id:profile-character-detail-back")) {
        await app.press("id:profile-character-detail-back");
        await app.waitFor("id:profile-character-detail", { state: "gone" });
      }
      await app.waitFor("id:roster-character-open-KamisatoAyaka-Cryo");
      await app.press("id:roster-character-open-KamisatoAyaka-Cryo");
      await app.waitFor("id:profile-character-detail");
      await app.waitFor("id:profile-character-detail-library-link");
      await app.press("id:profile-character-detail-library-link");
      await app.waitFor("id:encyclopedia-detail-characters-kamisatoayaka");
      await app.waitFor("id:encyclopedia-detail-crumb-origin");
      await app.wait(160);
      await app.screenshot(target.dir + "/encyclopedia-deeplink-origin-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/encyclopedia-deeplink-origin-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
    }

    if (legacyStates && seeded && target.key === "profile") {
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:roster-character-open-KamisatoAyaka-Cryo");
      await app.waitFor("id:profile-character-detail");
      await app.waitFor("id:profile-character-detail-gacha-image", { timeout: 15000 });
      await app.waitFor("id:profile-character-detail-weapon-icon-image", { timeout: 15000 });
      if (app.shows("id:profile-character-detail-gacha-placeholder")) {
        throw new Error("profile: character portrait stayed on a placeholder");
      }
      await app.wait(180);
      await app.screenshot(target.dir + "/profile-detail-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/profile-detail-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:profile-character-detail-back");
      await app.waitFor("id:roster-list");

      await app.press("id:profile-tab-growth");
      await app.waitFor("id:profile-growth-panel");
      await app.waitFor("id:growth-plan-growth-10000032");
      await app.wait(180);
      await app.screenshot(target.dir + "/profile-growth-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/profile-growth-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:growth-plan-growth-10000032-material-104114-trigger");
      await app.waitFor("id:growth-craft-popover");
      await app.wait(180);
      await app.screenshot(target.dir + "/profile-growth-craft-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/profile-growth-craft-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.keyboard.press("escape");
      await app.waitFor("id:growth-craft-popover", { state: "gone" });
      await app.press("id:growth-plan-growth-10000032-open");
      await app.waitFor("id:profile-growth-editor");
      await app.wait(180);
      await app.screenshot(target.dir + "/profile-growth-editor-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/profile-growth-editor-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);

      await app.press("id:profile-tab-planner");
      await app.waitFor("id:profile-planner-panel");
      await app.waitFor("id:preset-selected-wear");
      await app.wait(160);
      await app.screenshot(target.dir + "/profile-planner-wear-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/profile-planner-wear-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:planner-section-optimize");
      await app.waitFor("id:planner-optimize-section");
      await app.wait(160);
      await app.screenshot(target.dir + "/profile-planner-targets-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/profile-planner-targets-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:planner-compute");
      await app.waitFor("id:planner-result");
      await app.wait(160);
      await app.screenshot(target.dir + "/profile-planner-optimize-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/profile-planner-optimize-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:planner-section-resource");
      await app.waitFor("id:planner-resource-toolbar");
      await app.waitFor("id:planner-resource-baseline");
      await app.wait(160);
      await app.screenshot(target.dir + "/profile-planner-resource-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/profile-planner-resource-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:planner-resource-farm-title");
      await app.waitFor("id:planner-resource-farm-content");
      await app.press("id:planner-resource-farm-start");
      await app.waitFor("id:planner-resource-farm-result");
      await app.wait(160);
      await app.scroll("id:launcher-profile-scroll", 420);
      await app.wait(160);
      await app.screenshot(target.dir + "/profile-planner-farm-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/profile-planner-farm-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
    }

    if (legacyStates && seeded && target.key === "inventory") {
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:inventory-category-artifacts");
      await app.waitFor("id:inventory-list");
      await app.wait(160);
      await app.screenshot(target.dir + "/inventory-artifacts-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/inventory-artifacts-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:inventory-artifact-view-triage");
      await app.waitFor("id:inventory-triage-list");
      await app.wait(160);
      await app.screenshot(target.dir + "/inventory-triage-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/inventory-triage-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:inventory-artifact-view-filters");
      await app.waitFor("id:inventory-filter-list");
      await app.wait(160);
      await app.screenshot(target.dir + "/inventory-filters-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/inventory-filters-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:inventory-artifact-view-enhance");
      await app.waitFor("id:inventory-enhance-list");
      await app.wait(160);
      await app.screenshot(target.dir + "/inventory-enhance-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/inventory-enhance-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:inventory-category-artifacts");
      await app.press("id:inventory-artifact-view-all");
      await app.waitFor("id:inventory-list");
      await app.press("id:inventory-set-filter");
      await app.waitFor("id:inventory-set-popover");
      await app.wait(160);
      await app.screenshot(target.dir + "/inventory-set-popover-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/inventory-set-popover-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.keyboard.press("escape");
      await app.waitFor("id:inventory-set-popover", { state: "gone" });
      await app.press("id:inventory-view-table");
      await app.waitFor("id:inventory-table");
      await app.wait(160);
      await app.screenshot(target.dir + "/inventory-table-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/inventory-table-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:inventory-view-grid");
      await app.waitFor("id:inventory-list");
      await app.press("id:inventory-export-snapshot");
      await app.waitFor("id:inventory-export-dialog");
      await app.wait(200);
      await app.screenshot(target.dir + "/inventory-export-dialog-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/inventory-export-dialog-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.keyboard.press("escape");
      await app.waitFor("id:inventory-export-dialog", { state: "gone" });
      await app.press("id:inventory-category-compare");
      await app.waitFor("id:inventory-compare-mora");
      await app.wait(160);
      await app.screenshot(target.dir + "/inventory-compare-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/inventory-compare-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
    }

    if (legacyStates && seeded && target.key === "plugins") {
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:plugin-row-GenshinGoAgent");
      await app.waitFor("id:plugin-proxy-panel");
      await app.wait(160);
      await app.screenshot(target.dir + "/plugins-proxy-info-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/plugins-proxy-info-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);

      await app.press("id:plugin-row-AlphaTool");
      await app.press("id:plugin-inspector-tab-log");
      await app.waitFor("id:plugin-load-log");
      await app.wait(160);
      await app.screenshot(target.dir + "/plugins-load-log-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/plugins-load-log-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);

      // Load the preset catalog so update comparison marks the newer entry.
      await app.press("id:plugins-get");
      await app.waitFor("id:plugins-asset-0");
      await app.press("id:plugins-get-close");
      await app.waitFor("id:plugins-get-dialog", { state: "gone" });

      await app.press("id:plugins-filter-attention");
      await app.wait(160);
      await app.press("id:plugin-inspector-tab-config");
      await app.waitFor("id:plugin-settings-panel-FufuUnlockerIsland");
      await app.wait(160);
      await app.screenshot(target.dir + "/plugins-filter-attention-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/plugins-filter-attention-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);

      await app.press("id:plugins-filter-disabled");
      await app.waitFor("id:plugins-filter-empty");
      await app.wait(160);
      await app.screenshot(target.dir + "/plugins-filter-empty-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/plugins-filter-empty-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);

      await app.press("id:plugins-filter-reset");
      await app.waitFor("id:plugin-row-GenshinGoAgent");
      await app.press("id:plugins-get");
      await app.waitFor("id:plugins-asset-0");
      await app.wait(160);
      await app.screenshot(target.dir + "/plugins-acquire-catalog-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/plugins-acquire-catalog-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);

      await app.press("id:plugins-get-tab-url");
      await app.type("plugins-url-input", "https://example.com/plugin.zip");
      await app.press("id:plugins-url-install");
      await app.waitFor("id:plugins-url-confirm-dialog");
      await app.wait(160);
      await app.screenshot(target.dir + "/plugins-acquire-url-confirm-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/plugins-acquire-url-confirm-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:plugins-url-confirm-cancel");
      await app.waitFor("id:plugins-url-confirm-dialog", { state: "gone" });
      await app.press("id:plugins-get-close");
      await app.waitFor("id:plugins-get-dialog", { state: "gone" });

      await app.press("id:plugin-row-GenshinGoAgent");
      await app.press("id:plugin-toggle-GenshinGoAgent");
      await app.waitFor("id:plugins-disable-agent-dialog");
      await app.wait(160);
      await app.screenshot(target.dir + "/plugins-disable-agent-confirm-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/plugins-disable-agent-confirm-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:plugins-disable-agent-cancel");
      await app.waitFor("id:plugins-disable-agent-dialog", { state: "gone" });

      await app.press("id:plugin-row-AlphaTool");
      await app.press("id:plugin-delete-AlphaTool");
      await app.waitFor("id:plugins-delete-dialog");
      await app.wait(160);
      await app.screenshot(target.dir + "/plugins-delete-confirm-light.png");
      await app.setColorScheme("dark");
      await app.wait(120);
      await app.screenshot(target.dir + "/plugins-delete-confirm-dark.png");
      await app.setColorScheme("light");
      await app.wait(120);
      await app.press("id:plugins-delete-cancel");
      await app.waitFor("id:plugins-delete-dialog", { state: "gone" });
    }
  }
}, 300000);
"@

$rootStates = @($selectedNewStates | Where-Object { $_.driver -eq 'root' })
$fixtureStates = @($selectedNewStates | Where-Object { $_.driver -eq 'fixture' })
$rootStateTestName = "_capture_ui_states_$runId.test.tsx"
$rootStateTestPath = Join-Path $repoRoot $rootStateTestName
$rootStateTestContent = ''
if ($rootStates.Count -gt 0) {
    $rootLines = [Collections.Generic.List[string]]::new()
    $rootLines.Add('import { open, test } from "nsh/test";')
    $rootLines.Add('import { CAPTURE_FIXED_TIME, runRootState } from "./tests/.fixture/capture-states";')
    $rootLines.Add('')
    foreach ($stateEntry in $rootStates) {
        $statePage = [string]$stateEntry.page
        if (-not $relativePageDirs.ContainsKey($statePage)) {
            throw "状态 $($stateEntry.id) 缺少输出目录映射：$statePage"
        }
        $stateDir = [string]$relativePageDirs[$statePage]
        $rootLines.Add(@"
test("capture root state $($stateEntry.id)", async () => {
  const app = await open(".", { width: $($stateEntry.width), height: $($stateEntry.height), colorScheme: "light", clock: { time: CAPTURE_FIXED_TIME } });
  await app.setViewport($($stateEntry.width), $($stateEntry.height));
  await runRootState(app, "$($stateEntry.id)", "$stateDir", "$($stateEntry.id)");
}, 180000);
"@)
    }
    $rootStateTestContent = ($rootLines -join "`r`n")
}

$fixtureDir = Join-Path $repoRoot 'tests' '.fixture'
$fixtureStateTestName = "_capture_fixture_states_$runId.test.tsx"
$fixtureStateTestPath = Join-Path $fixtureDir $fixtureStateTestName
$fixtureStateTestContent = ''
if ($fixtureStates.Count -gt 0) {
    $fixtureLines = [Collections.Generic.List[string]]::new()
    $fixtureLines.Add('import { open, test } from "nsh/test";')
    $fixtureLines.Add('import { CAPTURE_FIXED_TIME, runFixtureState } from "./capture-states";')
    $fixtureLines.Add('')
    foreach ($stateEntry in $fixtureStates) {
        $statePage = [string]$stateEntry.page
        if (-not $relativePageDirs.ContainsKey($statePage)) {
            throw "状态 $($stateEntry.id) 缺少输出目录映射：$statePage"
        }
        $stateDir = [IO.Path]::GetRelativePath($fixtureDir, (Join-Path $resolvedOutRoot $statePage)).Replace('\', '/')
        $fixtureLines.Add(@"
test("capture fixture state $($stateEntry.id)", async () => {
  const app = await open("./CaptureFixtureApp.tsx", { width: $($stateEntry.width), height: $($stateEntry.height), colorScheme: "light", clock: { time: CAPTURE_FIXED_TIME } });
  await app.setViewport($($stateEntry.width), $($stateEntry.height));
  await runFixtureState(app, "$($stateEntry.id)", "$stateDir", "$($stateEntry.id)");
}, 180000);
"@)
    }
    $fixtureStateTestContent = ($fixtureLines -join "`r`n")
}

Push-Location $repoRoot
try {
    $utf8NoBom = [Text.UTF8Encoding]::new($false)
    if ($targets.Count -gt 0) {
        [IO.File]::WriteAllText($tempTestPath, $tsx, $utf8NoBom)
    }
    if ($rootStateTestContent) {
        [IO.File]::WriteAllText($rootStateTestPath, $rootStateTestContent, $utf8NoBom)
    }
    if ($fixtureStateTestContent) {
        [IO.File]::WriteAllText($fixtureStateTestPath, $fixtureStateTestContent, $utf8NoBom)
    }

    $isolatedRoaming = Join-Path $createdDirectory.FullName 'roaming'
    New-Item -ItemType Directory -Path $isolatedRoaming -Force | Out-Null
    $env:APPDATA = $isolatedRoaming
    $env:GENSHIN_GO_DATA_DIR = $createdDirectory.FullName
    $env:GENSHIN_GO_PLUGIN_CATALOG = $pluginCatalog
    $env:GENSHIN_GO_GAME_DATA = $gameData
    Remove-Item Env:GENSHIN_GO_ENCYCLOPEDIA -ErrorAction SilentlyContinue
    $env:GENSHIN_GO_ENCYCLOPEDIA_URL = 'http://127.0.0.1:9/encyclopedia-v3.json'
    $env:GENSHIN_GO_ENCYCLOPEDIA_AUTO_REFRESH = 'off'
    $env:GENSHIN_GO_IMAGE_CACHE_ORIGIN = $imageServer.BaseUrl
    $env:GENSHIN_GO_CAPTURE_FIXTURE = $captureFixture
    $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = 'off'
    # Keep the native sign-in clock on the same Beijing date as the fixed JS
    # capture clock (2026-12-29 at UTC+8) without affecting production runs.
    $env:GENSHIN_GO_FIXED_SIGN_IN_DAY = '20816'
    # Anchor seeded/runtime playtime and diagnostic timestamps to 2026-12-29
    # 16:03:00 at UTC+8 so seeded date labels and session rows never roll with
    # the host calendar day or timezone.
    $env:GENSHIN_GO_FIXED_CLOCK = '1798531380'
    $env:GENSHIN_GO_FIXED_UTC_OFFSET = '28800'

    if ($Seeded) {
        & cargo run --locked -p genshin-go-workbench --features fixture --example seed_ui_fixture -- $createdDirectory.FullName
        if ($LASTEXITCODE -ne 0) {
            throw "seed_ui_fixture 夹具初始化失败（退出码 $LASTEXITCODE）"
        }
    }

    $nshArgs = @('test')
    if ($Foreground) {
        $nshArgs += '--foreground'
    }
    if ($targets.Count -gt 0) {
        & nsh @($nshArgs + @($tempTestName, '--target', 'windows'))
        if ($LASTEXITCODE -ne 0) {
            throw "nsh test 截图失败（退出码 $LASTEXITCODE）"
        }
    }
    if ($rootStateTestContent) {
        & nsh @($nshArgs + @($rootStateTestName, '--target', 'windows'))
        if ($LASTEXITCODE -ne 0) {
            throw "nsh test 状态截图失败（退出码 $LASTEXITCODE）"
        }
    }
    if ($fixtureStateTestContent) {
        $previousFixtureCargoTarget = $env:CARGO_TARGET_DIR
        $previousFixtureCapture = $env:GENSHIN_GO_CAPTURE_FIXTURE
        $fixtureOwnTarget = Join-Path $repoRoot 'tests' '.fixture' 'target'
        Push-Location $fixtureDir
        try {
            if ([string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR) -and -not (Test-Path -LiteralPath $fixtureOwnTarget -PathType Container)) {
                $env:CARGO_TARGET_DIR = Join-Path $repoRoot 'target'
            }
            # Fixture states exercise the built-in capture mock via
            # DesktopHost::start_capture; the root fixture env would bypass it.
            Remove-Item Env:GENSHIN_GO_CAPTURE_FIXTURE -ErrorAction SilentlyContinue
            & nsh @($nshArgs + @($fixtureStateTestName, '--target', 'windows'))
            if ($LASTEXITCODE -ne 0) {
                throw "nsh test 夹具状态截图失败（退出码 $LASTEXITCODE）"
            }
        } finally {
            if ($null -eq $previousFixtureCargoTarget) {
                Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
            } else {
                $env:CARGO_TARGET_DIR = $previousFixtureCargoTarget
            }
            if ($null -eq $previousFixtureCapture) {
                Remove-Item Env:GENSHIN_GO_CAPTURE_FIXTURE -ErrorAction SilentlyContinue
            } else {
                $env:GENSHIN_GO_CAPTURE_FIXTURE = $previousFixtureCapture
            }
            Pop-Location
        }
    }

    Add-Type -AssemblyName System.Drawing
    $lumaByShot = @{}
    $lumaOrder = [Collections.Generic.List[string]]::new()

    Write-Host "已生成 UI 宽屏双主题截图（$Width x $Height）："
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
            $expectedWidth = [int]$shot.width
            $expectedHeight = [int]$shot.height
            if ($imgW -lt $expectedWidth -or $imgH -lt $expectedHeight) {
                throw "截图尺寸无效：$png ($imgW x $imgH，小于预期 $expectedWidth x $expectedHeight 点)"
            }
            $expectedRatio = $expectedWidth / $expectedHeight
            $actualRatio = $imgW / $imgH
            if ([Math]::Abs($actualRatio - $expectedRatio) -gt 0.005) {
                throw "截图宽高比不符合 $expectedWidth x $expectedHeight：$png ($imgW x $imgH)"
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

        if (-not $lumaByShot.ContainsKey($shot.id)) {
            $lumaByShot[$shot.id] = @{}
            $lumaOrder.Add($shot.id)
        }
        $lumaByShot[$shot.id][$shot.variant] = $meanLuma
        Write-Host ("  {0} ({1} bytes, {2}x{3}, meanLuma={4:F1})" -f $png, $size, $imgW, $imgH, $meanLuma)
    }

    foreach ($shotId in $lumaOrder) {
        $lightLuma = $lumaByShot[$shotId]['light']
        $darkLuma = $lumaByShot[$shotId]['dark']
        if ($lightLuma -le $darkLuma) {
            throw ("页面 '$shotId' 浅色/深色主题亮度异常：light={0:F1} <= dark={1:F1}" -f $lightLuma, $darkLuma)
        }
    }

    if ($UpdateBaseline -or $CompareBaseline) {
        $baselineViolations = [Collections.Generic.List[string]]::new()
        Write-Host "黄金截图基线处理（基线根：$resolvedBaselineRoot，像素容差 $PixelTolerance，最大差异比例 $($MaxDiffRatio.ToString('P3'))）："
        foreach ($shot in @($generatedShots | Where-Object { $_.baseline })) {
            $baselinePage = $shot.page
            $baselineDir = Join-Path $resolvedBaselineRoot $baselinePage
            $baselinePath = Join-Path $baselineDir "$baselinePage-$($shot.variant).png"
            if ($UpdateBaseline) {
                New-Item -ItemType Directory -Path $baselineDir -Force | Out-Null
                Copy-Item -LiteralPath $shot.path -Destination $baselinePath -Force
                Write-Host "  已更新基线：$baselinePath"
                continue
            }
            if (-not (Test-Path -LiteralPath $baselinePath -PathType Leaf)) {
                $baselineViolations.Add("缺少黄金基线截图：$baselinePath")
                continue
            }
            $maskRegions = @()
            if ($goldenMasks.ContainsKey($baselinePage) -and $goldenMasks[$baselinePage].ContainsKey($shot.variant)) {
                $maskRegions += @($goldenMasks[$baselinePage][$shot.variant])
            }
            if ($MaskRegion.Count -gt 0) {
                $maskRegions += @($MaskRegion)
            }
            $maskSpec = ($maskRegions -join ';')
            try {
                $diff = [GenshinGoImageDiff]::Compare($shot.path, $baselinePath, $PixelTolerance, $maskSpec)
            } catch {
                $baselineViolations.Add("基线对比异常 $baselinePage/$($shot.variant)：$($_.Exception.Message)")
                continue
            }
            Write-Host ("  {0}/{1}: 差异像素 {2}/{3} ({4:P3})，包围盒 {5},{6}-{7},{8}" -f $baselinePage, $shot.variant, $diff.DiffPixels, $diff.ComparedPixels, $diff.DiffRatio, $diff.MinX, $diff.MinY, $diff.MaxX, $diff.MaxY)
            if ($diff.DiffRatio -gt $MaxDiffRatio) {
                $baselineViolations.Add(("页面 '$baselinePage' $($shot.variant) 与黄金基线差异过大：{0}/{1} 像素（{2:P3} > {3:P3}），包围盒 {4},{5}-{6},{7}" -f $diff.DiffPixels, $diff.ComparedPixels, $diff.DiffRatio, $MaxDiffRatio, $diff.MinX, $diff.MinY, $diff.MaxX, $diff.MaxY))
            } elseif ($Exact -and $diff.DiffPixels -gt 0) {
                $baselineViolations.Add(("页面 '$baselinePage' $($shot.variant) 未达到精确 diff 0：{0}/{1} 像素，包围盒 {2},{3}-{4},{5}" -f $diff.DiffPixels, $diff.ComparedPixels, $diff.MinX, $diff.MinY, $diff.MaxX, $diff.MaxY))
            }
        }
        if ($baselineViolations.Count -gt 0) {
            $baselineViolations | ForEach-Object { Write-Host "  $_" }
            throw "黄金截图基线对比失败（$($baselineViolations.Count) 项）"
        }
        Write-Host '黄金截图基线对比通过'
    }
} finally {
    Pop-Location
    foreach ($cleanupPath in @($tempTestPath, $rootStateTestPath, $fixtureStateTestPath)) {
        if ($cleanupPath -and (Test-Path -LiteralPath $cleanupPath)) {
            Remove-Item -LiteralPath $cleanupPath -Force
        }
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
    $env:GENSHIN_GO_APP_UPDATE_AUTO_CHECK = $previousAppUpdateAutoCheck
    $env:GENSHIN_GO_FIXED_SIGN_IN_DAY = $previousFixedSignInDay
    $env:GENSHIN_GO_FIXED_CLOCK = $previousFixedClock
    $env:GENSHIN_GO_FIXED_UTC_OFFSET = $previousFixedUtcOffset
    if ($null -ne $imageServer) {
        $imageServer.Dispose()
    }
    $resolvedTestData = Get-Item -LiteralPath $createdDirectory.FullName -Force
    if ($resolvedTestData.PSIsContainer -and
        $resolvedTestData.FullName -eq $testData -and
        $resolvedTestData.Parent.FullName -eq $tempRoot -and
        -not ($resolvedTestData.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        Remove-Item -LiteralPath $resolvedTestData.FullName -Recurse -Force
    }
}
