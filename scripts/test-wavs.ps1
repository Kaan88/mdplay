# Writes silent WAV files with RIFF INFO tags (artist, title, album), so a testbed playlist has
# rows with something to format: title-format columns need %artist% and %title%, and %list_index%
# numbers whatever is there. Every sample is zero, so nothing is audible.
#
#   .\scripts\test-wavs.ps1                       # twelve files into testbed\tracks
#   .\scripts\test-wavs.ps1 -Count 3 -Dir testbed\more
#   .\scripts\test-wavs.ps1 -Count 12 -Albums 3   # three albums of four tracks, one artist each,
#                                                 # so album grouping has real groups to draw
#   .\scripts\test-wavs.ps1 -Count 24 -Albums 6 -Seconds 240
#                                                 # four-minute tracks (2 s by default), for
#                                                 # measuring playback (scripts\vs-dui.ps1): a 2 s
#                                                 # track runs the seek bar across in 2 s and starts
#                                                 # a new track every 2 s
#   .\scripts\test-wavs.ps1 -Count 24 -Albums 6 -Covers
#                                                 # one folder per album with a cover.jpg in some of
#                                                 # them (D-021): album 1 a 300x300 colour cover,
#                                                 # album 2 a 400x200 wide one, album 4 a 3000x3000
#                                                 # one (over MAX_PIXELS on purpose, so it must not
#                                                 # appear), albums 5 a greyscale one, and albums 3
#                                                 # and 6 none at all
#   .\scripts\test-wavs.ps1 -Count 12 -Albums 3 -Kinds
#                                                 # every album folder with a large front AND back
#                                                 # cover (cover.jpg, back.jpg, 2000x2000 each) and
#                                                 # album 1 also disc.jpg and artist.jpg (D-120): the
#                                                 # Album art pane's kinds, and their memory
#
# Then, with a testbed already running off-screen (scripts\start-testbed.ps1):
#   .\testbed\foobar2000.exe /add .\testbed\tracks\*.wav
#   .\testbed\foobar2000.exe /add .\testbed\tracks\*\*.wav   # with -Covers
# The same file added twice is added twice, so /add again makes the playlist longer.
param(
    [string]$Dir = "testbed\tracks",
    [int]$Count = 12,
    [int]$Albums = 0,
    [ValidateRange(1, 3600)][int]$Seconds = 2,
    [switch]$Covers,
    [switch]$Kinds
)
$ErrorActionPreference = "Stop"
if ($Kinds) { $Covers = $true }
$root = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Dir)) { $Dir = Join-Path $root $Dir }
New-Item -ItemType Directory -Force $Dir | Out-Null

Add-Type -TypeDefinition @"
using System;
using System.IO;
using System.Text;

public static class SilentWav {
    static byte[] Chunk(string id, byte[] data) {
        using (var ms = new MemoryStream())
        using (var bw = new BinaryWriter(ms)) {
            bw.Write(Encoding.ASCII.GetBytes(id));
            bw.Write((uint)data.Length);
            bw.Write(data);
            if ((data.Length & 1) != 0) bw.Write((byte)0);
            bw.Flush();
            return ms.ToArray();
        }
    }
    static byte[] Info(string id, string text) {
        return Chunk(id, Encoding.ASCII.GetBytes(text + "\0"));
    }
    public static void Write(string path, string artist, string title, string album, int secs) {
        int rate = 44100, ch = 2, bits = 16;
        int dataLen = rate * secs * ch * (bits / 8);
        using (var fmt = new MemoryStream())
        using (var fw = new BinaryWriter(fmt)) {
            fw.Write((ushort)1);
            fw.Write((ushort)ch);
            fw.Write((uint)rate);
            fw.Write((uint)(rate * ch * bits / 8));
            fw.Write((ushort)(ch * bits / 8));
            fw.Write((ushort)bits);
            fw.Flush();

            var items = new MemoryStream();
            foreach (var part in new[] { Info("IART", artist), Info("INAM", title), Info("IPRD", album) })
                items.Write(part, 0, part.Length);
            var body = new MemoryStream();
            var info = Encoding.ASCII.GetBytes("INFO");
            body.Write(info, 0, info.Length);
            var tagged = items.ToArray();
            body.Write(tagged, 0, tagged.Length);
            var list = Chunk("LIST", body.ToArray());

            using (var wave = new MemoryStream())
            using (var bw = new BinaryWriter(wave)) {
                var head = new MemoryStream();
                var riff = Encoding.ASCII.GetBytes("WAVE");
                head.Write(riff, 0, riff.Length);
                var f = Chunk("fmt ", fmt.ToArray());
                head.Write(f, 0, f.Length);
                head.Write(list, 0, list.Length);
                var d = Chunk("data", new byte[dataLen]);
                head.Write(d, 0, d.Length);
                var payload = head.ToArray();
                bw.Write(Encoding.ASCII.GetBytes("RIFF"));
                bw.Write((uint)payload.Length);
                bw.Write(payload);
                bw.Flush();
                File.WriteAllBytes(path, wave.ToArray());
            }
        }
    }
}
"@

