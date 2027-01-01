# Start a temporary loopback-only VLM for one local CLI analysis (or a bot session).
[CmdletBinding()]
param(
  [Parameter(Mandatory)][ValidateSet('analyze','bot')][string]$Mode,
  [string]$InputFile,
  [string]$OutputDir,
  [switch]$Full,
  [ValidateRange(1,16)][int]$Threads=4
)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$server=Join-Path $root 'tools\vision_bin\llama-server.exe'
$model=Join-Path $root 'models\vision\Qwen3.5-0.8B-Q4_0.gguf'
$projector=Join-Path $root 'models\vision\mmproj-Qwen3.5-0.8B-Q8_0.gguf'
foreach($file in @($server,$model,$projector)){ if(-not [IO.File]::Exists($file)){throw 'Run scripts/vision_setup_windows.ps1 first.'} }
if($Mode -eq 'analyze' -and (-not $InputFile -or -not $OutputDir)){throw 'analyze requires -InputFile and -OutputDir (a new directory).'}
if($Mode -eq 'bot' -and ((-not $env:TELEGRAM_BOT_TOKEN) -or ($env:TELEGRAM_ALLOWED_USER_ID -notmatch '^[1-9][0-9]*$'))){throw 'Set TELEGRAM_BOT_TOKEN and one positive TELEGRAM_ALLOWED_USER_ID before running bot.'}
$socket=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
try{$socket.Start();$port=$socket.LocalEndpoint.Port}finally{$socket.Stop()}
$base="http://127.0.0.1:$port"
$prev=@{};foreach($n in @('TTA_VISION_ENDPOINT','TTA_VISION_MODEL','TTA_VISION_API_KEY')){$prev[$n]=[Environment]::GetEnvironmentVariable($n,'Process')}
$proc=$null
Push-Location -LiteralPath $root
try {
    # Quote paths ourselves because Start-Process joins its argument array on Windows.
    $argsLine='-m "'+$model+'" --mmproj "'+$projector+'" --host 127.0.0.1 --port '+$port+' --alias qwen-vision -t '+$Threads+' -c 4096 -np 1 --reasoning off --image-min-tokens 1024 --image-max-tokens 1024 --cors-origins localhost --temp 0 --no-warmup'
    # The VLM does not need Telegram, provider credentials, HTTP proxy settings or user config.
    $start=[Diagnostics.ProcessStartInfo]::new();$start.FileName=$server;$start.Arguments=$argsLine
    $start.WorkingDirectory=Split-Path -Parent $server;$start.UseShellExecute=$false
    $start.CreateNoWindow=$true;$start.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden
    $start.EnvironmentVariables.Clear()
    foreach($n in @('SystemRoot','WINDIR','TEMP','TMP','NUMBER_OF_PROCESSORS','PROCESSOR_ARCHITECTURE')){
        $val=[Environment]::GetEnvironmentVariable($n,'Process');if($val){$start.EnvironmentVariables[$n]=$val}
    }
    $start.EnvironmentVariables['PATH']=(Split-Path -Parent $server)+';'+[Environment]::SystemDirectory
    $proc=[Diagnostics.Process]::Start($start)
    $ready=$false
    for($i=0;$i -lt 100;$i++){
        if($proc.HasExited){throw 'Local vision server exited before startup.'}
        try{$r=Invoke-RestMethod -Uri "$base/health" -TimeoutSec 1; if($r.status -eq 'ok'){$ready=$true;break}}catch{}
        Start-Sleep -Milliseconds 400
    }
    if(-not $ready){throw 'Local vision server startup timed out.'}
    $env:TTA_VISION_ENDPOINT="$base/v1/chat/completions";$env:TTA_VISION_MODEL='qwen-vision'
    [Environment]::SetEnvironmentVariable('TTA_VISION_API_KEY',$null,'Process')
    if($Mode -eq 'analyze'){
        if($Full){ & cargo run --locked --offline -- analyze $InputFile --output $OutputDir --full }
        else{ & cargo run --locked --offline -- analyze $InputFile --output $OutputDir --frames }
    }
    else{ & cargo run --locked --offline -- bot }
    if($LASTEXITCODE -ne 0){throw "Analyzer exit code: $LASTEXITCODE"}
}
finally {
    if($proc){try{if(-not $proc.HasExited){$proc.Kill();$proc.WaitForExit(5000)|Out-Null}}finally{$proc.Dispose()}}
    foreach($n in $prev.Keys){[Environment]::SetEnvironmentVariable($n,$prev[$n],'Process')}
    Pop-Location
}
