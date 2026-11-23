# Writes silent WAV files with RIFF INFO tags (artist, title, album), so a testbed playlist has
# rows with something to format: title-format columns need %artist% and %title%, and %list_index%
# numbers whatever is there. Every sample is zero, so nothing is audible.
#
#   .\scripts\test-wavs.ps1                       # twelve files into testbed\tracks
#   .\scripts\test-wavs.ps1 -Count 3 -Dir testbed\more
#   .\scripts\test-wavs.ps1 -Count 12 -Albums 3   # three albums of four tracks, one artist each,
#                                                 # so album grouping has real groups to draw
#
# Then, with a testbed already running off-screen (scripts\start-testbed.ps1):
#   .\testbed\foobar2000.exe /add .\testbed\tracks\*.wav
# The same file added twice is added twice, so /add again makes the playlist longer.
param([string]$Dir = "testbed\tracks", [int]$Count = 12, [int]$Albums = 0)
$ErrorActionPreference = "Stop"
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
    public static void Write(string path, string artist, string title, string album) {
        int rate = 44100, ch = 2, bits = 16, secs = 2;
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

$artists = @("Boards of Canada", "Aphex Twin", "Autechre", "Plaid", "Bibio")
$titles = @(
    "Roygbiv", "Olson", "Turquoise Hexagon Sun", "Wildlife Analysis", "Aquarius",
    "Xtal", "Tha", "Heliosphan", "Ageispolis", "Pulsewidth", "Amber", "Foile"
)
for ($i = 0; $i -lt $Count; $i++) {
    $title = $titles[$i % $titles.Length]
    $name = "{0:00} - {1}.wav" -f ($i + 1), ($title -replace '[\\/:*?"<>|]', '')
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
    [SilentWav]::Write((Join-Path $Dir $name), $artist, $title, $album)
}
Write-Host "$Count silent WAVs in $Dir"
