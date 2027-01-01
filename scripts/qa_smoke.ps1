# Run from the project checkout with the Rust toolchain on PATH.
# Generates only new output directories. Cloud providers must be opted into explicitly.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$FixtureDir,
    [switch]$Spoken,
    [switch]$Boundary,
    [switch]$RequireOCR,
    [switch]$AllowConfiguredProviders
)
$ErrorActionPreference = 'Stop'
if (!$AllowConfiguredProviders -and ($env:TTA_VISION_ENDPOINT -or $env:TEXT_API_BASE -or $env:OPENAI_API_KEY -or $env:TEXT_API_KEY -or $env:TTA_TEXT_ENDPOINT)) {
    throw 'Text/vision provider may be configured. Use an offline shell or explicitly pass -AllowConfiguredProviders.'
}
$root = Split-Path -Parent $PSScriptRoot
$fixtures = (Resolve-Path -LiteralPath $FixtureDir).Path
$manifest = Get-Content -Raw -Encoding utf8 -LiteralPath (Join-Path $fixtures 'expected.json') | ConvertFrom-Json
$outBase = Join-Path (Join-Path $root 'data/qa') ('run-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($outBase)
Push-Location -LiteralPath $root
try {
    function Check-Clip([string]$Name,[bool]$ExpectSuccess) {
        $inputFile = Join-Path $fixtures $Name
        $expectedHash = (Get-FileHash -LiteralPath $inputFile -Algorithm SHA256).Hash
        $out = Join-Path $outBase ([IO.Path]::GetFileNameWithoutExtension($Name))
        & cargo run --locked --offline -- analyze $inputFile --output $out --full
        $code = $LASTEXITCODE
        if (!(Test-Path -LiteralPath $inputFile -PathType Leaf) -or (Get-FileHash -LiteralPath $inputFile -Algorithm SHA256).Hash -ne $expectedHash) { throw "Local input was altered: $Name" }
        if (!$ExpectSuccess) {
            if ($code -eq 0) { throw "Over-limit media unexpectedly succeeded: $Name" }
            Write-Output "Expected rejection for $Name (exit $code); verify the message indicates duration."
            return
        }
        if ($code -ne 0) { throw "Analyzer failed on $Name (exit $code). For foreign speech, a Russian translation provider may be needed." }
        foreach ($part in @('transcript_original.txt','transcript.txt','summary.txt','scenes.txt','report.json')) {
            $f = Join-Path $out $part
            if (!(Test-Path -LiteralPath $f -PathType Leaf) -or (Get-Item -LiteralPath $f).Length -eq 0) { throw "Missing or empty: $f" }
        }
        $reportText = [IO.File]::ReadAllText((Join-Path $out 'report.json'))
        $report = $reportText | ConvertFrom-Json
        $original = [IO.File]::ReadAllText((Join-Path $out 'transcript_original.txt'), [Text.UTF8Encoding]::new($false,$true))
        if ((Get-Item -LiteralPath (Join-Path $out 'transcript_original.txt')).LastWriteTimeUtc -gt (Get-Item -LiteralPath (Join-Path $out 'transcript.txt')).LastWriteTimeUtc) { throw "Original was not delivered first: $Name" }
        if ($Name -eq 'chart-spoken-en.mp4' -and $original -notmatch '(?i)apples') { throw "English source text missing: $Name" }
        $txt = [IO.File]::ReadAllText((Join-Path $out 'transcript.txt'), [Text.UTF8Encoding]::new($false,$true))
        if ($txt -notmatch '[А-Яа-яЁё]') {throw "Transcript must contain Russian text or a Russian no-speech notice: $Name"}
        if ($Name -like 'chart-spoken-*') {
            # Regression oracle for our ORIGINAL, clean synthetic speech (not a general WER score).
            if (!$report.russian_transcript_available -or $txt -notmatch '\d{2}:\d{2}' -or $txt -notmatch '(?i)(два|две|\b2\b)' -or $txt -notmatch '(?i)(пять|\b5\b)' -or $txt -notmatch '(?i)(три|\b3\b)') {throw "Incomplete Russian 2/5/3 transcript or missing timing: $Name"}
        } else {
            if ($report.audio_present -or $txt -notmatch '(?i)(нет|без|отсутств)') {throw "Expected explicit no-audio notice: $Name"}
        }
        if ($RequireOCR -and $Name -like 'chart-*') {
            $before = @($report.vision.frames | Where-Object { $_.timestamp_s -lt $manifest.scene_switch_s } | ForEach-Object ocr_text) -join ' '
            $after = @($report.vision.frames | Where-Object { $_.timestamp_s -ge $manifest.scene_switch_s } | ForEach-Object ocr_text) -join ' '
            if ($before -notmatch '(?i)\b2\s+APPLES\b' -or $after -notmatch '(?i)\b5\s+APPLES\b') {throw "OCR missed a numeric chart label or associated it with the wrong phase: $Name"}
        }
        if (@(Get-ChildItem (Join-Path $out 'frames') -File -Filter '*.jpg').Count -lt 1) {throw "No JPEG evidence: $Name"}
        Write-Output "Verified output files, JSON, Russian UTF-8 TXT, and preserved input: $Name"
    }
    Check-Clip 'chart-silent.mp4' $true
    if($Spoken) {foreach($speech in $manifest.speech) {Check-Clip "chart-spoken-$($speech.lang).mp4" $true}}
    if($Boundary) {Check-Clip 'duration-1800.mp4' $true; Check-Clip 'duration-1801.mp4' $false}
    Write-Output "Results: $outBase"
} finally { Pop-Location }
