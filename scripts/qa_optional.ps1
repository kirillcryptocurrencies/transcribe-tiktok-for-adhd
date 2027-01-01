# Regression check for transcript-only defaults and independently requested results.
[CmdletBinding()]
param([string]$InputFile = '.\data\qa\demo\chart-spoken-en.mp4')
$ErrorActionPreference='Stop'
if ($env:TTA_VISION_ENDPOINT -or $env:TEXT_API_BASE -or $env:TTA_VISION_API_KEY -or $env:TEXT_API_KEY) {
    throw 'Run this test without configured external providers.'
}
$root = Split-Path -Parent $PSScriptRoot
$inputPath = (Resolve-Path -LiteralPath $InputFile).Path
$hash = (Get-FileHash -LiteralPath $inputPath -Algorithm SHA256).Hash
$base = Join-Path (Join-Path $root 'data/qa') ('optional-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($base)
$cases = @(
    @{Name='default';Flags=@();Translation=$false;Summary=$false;Frames=$false},
    @{Name='translate';Flags=@('--translate');Translation=$true;Summary=$false;Frames=$false},
    @{Name='summary';Flags=@('--summary');Translation=$false;Summary=$true;Frames=$false},
    @{Name='frames';Flags=@('--frames');Translation=$false;Summary=$false;Frames=$true},
    @{Name='full';Flags=@('--full');Translation=$true;Summary=$true;Frames=$true}
)
Push-Location -LiteralPath $root
try {
    foreach ($case in $cases) {
        $out = Join-Path $base $case.Name
        $flags = $case.Flags
        & cargo run --locked --offline -- analyze $inputPath --output $out @flags
        if ($LASTEXITCODE -ne 0) { throw "Failed: $($case.Name)" }
        $original = Join-Path $out 'transcript_original.txt'
        if (!(Test-Path -LiteralPath $original -PathType Leaf)) { throw "Missing original transcript ($($case.Name))" }
        $text = [IO.File]::ReadAllText($original,[Text.UTF8Encoding]::new($false,$true))
        if ($text -notmatch '(?i)apples') { throw "Unexpected source transcript ($($case.Name))" }
        if ($case.Name -eq 'default' -and @(Get-ChildItem -LiteralPath $out -Force).Count -ne 1) {
            throw 'Default mode must not produce additional artifacts.'
        }
        $ru = Test-Path -LiteralPath (Join-Path $out 'transcript.txt') -PathType Leaf
        $summary = Test-Path -LiteralPath (Join-Path $out 'summary.txt') -PathType Leaf
        $scenes = Test-Path -LiteralPath (Join-Path $out 'scenes.txt') -PathType Leaf
        $frames = Test-Path -LiteralPath (Join-Path $out 'frames') -PathType Container
        if ($ru -ne $case.Translation -or $summary -ne $case.Summary -or
            $scenes -ne $case.Frames -or $frames -ne $case.Frames) {
            throw "Unexpected output for $($case.Name): translation=$ru summary=$summary scenes=$scenes frames=$frames"
        }
        if ($case.Frames -and @(Get-ChildItem (Join-Path $out 'frames') -File -Filter '*.jpg').Count -eq 0) {
            throw "Missing image evidence ($($case.Name))"
        }
        if ((Get-FileHash -LiteralPath $inputPath -Algorithm SHA256).Hash -ne $hash) { throw 'Input altered' }
        Write-Output "PASS $($case.Name): only requested outputs"
    }
    Write-Output "Result directory: $base"
} finally { Pop-Location }
