#requires -Version 7.2
param(
    [string]$Source = (Join-Path $PSScriptRoot 'app-icon-source.png')
)
$ErrorActionPreference = 'Stop'

# Keep Chinese console output readable in Windows terminals.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

Add-Type -AssemblyName System.Drawing

# The generated source is an opaque presentation render: the purple rounded
# tile sits centered on a dark backdrop. Exporting an app icon means keeping
# the tile exactly as designed (mascot, star ring, gradient) while dropping
# the presentation backdrop: crop to the tile bounds and flood-fill the
# backdrop connected to the corners into transparency (the tile outline,
# whatever its exact curve, is the flood boundary), un-blend the 1-2 px
# anti-aliased fringe, and color-bleed transparent pixels so downscaling
# shows no dark fringe.
$iconExport = @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class AppIconExport
{
    private static double ColorDist(byte[] px, int stride, int x1, int y1, int x2, int y2)
    {
        double dr = px[y1 * stride + x1 * 4 + 2] - px[y2 * stride + x2 * 4 + 2];
        double dg = px[y1 * stride + x1 * 4 + 1] - px[y2 * stride + x2 * 4 + 1];
        double db = px[y1 * stride + x1 * 4 + 0] - px[y2 * stride + x2 * 4 + 0];
        return Math.Sqrt(dr * dr + dg * dg + db * db);
    }

    private static int FirstTileFromLeft(byte[] px, int stride, int y, int xStart, int xEnd, double threshold)
    {
        for (int x = xStart; x <= xEnd; x++)
        {
            if (ColorDist(px, stride, x, y, xStart, y) > threshold) return x;
        }
        return -1;
    }

    private static int FirstTileFromRight(byte[] px, int stride, int y, int xStart, int xEnd, double threshold)
    {
        for (int x = xEnd; x >= xStart; x--)
        {
            if (ColorDist(px, stride, x, y, xEnd, y) > threshold) return x;
        }
        return -1;
    }

    // Average RGB of a 9x9 block of the source around (cx, cy); channels are R, G, B.
    private static double[] AverageColor(byte[] px, int stride, int w, int h, int cx, int cy)
    {
        double r = 0, g = 0, b = 0;
        int n = 0;
        for (int y = cy - 4; y <= cy + 4; y++)
        {
            for (int x = cx - 4; x <= cx + 4; x++)
            {
                if (x < 0 || y < 0 || x >= w || y >= h) continue;
                int i = y * stride + x * 4;
                b += px[i + 0]; g += px[i + 1]; r += px[i + 2]; n++;
            }
        }
        return new double[] { r / n, g / n, b / n };
    }

    public static Bitmap Process(Bitmap src, out int left, out int top, out int side)
    {
        int w = src.Width;
        int h = src.Height;
        using (Bitmap src32 = new Bitmap(w, h, PixelFormat.Format32bppArgb))
        using (Graphics g = Graphics.FromImage(src32))
        {
            g.DrawImage(src, 0, 0, w, h);
            Rectangle rect = new Rectangle(0, 0, w, h);
            BitmapData data = src32.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            int stride = Math.Abs(data.Stride);
            byte[] px = new byte[stride * h];
            Marshal.Copy(data.Scan0, px, 0, px.Length);
            src32.UnlockBits(data);

            // Tile bounds from midline scans (tile edges are straight there).
            int midX = w / 2;
            int midY = h / 2;
            int tileL = FirstTileFromLeft(px, stride, midY, 0, w - 1, 45);
            int tileR = FirstTileFromRight(px, stride, midY, 0, w - 1, 45);
            int tileT = -1;
            for (int y = 0; y < h; y++) if (ColorDist(px, stride, midX, y, midX, 0) > 45) { tileT = y; break; }
            int tileB = -1;
            for (int y = h - 1; y >= 0; y--) if (ColorDist(px, stride, midX, y, midX, h - 1) > 45) { tileB = y; break; }
            if (tileL < 0 || tileR < 0 || tileT < 0 || tileB < 0) throw new InvalidOperationException("tile bounds not found");

            side = Math.Min(tileR - tileL + 1, tileB - tileT + 1);
            double cx = (tileL + tileR) / 2.0;
            double cy = (tileT + tileB) / 2.0;
            left = (int)Math.Round(cx - (side - 1) / 2.0);
            top = (int)Math.Round(cy - (side - 1) / 2.0);
            left = Math.Max(0, Math.Min(left, w - side));
            top = Math.Max(0, Math.Min(top, h - side));
            int cropLeft = left;
            int cropTop = top;

            // The backdrop is a gentle gradient: predict its color anywhere by
            // bilinear interpolation of the four source corner averages.
            double[] cTl = AverageColor(px, stride, w, h, 4, 4);
            double[] cTr = AverageColor(px, stride, w, h, w - 5, 4);
            double[] cBl = AverageColor(px, stride, w, h, 4, h - 5);
            double[] cBr = AverageColor(px, stride, w, h, w - 5, h - 5);
            Func<int, int, double[]> predictedBg = (gx, gy) =>
            {
                double fx = gx / (double)(w - 1);
                double fy = gy / (double)(h - 1);
                double[] top = new double[] {
                    cTl[0] + (cTr[0] - cTl[0]) * fx,
                    cTl[1] + (cTr[1] - cTl[1]) * fx,
                    cTl[2] + (cTr[2] - cTl[2]) * fx };
                double[] bot = new double[] {
                    cBl[0] + (cBr[0] - cBl[0]) * fx,
                    cBl[1] + (cBr[1] - cBl[1]) * fx,
                    cBl[2] + (cBr[2] - cBl[2]) * fx };
                return new double[] {
                    top[0] + (bot[0] - top[0]) * fy,
                    top[1] + (bot[1] - top[1]) * fy,
                    top[2] + (bot[2] - top[2]) * fy };
            };
            Func<int, int, double> distToBg = (lx, ly) =>
            {
                int gx = cropLeft + lx;
                int gy = cropTop + ly;
                int i = gy * stride + gx * 4;
                double[] bg = predictedBg(gx, gy);
                double dr = px[i + 2] - bg[0];
                double dg = px[i + 1] - bg[1];
                double db = px[i + 0] - bg[2];
                return Math.Sqrt(dr * dr + dg * dg + db * db);
            };

            // Flood-fill the backdrop connected to the crop corners. Tile and
            // gold-ring pixels are far from the backdrop color, so the flood
            // stops at the tile outline and cannot reach the dark decoration
            // enclosed inside the ring.
            const double backdropThreshold = 60.0;
            bool[] flooded = new bool[side * side];
            var queue = new System.Collections.Generic.Queue<int>();
            int[] seeds = { 0, side - 1, (side - 1) * side, side * side - 1 };
            foreach (int seed in seeds)
            {
                int sx = seed % side;
                int sy = seed / side;
                if (distToBg(sx, sy) < backdropThreshold && !flooded[seed])
                {
                    flooded[seed] = true;
                    queue.Enqueue(seed);
                }
            }
            int[] stepX = { 1, -1, 0, 0 };
            int[] stepY = { 0, 0, 1, -1 };
            while (queue.Count > 0)
            {
                int cur = queue.Dequeue();
                int x = cur % side;
                int y = cur / side;
                for (int k = 0; k < 4; k++)
                {
                    int nx = x + stepX[k];
                    int ny = y + stepY[k];
                    if (nx < 0 || ny < 0 || nx >= side || ny >= side) continue;
                    int nIdx = ny * side + nx;
                    if (flooded[nIdx]) continue;
                    if (distToBg(nx, ny) >= backdropThreshold) continue;
                    flooded[nIdx] = true;
                    queue.Enqueue(nIdx);
                }
            }

            // Alpha: flooded = transparent. Pixels touching the flood are the
            // anti-aliased fringe: scale alpha by backdrop distance and, where
            // coverage is substantial, un-blend the foreground color.
            byte[] outPx = new byte[side * side * 4];
            bool[] empty = new bool[side * side];
            for (int y = 0; y < side; y++)
            {
                for (int x = 0; x < side; x++)
                {
                    int idx = (y * side + x) * 4;
                    int gx = left + x;
                    int gy = top + y;
                    int sIdx = gy * stride + gx * 4;
                    double r = px[sIdx + 2], gg = px[sIdx + 1], b = px[sIdx + 0];
                    if (flooded[y * side + x])
                    {
                        empty[y * side + x] = true;
                        continue;
                    }
                    bool touchesFlood = false;
                    for (int k = 0; k < 4; k++)
                    {
                        int nx = x + stepX[k];
                        int ny = y + stepY[k];
                        if (nx < 0 || ny < 0 || nx >= side || ny >= side) continue;
                        if (flooded[ny * side + nx]) { touchesFlood = true; break; }
                    }
                    double alpha = 255;
                    if (touchesFlood)
                    {
                        double cov = Math.Max(0.0, Math.Min(1.0, distToBg(x, y) / backdropThreshold));
                        alpha = Math.Round(cov * 255);
                        if (cov >= 0.35)
                        {
                            double[] bg = predictedBg(gx, gy);
                            r = Math.Max(0, Math.Min(255, (r - bg[0] * (1 - cov)) / cov));
                            gg = Math.Max(0, Math.Min(255, (gg - bg[1] * (1 - cov)) / cov));
                            b = Math.Max(0, Math.Min(255, (b - bg[2] * (1 - cov)) / cov));
                        }
                    }
                    outPx[idx + 0] = (byte)b;
                    outPx[idx + 1] = (byte)gg;
                    outPx[idx + 2] = (byte)r;
                    outPx[idx + 3] = (byte)alpha;
                }
            }

            // Bleed foreground color into fully transparent pixels so that
            // downscaling cannot drag the dark backdrop color inward.
            for (int iter = 0; iter < side; iter++)
            {
                bool changed = false;
                for (int y = 0; y < side; y++)
                {
                    for (int x = 0; x < side; x++)
                    {
                        if (!empty[y * side + x]) continue;
                        double sr = 0, sg = 0, sb = 0;
                        int n = 0;
                        for (int k = 0; k < 4; k++)
                        {
                            int nx = x + stepX[k];
                            int ny = y + stepY[k];
                            if (nx < 0 || ny < 0 || nx >= side || ny >= side) continue;
                            if (empty[ny * side + nx]) continue;
                            int nIdx = (ny * side + nx) * 4;
                            sb += outPx[nIdx + 0]; sg += outPx[nIdx + 1]; sr += outPx[nIdx + 2]; n++;
                        }
                        if (n == 0) continue;
                        int idx = (y * side + x) * 4;
                        outPx[idx + 0] = (byte)(sb / n);
                        outPx[idx + 1] = (byte)(sg / n);
                        outPx[idx + 2] = (byte)(sr / n);
                        outPx[idx + 3] = 0;
                        empty[y * side + x] = false;
                        changed = true;
                    }
                }
                if (!changed) break;
            }

            Bitmap result = new Bitmap(side, side, PixelFormat.Format32bppArgb);
            BitmapData outData = result.LockBits(new Rectangle(0, 0, side, side), ImageLockMode.WriteOnly, PixelFormat.Format32bppArgb);
            Marshal.Copy(outPx, 0, outData.Scan0, outPx.Length);
            result.UnlockBits(outData);
            return result;
        }
    }
}
'@
Add-Type -TypeDefinition $iconExport -ReferencedAssemblies @('System.Drawing', 'System.Drawing.Common', 'System.Drawing.Primitives', 'System.Private.Windows.GdiPlus', 'System.Private.Windows.Core', 'System.Collections', 'System.Runtime')