# The cover pictures -Covers writes: a coloured square, a wide one, a 3000 x 3000 one (under the
# 4096 x 4096 limit, so it is shown: the slow decode on the worker), and a greyscale one. Written with
# System.Drawing, which is part of Windows PowerShell, so nothing is installed.
function Write-Covers([string]$albumDir, [int]$album) {
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
public static class Cover {
    public static void Write(string path, int w, int h, Color a, Color b, bool grey) {
        using (var bmp = new Bitmap(w, h))
        using (var g = Graphics.FromImage(bmp)) {
            if (grey) {
                using (var brush = new SolidBrush(Color.FromArgb(a.R, a.R, a.R)))
                    g.FillRectangle(brush, 0, 0, w, h);
                using (var brush = new SolidBrush(Color.FromArgb(b.R, b.R, b.R)))
                    g.FillRectangle(brush, w / 8, h / 8, w * 3 / 4, h * 3 / 4);
            } else {
                using (var brush = new SolidBrush(a)) g.FillRectangle(brush, 0, 0, w, h);
                using (var brush = new SolidBrush(b)) g.FillRectangle(brush, 0, 0, w / 2, h / 2);
                using (var pen = new Pen(Color.White, Math.Max(2f, w / 100f)))
                    g.DrawLine(pen, w / 6, h / 10, w * 5 / 6, h * 9 / 10);
            }
            bmp.Save(path, ImageFormat.Jpeg);
        }
    }
}
"@
    $cover = Join-Path $albumDir "cover.jpg"
    if ($Kinds) {
        # foobar2000's own file names for each kind: a large front and back for every album, and
        # the first album's disc and artist pictures too.
        $c = [System.Drawing.Color]
        [Cover]::Write($cover, 2000, 2000, $c::FromArgb(214, 64, 64), $c::FromArgb(64, 160, 96), $false)
        [Cover]::Write((Join-Path $albumDir "back.jpg"), 2000, 2000, $c::FromArgb(40, 60, 200), $c::FromArgb(230, 230, 90), $false)
        if ($album -eq 0) {
            [Cover]::Write((Join-Path $albumDir "disc.jpg"), 600, 600, $c::FromArgb(150, 150, 150), $c::FromArgb(30, 30, 30), $true)
            [Cover]::Write((Join-Path $albumDir "artist.jpg"), 500, 700, $c::FromArgb(120, 40, 160), $c::FromArgb(250, 160, 40), $false)
        }
        Write-Host "cover.jpg and back.jpg in $(Split-Path -Leaf $albumDir)"
        return
    }
    switch ($album % 6) {
        0 { [Cover]::Write($cover, 300, 300, [System.Drawing.Color]::FromArgb(214, 64, 64), [System.Drawing.Color]::FromArgb(64, 160, 96), $false) }
        1 { [Cover]::Write($cover, 400, 200, [System.Drawing.Color]::FromArgb(40, 44, 52), [System.Drawing.Color]::FromArgb(90, 200, 200), $false) }
        3 { [Cover]::Write($cover, 3000, 3000, [System.Drawing.Color]::FromArgb(200, 150, 40), [System.Drawing.Color]::FromArgb(40, 60, 200), $false) }
        4 { [Cover]::Write($cover, 240, 240, [System.Drawing.Color]::FromArgb(128, 128, 128), [System.Drawing.Color]::FromArgb(200, 200, 200), $true) }
        # 2 and 5: no cover at all, so an album with a blank art column is on screen too.
        default { return }
    }
    Write-Host "cover.jpg in $(Split-Path -Leaf $albumDir)"
}

$artists = @("Boards of Canada", "Aphex Twin", "Autechre", "Plaid", "Bibio")
$titles = @(
    "Roygbiv", "Olson", "Turquoise Hexagon Sun", "Wildlife Analysis", "Aquarius",
    "Xtal", "Tha", "Heliosphan", "Ageispolis", "Pulsewidth", "Amber", "Foile"
)
if ($Covers -and $Albums -lt 2) { throw "-Covers needs -Albums 2 or more (one folder per album)" }
for ($i = 0; $i -lt $Count; $i++) {
    $title = $titles[$i % $titles.Length]
    $name = "{0:00} - {1}.wav" -f ($i + 1), ($title -replace '[\/:*?"<>|]', '')
    if ($Albums -gt 0) {
        # Consecutive runs of tracks share an album and its artist.
        $per = [math]::Ceiling($Count / $Albums)
        $a = [math]::Floor($i / $per)
        $artist = $artists[$a % $artists.Length]
        $album = "Test Album {0}" -f ($a + 1)
    } else {
        $artist = $artists[$i % $artists.Length]
        $album = "Test Album"
    }
    $to = $Dir
    if ($Covers) {
        # One folder per album, so a cover.jpg belongs to that album alone.
        $to = Join-Path $Dir ("Album {0}" -f ($a + 1))
        New-Item -ItemType Directory -Force $to | Out-Null
        if ($i -eq $a * $per) { Write-Covers $to $a }
    }
    [SilentWav]::Write((Join-Path $to $name), $artist, $title, $album, $Seconds)
}
Write-Host "$Count silent WAVs in $Dir"
