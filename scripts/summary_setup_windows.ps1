# Windows-only. Installs the pinned text GGUF and (only if missing) the shared, pinned CPU runtime.
[CmdletBinding()]param()
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$weights=Join-Path $root 'models\summary'
$runtime=Join-Path $root 'tools\vision_bin'
$cache=Join-Path $root '.cache\summary-setup'
foreach($dir in @($weights,$cache)){[IO.Directory]::CreateDirectory($dir)|Out-Null}
function Get-VerifiedReadTokAsset([string]$Url,[string]$File,[long]$Length,[string]$Hash) {
    if(Test-Path -LiteralPath $File){
        if((Get-Item -LiteralPath $File).Length -eq $Length -and (Get-FileHash -LiteralPath $File).Hash -eq $Hash){return}
        throw "Existing file did not match the pinned release. Move it aside before retrying: $File"
    }
    $part="$File.part"
    if(-not (Test-Path -LiteralPath $part) -or (Get-Item -LiteralPath $part).Length -ne $Length){
        & curl.exe -fSL --retry 2 --connect-timeout 15 --max-time 3600 -C - -o $part $Url
        if($LASTEXITCODE -ne 0){throw "Download interrupted ($LASTEXITCODE). Rerun to resume."}
    }
    if((Get-Item -LiteralPath $part).Length -ne $Length -or (Get-FileHash -LiteralPath $part).Hash -ne $Hash){
        throw "Unverified download. Delete the partial file before retrying: $part"
    }
    Move-Item -LiteralPath $part -Destination $File
}
$exe=Join-Path $runtime 'llama-server.exe'
$exeHash='DF8B665D05422B15E158BACF0C52E3743CDCA72AF9D8453A4FA7E404B15FDC68'
if(-not (Test-Path -LiteralPath $exe)){
    $zipName='llama-b13885-bin-win-cpu-x64.zip'
    $zip=Join-Path $cache $zipName
    Get-VerifiedReadTokAsset "https://github.com/ggml-org/llama.cpp/releases/download/b13885/$zipName" $zip 27843962 '091f14f536c09b9280e18d5016552398a2a7c46ff41aa3722dd2ab0b29fc84ad'
    if((Test-Path -LiteralPath $runtime) -and @(Get-ChildItem -LiteralPath $runtime -Force).Count -gt 0){throw 'Shared llama.cpp directory is not empty. Refusing to overwrite an existing runtime.'}
    [IO.Directory]::CreateDirectory($runtime)|Out-Null
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $arc=[IO.Compression.ZipFile]::OpenRead($zip)
    try{
       foreach($entry in $arc.Entries){
          $target=[IO.Path]::GetFullPath([IO.Path]::Combine($runtime,$entry.FullName))
          if(-not $target.StartsWith($runtime+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Invalid runtime archive path.'}
       }
    }finally{$arc.Dispose()}
    Expand-Archive -LiteralPath $zip -DestinationPath $runtime
}
if((Get-FileHash -LiteralPath $exe).Hash -ne $exeHash){throw 'Unexpected shared llama.cpp build; existing runtime has not been overwritten.'}
$revision='8d43d974efc48399cb58957ad49c8b26bf5a109c'
$file='Qwen3.5-4B-Q4_K_M.gguf'
Get-VerifiedReadTokAsset "https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF/resolve/$revision/$($file)?download=true" (Join-Path $weights $file) 3032091584 '217002fa8008ef4fc6d548353a3aebef055a96e6ff8e0e2c0953ef8254a89c14'
Write-Output 'Verified. The optional local summary model is installed; no service has been started.'
