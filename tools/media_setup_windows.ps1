# Installs local Windows x64 binaries without modifying system PATH or configuration.
[CmdletBinding()]param()
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
$dest=Join-Path $PSScriptRoot 'media_bin'
New-Item -ItemType Directory -Force -Path $dest | Out-Null
$tmp=Join-Path ([IO.Path]::GetTempPath()) ('ttfa-media-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
function Fetch($url, $file) {
    & curl.exe --fail --location --silent --show-error --retry 1 --max-time 180 --output $file $url
    if($LASTEXITCODE -ne 0){throw "Download failed: $url"}
}
function Check($file, $digest) {
    if($digest -notmatch '^[A-Fa-f0-9]{64}$' -or (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $digest){throw "SHA256 mismatch: $file"}
}
try {
    # FFmpeg.org links to Gyan as a Windows binary distributor.
    $archive=Join-Path $tmp 'ffmpeg.zip'
    # Pinned GitHub release assets, checked against each release's published SHA-256.
    Fetch 'https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip' $archive
    Check $archive 'b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip=[IO.Compression.ZipFile]::OpenRead($archive)
    try{
       foreach($name in @('ffmpeg.exe','ffprobe.exe')){
          $entries=@($zip.Entries|Where-Object {$_.FullName -like "*/bin/$name"})
          if($entries.Count -ne 1){throw "Unexpected archive entries for $name"}
          [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0],(Join-Path $dest $name),$true)
       }
    }finally{$zip.Dispose()}
    $exe=Join-Path $tmp 'yt-dlp.exe'
    Fetch 'https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp.exe' $exe
    Check $exe '4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6'
    Copy-Item -LiteralPath $exe -Destination (Join-Path $dest 'yt-dlp.exe') -Force
    Get-ChildItem -LiteralPath $dest -Filter '*.exe'|Get-FileHash -Algorithm SHA256|Format-Table -AutoSize
} finally {
    # Only the three fixed download artifacts and their checksum files can be removed.
    foreach($name in @('ffmpeg.zip','ffmpeg.sha256','yt-dlp.exe','SHA2-256SUMS')){
        $file=Join-Path $tmp $name
        if(Test-Path -LiteralPath $file){Remove-Item -LiteralPath $file -Force}
    }
    if((Get-ChildItem -LiteralPath $tmp -Force|Measure-Object).Count -eq 0){[IO.Directory]::Delete($tmp)}
}
