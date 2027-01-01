# Windows PowerShell 5.1+; local synthetic media only, no network or credentials.
[CmdletBinding()]
param(
    [switch]$Boundary,
    [string]$RunName = ("fixtures-" + [DateTime]::UtcNow.ToString("yyyyMMdd-HHmmssfff")),
    [string]$Ffmpeg = $env:FFMPEG_BIN,
    [string]$Ffprobe = $env:FFPROBE_BIN
)
$ErrorActionPreference = 'Stop'
if ($RunName -notmatch '^[A-Za-z0-9][A-Za-z0-9_-]{0,80}$') { throw 'Invalid fixture run name' }
$root = Split-Path -Parent $PSScriptRoot
function Resolve-Tool([string]$Name, [string]$Override) {
    if ($Override) { return (Get-Command $Override -CommandType Application -ErrorAction Stop).Source }
    $candidate = Join-Path $root "tools/media_bin/$Name.exe"
    if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
    return (Get-Command $Name -CommandType Application -ErrorAction Stop).Source
}
$ff = Resolve-Tool 'ffmpeg' $Ffmpeg
$fp = Resolve-Tool 'ffprobe' $Ffprobe
$data = Join-Path $root 'data/qa'
[void][IO.Directory]::CreateDirectory($data)
$out = Join-Path $data $RunName
if (Test-Path -LiteralPath $out) { throw "Output already exists: $out. Choose a new -RunName." }
[void](New-Item -ItemType Directory -Path $out)
function Render([string[]]$Argv) {
    & $ff -nostdin -hide_banner -loglevel error -n @Argv
    if ($LASTEXITCODE -ne 0) { throw "ffmpeg failed ($LASTEXITCODE)" }
}
function Probe([string]$Video) {
    $reply = & $fp -v error -show_entries stream=codec_type,width,height -show_entries format=duration -of json $Video
    if ($LASTEXITCODE -ne 0) { throw "ffprobe failed ($LASTEXITCODE)" }
    return (($reply -join [Environment]::NewLine) | ConvertFrom-Json)
}
function Seconds([string]$Value) {
    [double]::Parse($Value, [Globalization.CultureInfo]::InvariantCulture)
}
function Validate-Media([string]$Name, [bool]$ExpectAudio, [double]$Duration) {
    $p = Probe $Name
    if (@($p.streams | Where-Object codec_type -eq 'video').Count -ne 1) { throw "No video in $Name" }
    if ((@($p.streams | Where-Object codec_type -eq 'audio').Count -gt 0) -ne $ExpectAudio) { throw "Wrong audio streams in $Name" }
    $actual = Seconds $p.format.duration
    if ([Math]::Abs($actual - $Duration) -gt 0.2) { throw "Expected $Duration seconds, got $actual in $Name" }
    [pscustomobject]@{ file = [IO.Path]::GetFileName($Name); seconds = $actual; audio = $ExpectAudio }
}
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Speech
function Draw-Scene([string]$Name, [int]$Apples, [string]$Title) {
    $bitmap = New-Object Drawing.Bitmap 480,720
    $g = [Drawing.Graphics]::FromImage($bitmap)
    $big = New-Object Drawing.Font('Arial', 36, [Drawing.FontStyle]::Bold, [Drawing.GraphicsUnit]::Pixel)
    $small = New-Object Drawing.Font('Arial', 28, [Drawing.FontStyle]::Regular, [Drawing.GraphicsUnit]::Pixel)
    try {
        $g.Clear([Drawing.Color]::FromArgb(19,31,43))
        $g.TextRenderingHint = [Drawing.Text.TextRenderingHint]::AntiAliasGridFit
        $g.DrawString('BASKET REPORT', $big, [Drawing.Brushes]::White, 30, 52)
        $g.DrawString($Title, $small, [Drawing.Brushes]::White, 32, 162)
        $g.DrawString("$Apples APPLES", $big, [Drawing.Brushes]::White, 30, 220)
        $g.FillRectangle([Drawing.Brushes]::DarkSlateGray, 32, 330, 400, 80)
        $g.FillRectangle([Drawing.Brushes]::LimeGreen, 32, 330, (80 * $Apples), 80)
        $g.DrawString('COUNT / 5', $small, [Drawing.Brushes]::White, 32, 437)
        $bitmap.Save($Name,[Drawing.Imaging.ImageFormat]::Png)
    } finally { $g.Dispose(); $bitmap.Dispose(); $big.Dispose(); $small.Dispose() }
}
$scene1 = Join-Path $out 'first.png'
$scene2 = Join-Path $out 'second.png'
Draw-Scene $scene1 2 'FIRST BASKET'
Draw-Scene $scene2 5 'SECOND BASKET'
# Speak original sentences using installed desktop voices only.
$phrases = [ordered]@{
  en = 'The first basket holds two apples. The second basket holds five apples. The second basket has three more apples than the first.'
  ru = 'В первой корзине два яблока. Во второй корзине пять яблок. Во второй корзине на три яблока больше, чем в первой.'
}
$voiceInfo = @()
$speech = [System.Speech.Synthesis.SpeechSynthesizer]::new()
try {
    $installed = @($speech.GetInstalledVoices() | Where-Object Enabled | ForEach-Object VoiceInfo)
    foreach ($lang in $phrases.Keys) {
        $voice = $installed | Where-Object { $_.Culture.TwoLetterISOLanguageName -eq $lang } | Select-Object -First 1
        if (!$voice) { continue }
        $wav = Join-Path $out "speech-$lang.wav"
        $speech.SelectVoice($voice.Name)
        $speech.SetOutputToWaveFile($wav)
        $speech.Speak($phrases[$lang])
        $speech.SetOutputToNull()
        $voiceInfo += [pscustomobject]@{ lang = $lang; phrase = $phrases[$lang]; wav = $wav; seconds = (Seconds (Probe $wav).format.duration) }
    }
} finally { $speech.Dispose() }
if (!$voiceInfo.Count) { throw 'No installed English or Russian desktop SAPI voice for the spoken fixture.' }
$longestSpeech = ($voiceInfo | Measure-Object -Property seconds -Maximum).Maximum
$perScene = [int][Math]::Max(4, [Math]::Ceiling(($longestSpeech + 1.0) / 2.0))
$silent = Join-Path $out 'chart-silent.mp4'
Render @('-loop','1','-framerate','10','-t',"$perScene",'-i',$scene1,'-loop','1','-framerate','10','-t',"$perScene",'-i',$scene2,'-filter_complex','[0:v][1:v]concat=n=2:v=1:a=0[v]','-map','[v]','-an','-c:v','libx264','-preset','ultrafast','-pix_fmt','yuv420p',$silent)
$checks = @(Validate-Media $silent $false ($perScene * 2))
foreach ($voice in $voiceInfo) {
    $name = Join-Path $out "chart-spoken-$($voice.lang).mp4"
    Render @('-i',$silent,'-i',$voice.wav,'-map','0:v:0','-map','1:a:0','-c:v','copy','-af','apad','-c:a','aac','-shortest','-t',"$($perScene * 2)",$name)
    $checks += Validate-Media $name $true ($perScene * 2)
}
if ($Boundary) {
    foreach ($length in @(1800,1801)) {
        $name = Join-Path $out "duration-$length.mp4"
        Render @('-f','lavfi','-i','color=c=black:s=64x64:r=1','-frames:v',"$length",'-g','1','-an','-c:v','libx264','-preset','ultrafast','-pix_fmt','yuv420p',$name)
        $checks += Validate-Media $name $false $length
    }
}
$manifest = [ordered]@{ files = @($checks); scene_switch_s = $perScene; scene1 = 'FIRST BASKET: 2 APPLES'; scene2 = 'SECOND BASKET: 5 APPLES'; speech = @($voiceInfo | Select-Object lang,phrase,seconds) }
[IO.File]::WriteAllText((Join-Path $out 'expected.json'), ($manifest | ConvertTo-Json -Depth 6), [Text.UTF8Encoding]::new($false))
$checks | Format-Table -AutoSize | Out-Host
Write-Output "FixtureDir: $out"
