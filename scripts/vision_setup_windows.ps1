# No administrator rights or global install required. No model or binary is tracked in git.
[CmdletBinding()]param()
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$runtime=Join-Path $root 'tools\vision_bin';$weights=Join-Path $root 'models\vision'
[IO.Directory]::CreateDirectory($runtime)|Out-Null;[IO.Directory]::CreateDirectory($weights)|Out-Null
function Get-Verified([string]$Url,[string]$File,[long]$Length,[string]$Hash){
    if([IO.File]::Exists($File) -and (Get-Item -LiteralPath $File).Length -eq $Length -and (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash -eq $Hash){return}
    $part=$File+'.part'
    & curl.exe -fsSL --connect-timeout 12 --max-time 600 --retry 1 --output $part $Url
    if($LASTEXITCODE -ne 0){throw "Download failed ($LASTEXITCODE): $Url"}
    if((Get-Item -LiteralPath $part).Length -ne $Length -or (Get-FileHash -LiteralPath $part -Algorithm SHA256).Hash -ne $Hash){throw "Checksum or size mismatch: $part"}
    Move-Item -Force -LiteralPath $part -Destination $File
}
$revision='1c0b5292de5ccd62235595d1557c0d70d46c3d9d'
$hf="https://huggingface.co/ggml-org/Qwen3.5-0.8B-GGUF/resolve/$revision"
$q='Qwen3.5-0.8B-Q4_0.gguf';$v='mmproj-Qwen3.5-0.8B-Q8_0.gguf'
Get-Verified "$hf/${q}?download=true" (Join-Path $weights $q) 563036064 '57d1997790d1744fba5b40a7317df71ea5e2acee28c47e78f0cce39c0703f8cf'
Get-Verified "$hf/${v}?download=true" (Join-Path $weights $v) 115923616 '6c956be1be0cedf25f0c0452c0ec3d084608a5207ffca064f28ced88ace4d84d'
$zipname='llama-b13885-bin-win-cpu-x64.zip';$zip=Join-Path $runtime $zipname
Get-Verified "https://github.com/ggml-org/llama.cpp/releases/download/b13885/$zipname" $zip 27843962 '091f14f536c09b9280e18d5016552398a2a7c46ff41aa3722dd2ab0b29fc84ad'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$arc=[IO.Compression.ZipFile]::OpenRead($zip)
try{
    foreach($entry in $arc.Entries){
        $target=[IO.Path]::GetFullPath([IO.Path]::Combine($runtime,$entry.FullName))
        if(-not $target.StartsWith($runtime+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Invalid archive entry'}
    }
}finally{$arc.Dispose()}
Expand-Archive -LiteralPath $zip -DestinationPath $runtime -Force
if(-not [IO.File]::Exists((Join-Path $runtime 'llama-server.exe'))){throw 'Runtime executable missing'}
Write-Output 'Verified. Local vision is ready; nothing is running in the background.'
