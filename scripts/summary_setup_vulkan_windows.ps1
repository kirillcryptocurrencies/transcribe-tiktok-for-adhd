# Optional accelerator. Does not install or modify drivers, PATH or the CPU runtime.
[CmdletBinding()]param()
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$dir=Join-Path $root 'tools\text_local\summary_vulkan'
[IO.Directory]::CreateDirectory($dir)|Out-Null
if(-not (Test-Path -LiteralPath (Join-Path $env:SystemRoot 'System32\vulkan-1.dll'))){throw 'Vulkan loader is unavailable. Use the CPU version.'}
$name='llama-b13885-bin-win-vulkan-x64.zip'
$zip=Join-Path $dir $name
$hash='2e5159addd8133c7e98eb52a5fd49cba93a4fd72f1a32705f19ff96660644376'
$dll=Join-Path $dir 'ggml-vulkan.dll'
$exe=Join-Path $dir 'llama-server.exe'
if(-not (Test-Path -LiteralPath $zip)){
    $part="$zip.part"
    & curl.exe -fsSL --retry 2 --connect-timeout 15 --max-time 300 --output $part "https://github.com/ggml-org/llama.cpp/releases/download/b13885/$name"
    if($LASTEXITCODE -ne 0){throw 'Portable Vulkan package download failed; CPU setup remains untouched.'}
    if((Get-Item -LiteralPath $part).Length -ne 31268856 -or (Get-FileHash -LiteralPath $part).Hash -ne $hash){throw 'Portable Vulkan package verification failed.'}
    Move-Item -LiteralPath $part -Destination $zip
}
if((Get-Item -LiteralPath $zip).Length -ne 31268856 -or (Get-FileHash -LiteralPath $zip).Hash -ne $hash){throw 'Existing Vulkan archive is not the pinned official build.'}
if(-not ((Test-Path -LiteralPath $exe) -and (Test-Path -LiteralPath $dll))){
    $other=@(Get-ChildItem -LiteralPath $dir -Force|Where-Object {$_.Name -ne $name})
    if($other.Count -gt 0){throw 'Isolated Vulkan runtime directory is not empty. Refusing to overwrite.'}
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $arc=[IO.Compression.ZipFile]::OpenRead($zip)
    try{
       foreach($entry in $arc.Entries){
           $target=[IO.Path]::GetFullPath([IO.Path]::Combine($dir,$entry.FullName))
           if(-not $target.StartsWith($dir+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Invalid Vulkan archive entry path.'}
       }
    }finally{$arc.Dispose()}
    Expand-Archive -LiteralPath $zip -DestinationPath $dir
}
if((Get-FileHash -LiteralPath $exe).Hash -ne 'DF8B665D05422B15E158BACF0C52E3743CDCA72AF9D8453A4FA7E404B15FDC68' -or
   (Get-FileHash -LiteralPath $dll).Hash -ne '4FAD14A1C3E895F9E68393E4AD22C3C788BA2271FC90ED2900F1678007E4B43B'){throw 'Vulkan runtime checksum mismatch.'}
# Only display device metadata. No weights are loaded.
& $exe --list-devices
if($LASTEXITCODE -ne 0){throw 'Vulkan device probe failed. CPU setup remains untouched.'}
Write-Output 'Optional Vulkan runtime verified. No model service is running.'
