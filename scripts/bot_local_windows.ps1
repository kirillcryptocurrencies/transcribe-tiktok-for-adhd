# Run the private bot interactively. Secrets stay in this process only.
[CmdletBinding()]
param(
    [string]$Binary,
    [switch]$UseLocalSystemProxy,
    [switch]$NoLocalSummary,
    [ValidateSet("CPU","Vulkan")][string]$SummaryBackend = "CPU",
    [switch]$Check
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Binary) {
    $Binary = Join-Path $root 'target\debug\transcribe-tiktok-for-adhd.exe'
}
$Binary = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Binary)
if (-not [IO.File]::Exists($Binary)) {
    throw 'Build the analyzer first (cargo build --locked) or specify -Binary.'
}

function Get-LocalSystemProxy {
    $settings = Get-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings' -ErrorAction SilentlyContinue
    if (-not $settings.ProxyEnable -or -not $settings.ProxyServer) { return $null }
    $raw = [string]$settings.ProxyServer
    if ($raw.Contains('=')) {
        $mapping = @{}
        foreach ($part in $raw.Split(';')) {
            if ($part -match '^\s*(https?)=(.+)$') { $mapping[$Matches[1]] = $Matches[2].Trim() }
        }
        $raw = $mapping['https']
        if (-not $raw) { $raw = $mapping['http'] }
    }
    # Never infer remote proxy URLs or forward credentials to an arbitrary host.
    if ($raw -match '^(?:http://)?(?:127\.0\.0\.1|localhost):([0-9]{1,5})$') {
        $port = [int]$Matches[1]
        if ($port -ge 1 -and $port -le 65535) { return ('http://127.0.0.1:' + $port) }
    }
    return $null
}

$proxy = $null
if ($UseLocalSystemProxy) {
    $proxy = Get-LocalSystemProxy
    if (-not $proxy) { throw 'No supported local HTTP system proxy is enabled. Omit -UseLocalSystemProxy or set HTTPS_PROXY explicitly.' }
}
$summaryScript = Join-Path $root "scripts\summary_local_windows.ps1"
$summaryModel = Join-Path $root "models\summary\Qwen3.5-4B-Q4_K_M.gguf"
$localSummaryReady = [IO.File]::Exists($summaryScript) -and [IO.File]::Exists($summaryModel)
if ($Check) {
    Write-Host ('Binary: ' + $Binary)
    if ($proxy) { Write-Host 'Local system HTTP proxy detected.' }
    else { Write-Host 'Using ordinary environment proxy configuration, if present.' }
    Write-Host ("Local summary model installed: " + $localSummaryReady)
    Write-Host ("Requested summary backend: " + $SummaryBackend)
    Write-Host 'No token requested; no bot started.'
    return
}

$names = @('TELEGRAM_BOT_TOKEN','TELEGRAM_ALLOWED_USER_ID','HTTPS_PROXY','HTTP_PROXY','NO_PROXY','SUMMARY_API_BASE','SUMMARY_MODEL','SUMMARY_API_KEY')
$previous = @{}
foreach ($name in $names) { $previous[$name] = [Environment]::GetEnvironmentVariable($name,'Process') }

$summaryService = $null
Push-Location -LiteralPath $root
try {
    if (-not $env:TELEGRAM_BOT_TOKEN) {
        $secret = Read-Host 'Paste BotFather token (hidden)' -AsSecureString
        $ptr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secret)
        try { $env:TELEGRAM_BOT_TOKEN = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr).Trim() }
        finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr); $secret.Dispose() }
    }
    if ($env:TELEGRAM_BOT_TOKEN -notmatch '^[0-9]+:[A-Za-z0-9_-]+$') { throw 'Invalid Telegram token format.' }
    if (-not $env:TELEGRAM_ALLOWED_USER_ID) {
        $env:TELEGRAM_ALLOWED_USER_ID = (Read-Host 'Your own numeric Telegram user ID').Trim()
    }
    if ($env:TELEGRAM_ALLOWED_USER_ID -notmatch '^[1-9][0-9]{0,18}$') { throw 'Invalid Telegram user ID.' }
    if ($proxy) {
        $env:HTTPS_PROXY = $proxy
        $env:HTTP_PROXY = $proxy
    }
    $env:NO_PROXY = (($env:NO_PROXY -split ',' | Where-Object { $_ }) + @('localhost','127.0.0.1','::1') | Select-Object -Unique) -join ','
    if (-not $NoLocalSummary -and -not $env:SUMMARY_API_BASE -and $localSummaryReady) {
        try {
            . $summaryScript
            try { $summaryService = Start-ReadTokSummary -Backend $SummaryBackend }
            catch {
                if ($SummaryBackend -ne "Vulkan") { throw }
                Write-Warning "Vulkan startup failed; trying CPU."
                $summaryService = Start-ReadTokSummary -Backend CPU
            }
            $env:SUMMARY_API_BASE = $summaryService.BaseUrl
            $env:SUMMARY_MODEL = $summaryService.Model
            $env:SUMMARY_API_KEY = $summaryService.ApiKey
            Write-Host "Local summary service ready."
        } catch { Write-Warning "Local summary service unavailable. Original transcript mode remains available." }
    }
    Write-Host 'Starting ReadTok in private mode. Keep this window open.'
    & $Binary bot
    if ($LASTEXITCODE -ne 0) { throw ('Bot exited with code ' + $LASTEXITCODE) }
}
finally {
    if ($summaryService) { try { Stop-ReadTokSummary $summaryService } catch { Write-Warning "Could not stop local summary service cleanly." } }
    foreach ($name in $names) {
        [Environment]::SetEnvironmentVariable($name,$previous[$name],'Process')
    }
    Pop-Location
}
