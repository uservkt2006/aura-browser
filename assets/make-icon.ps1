# Draws the Aura flame mark (no background tile, fully transparent) and writes icon.png (512)
# and aura.ico (all Windows sizes).
Add-Type -AssemblyName System.Drawing
$dir = $PSScriptRoot
function C($h, $a = 255) { [Drawing.Color]::FromArgb($a, [Convert]::ToInt32($h.Substring(0,2),16), [Convert]::ToInt32($h.Substring(2,2),16), [Convert]::ToInt32($h.Substring(4,2),16)) }
$L = 12,96,0,66,20,48,27,16,41,32,47,50,58,63,57,73,54,80,49,87,42,80,37,72,34,63,27,73,26,84,31,96,25,96,18,96,12,96
$R = 49,87,42,60,66,38,61,3,86,22,104,60,88,96,82,96,75,96,69,96,74,84,74,73,68,62,63,72,57,80,49,87,49,87,49,87,49,87
function Flame($pts, $x, $y, $k) {
  $p = New-Object Drawing.Drawing2D.GraphicsPath
  $a = for ($i = 0; $i -lt $pts.Count; $i += 2) { New-Object Drawing.PointF (($x + $pts[$i] * $k), ($y + $pts[$i+1] * $k)) }
  $p.AddBeziers([Drawing.PointF[]]$a); $p.CloseFigure(); $p
}
function Round($x, $y, $w, $r) {
  $p = New-Object Drawing.Drawing2D.GraphicsPath; $d = 2 * $r
  $p.AddArc($x, $y, $d, $d, 180, 90); $p.AddArc($x+$w-$d, $y, $d, $d, 270, 90)
  $p.AddArc($x+$w-$d, $y+$w-$d, $d, $d, 0, 90); $p.AddArc($x, $y+$w-$d, $d, $d, 90, 90); $p.CloseFigure(); $p
}
function Lin($y0, $y1, $a, $b) { New-Object Drawing.Drawing2D.LinearGradientBrush ((New-Object Drawing.PointF 0,$y0), (New-Object Drawing.PointF 0,$y1), $a, $b) }
function Icon($size) {
  $n = 1024; $small = $size -le 32
  $b = New-Object Drawing.Bitmap $n, $n; $g = [Drawing.Graphics]::FromImage($b); $g.SmoothingMode = 'AntiAlias'
  # Latar dibiarkan transparan: hanya api, tanpa kotak.
  $k = if ($small) { 9.4 } else { 7.6 }
  $x = 512 - 47.6 * $k; $y = 512 - 50.5 * $k
  if (-not $small) {
    foreach ($q in 26, 18, 10) { foreach ($pts in $L, $R) { $pen = New-Object Drawing.Pen (C 'ff7a2f' 26), $q; $pen.LineJoin = 'Round'; $g.DrawPath($pen, (Flame $pts $x $y $k)) } }
  }
  $g.FillPath((Lin ($y+15*$k) ($y+97*$k) (C 'ff8a3a') (C 'd0155f')), (Flame $L $x $y $k))
  $g.FillPath((Lin ($y+2*$k) ($y+97*$k) (C 'ffe27a') (C 'ff4b2b')), (Flame $R $x $y $k))
  # turunkan setengah demi setengah supaya tepi tetap halus
  $cur = $b
  while ($cur.Width -gt $size) {
    $s = [math]::Max($size, [int]($cur.Width / 2)); $o = New-Object Drawing.Bitmap $s, $s
    $h = [Drawing.Graphics]::FromImage($o); $h.InterpolationMode = 'HighQualityBicubic'; $h.PixelOffsetMode = 'HighQuality'; $h.CompositingMode = 'SourceCopy'
    $h.DrawImage($cur, (New-Object Drawing.Rectangle 0,0,$s,$s)); $h.Dispose(); $cur = $o
  }
  $cur
}
(Icon 512).Save("$dir\icon.png", [Drawing.Imaging.ImageFormat]::Png)
$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$png = foreach ($s in $sizes) { $ms = New-Object IO.MemoryStream; (Icon $s).Save($ms, [Drawing.Imaging.ImageFormat]::Png); , $ms.ToArray() }
$out = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count); $at = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
  $q = [byte]($sizes[$i] % 256); $w.Write($q); $w.Write($q); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32)
  $w.Write([uint32]$png[$i].Length); $w.Write([uint32]$at); $at += $png[$i].Length
}
$png | ForEach-Object { $w.Write([byte[]]$_) }
[IO.File]::WriteAllBytes("$dir\aura.ico", $out.ToArray())