$sourcePath = (Resolve-Path -LiteralPath $Source).Path
$outDir = $PSScriptRoot
$sizes = @(16, 24, 32, 48, 64, 128, 256)

$src = [System.Drawing.Bitmap]::new($sourcePath)
try {
    $left = 0; $top = 0; $side = 0
    $master = [AppIconExport]::Process($src, [ref]$left, [ref]$top, [ref]$side)
} finally {
    $src.Dispose()
}
try {
    Write-Host "source tile: left=$left top=$top side=$side"
    $masterPath = Join-Path $outDir 'app-icon-master.png'
    $master.Save($masterPath, [System.Drawing.Imaging.ImageFormat]::Png)
    Write-Host "wrote $masterPath ($side x $side)"

    $pngEntries = @()
    foreach ($size in $sizes) {
        $resized = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        try {
            $graphics = [System.Drawing.Graphics]::FromImage($resized)
            try {
                $graphics.Clear([System.Drawing.Color]::Transparent)
                $graphics.CompositingMode = [System.Drawing.Drawing2D.CompositingMode]::SourceCopy
                $graphics.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
                $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
                $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
                $graphics.DrawImage($master, [System.Drawing.Rectangle]::new(0, 0, $size, $size))
            } finally {
                $graphics.Dispose()
            }
            $pngPath = Join-Path $outDir "app-icon-$size.png"
            $resized.Save($pngPath, [System.Drawing.Imaging.ImageFormat]::Png)
            $memory = [IO.MemoryStream]::new()
            try {
                $resized.Save($memory, [System.Drawing.Imaging.ImageFormat]::Png)
                $pngEntries += [PSCustomObject]@{ Size = $size; Data = $memory.ToArray() }
            } finally {
                $memory.Dispose()
            }
            Write-Host "wrote $pngPath"
        } finally {
            $resized.Dispose()
        }
    }
} finally {
    $master.Dispose()
}

$icoPath = Join-Path $outDir 'app-icon.ico'
$stream = [IO.File]::Create($icoPath)
try {
    $writer = [IO.BinaryWriter]::new($stream)
    try {
        $headerSize = 6 + $pngEntries.Count * 16
        $writer.Write([uint16]0)
        $writer.Write([uint16]1)
        $writer.Write([uint16]$pngEntries.Count)
        $offset = $headerSize
        foreach ($entry in $pngEntries) {
            $byteSize = if ($entry.Size -eq 256) { 0 } else { $entry.Size }
            $writer.Write([byte]$byteSize)
            $writer.Write([byte]$byteSize)
            $writer.Write([byte]0)
            $writer.Write([byte]0)
            $writer.Write([uint16]1)
            $writer.Write([uint16]32)
            $writer.Write([uint32]$entry.Data.Length)
            $writer.Write([uint32]$offset)
            $offset += $entry.Data.Length
        }
        foreach ($entry in $pngEntries) {
            $writer.Write($entry.Data)
        }
    } finally {
        $writer.Dispose()
    }
} finally {
    $stream.Dispose()
}
Write-Host "wrote $icoPath ($($pngEntries.Count) entries: $($sizes -join ', '))"
