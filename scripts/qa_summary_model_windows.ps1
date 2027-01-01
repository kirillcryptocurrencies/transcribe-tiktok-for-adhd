# Reproducible, offline benchmark. Only invented passages are sent to the loopback server.
[CmdletBinding()]param([ValidateRange(1,12)][int]$Threads=4,[ValidateSet('CPU','Vulkan')][string]$Backend='CPU',[switch]$Long)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'summary_local_windows.ps1')
function Invoke-LocalSummaryHttp([string]$Uri,[string]$Token,[string]$Body){
    $request=[Net.HttpWebRequest]::Create($Uri)
    $request.Proxy=$null; $request.AllowAutoRedirect=$false; $request.Timeout=180000
    if($Token){$request.Headers['Authorization']='Bearer '+$Token}
    if($Body){
        $request.Method='POST'; $request.ContentType='application/json; charset=utf-8'
        $bytes=[Text.Encoding]::UTF8.GetBytes($Body); $request.ContentLength=$bytes.Length
        $stream=$request.GetRequestStream(); try{$stream.Write($bytes,0,$bytes.Length)}finally{$stream.Dispose()}
    }
    $response=$request.GetResponse()
    try{$reader=[IO.StreamReader]::new($response.GetResponseStream());try{return ($reader.ReadToEnd()|ConvertFrom-Json)}finally{$reader.Dispose()}}finally{$response.Close()}
}
$cases=@(
    @{Name='English';Text='The library reopened the attic, not the basement. Staff spent 40 dollars on a lamp. On Saturday visitors may enter the attic in groups of six. Next month the staff will decide whether to keep it open.'},
    @{Name='Russian';Text='У нас в мастерской не сломался принтер. Мы закрылись на три дня, потому что протекла крыша. Пока заказы можно забирать в соседнем киоске. Дату возобновления печати обещают уточнить завтра.'}
)
$priorEncoding=[Console]::OutputEncoding
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
if($Long){
    $longText=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'qa_summary_long_fixture.txt') -Encoding UTF8 -Raw
    $cases+=@{Name='LongSynthetic';Text=$longText}
}
$clock=[Diagnostics.Stopwatch]::StartNew()
$svc=Start-ReadTokSummary -Threads $Threads -IdleSeconds 5 -Backend $Backend
try{
    $readyMs=$clock.ElapsedMilliseconds
    $routerPid=$svc.Process.Id
    function WorkerMemory {
        $kids=@(Get-CimInstance Win32_Process -Filter "ParentProcessId = $routerPid AND Name = 'llama-server.exe'" | Select-Object -ExpandProperty ProcessId)
        if($kids.Count){$mem=(Get-Process -Id $kids | Measure-Object WorkingSet64 -Sum).Sum;return [long]($mem/1MB)} else {return 0}
    }
    function DedicatedMemory {
        if($Backend -ne 'Vulkan'){return $null}
        try{
            $kids=@(Get-CimInstance Win32_Process -Filter "ParentProcessId = $routerPid AND Name = 'llama-server.exe'" | Select-Object -ExpandProperty ProcessId)
            if(-not $kids.Count){return 0}
            $rows=@(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -ErrorAction Stop)
            $sum=0L
            foreach($kid in $kids){$sum+=($rows|Where-Object Name -like "pid_${kid}_*"|Measure-Object -Property DedicatedUsage -Sum).Sum}
            return [long]($sum/1MB)
        }catch{return $null}
    }
    $initial=WorkerMemory;$initialDedicated=DedicatedMemory
    # In some llama.cpp versions public model metadata is accessible. Private generation must reject unauthenticated callers.
    $authRejected=$false
    try{Invoke-LocalSummaryHttp ($svc.BaseUrl+'/chat/completions') '' '{}'|Out-Null}
    catch [Net.WebException]{$response=$_.Exception.Response; if($response){$authRejected=([int]$response.StatusCode -eq 401);$response.Close()}else{throw}}
    if(-not $authRejected){throw 'Unauthenticated generation was not rejected by the loopback router.'}
    $results=@()
    foreach($case in $cases){
        $payload=@{model=$svc.Model;temperature=0;seed=1;max_tokens=192;messages=@(
            @{role='system';content='Ты редактор. Напиши выжимку на русском в 1-3 предложениях, сохрани тему, важные факты, отрицания и числа. Не выдумывай и не давай советов. Только выжимка.'},
            @{role='user';content=$case.Text}
        )}|ConvertTo-Json -Depth 7 -Compress
        $watch=[Diagnostics.Stopwatch]::StartNew()
        $answer=Invoke-LocalSummaryHttp ($svc.BaseUrl+'/chat/completions') $svc.ApiKey $payload
        $results+=@{case=$case.Name;time_ms=$watch.ElapsedMilliseconds;input_tokens=$answer.usage.prompt_tokens;output_tokens=$answer.usage.completion_tokens;summary=$answer.choices[0].message.content}
    }
    $peak=WorkerMemory;$peakDedicated=DedicatedMemory
    Start-Sleep -Seconds 10
    $idle=WorkerMemory;$idleDedicated=DedicatedMemory
    @{backend=$Backend;router_start_ms=$readyMs;auth_401=$authRejected;initial_worker_mb=$initial;worker_mb_after=$peak;worker_mb_idle=$idle;worker_gpu_dedicated_mib_initial=$initialDedicated;worker_gpu_dedicated_mib_after=$peakDedicated;worker_gpu_dedicated_mib_idle=$idleDedicated;results=$results}|ConvertTo-Json -Depth 6
}finally{Stop-ReadTokSummary $svc; [Console]::OutputEncoding=$priorEncoding}
