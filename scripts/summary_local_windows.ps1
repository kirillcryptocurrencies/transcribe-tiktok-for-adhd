# Dot-source this file. Starts an authenticated loopback router only; model loads on first request.
$script:ReadTokSummaryRoot = Split-Path -Parent $PSScriptRoot

function Start-ReadTokSummary {
    [CmdletBinding()]param([ValidateRange(1,12)][int]$Threads=4, [ValidateRange(5,600)][int]$IdleSeconds=45, [ValidateSet('CPU','Vulkan')][string]$Backend='CPU')
    $ErrorActionPreference='Stop'
    $root=$script:ReadTokSummaryRoot
    $server=Join-Path $root 'tools\vision_bin\llama-server.exe'
    $backendArgs=' --device none --gpu-layers 0'
    if($Backend -eq 'Vulkan'){
        $runtime=Join-Path $root 'tools\text_local\summary_vulkan'
        $server=Join-Path $runtime 'llama-server.exe'
        $backendDll=Join-Path $runtime 'ggml-vulkan.dll'
        if(-not [IO.File]::Exists($backendDll) -or (Get-FileHash -LiteralPath $backendDll -Algorithm SHA256).Hash -ne '4FAD14A1C3E895F9E68393E4AD22C3C788BA2271FC90ED2900F1678007E4B43B'){throw 'Run scripts/summary_setup_vulkan_windows.ps1 to install the pinned Vulkan backend.'}
        # Do not silently use an unrelated GPU. Auto fit leaves margin for desktop graphics.
        $backendArgs=' --device Vulkan0 --fit on --fit-target 2048 --gpu-layers auto'
    }
    $weights=Join-Path $root 'models\summary\Qwen3.5-4B-Q4_K_M.gguf'
    $preset=Join-Path $root 'scripts\summary_model.ini'
    if(-not [IO.File]::Exists($server) -or -not [IO.File]::Exists($weights) -or (Get-Item -LiteralPath $weights).Length -ne 3032091584){throw 'Run scripts/summary_setup_windows.ps1 first.'}
    if((Get-FileHash -LiteralPath $server -Algorithm SHA256).Hash -ne 'DF8B665D05422B15E158BACF0C52E3743CDCA72AF9D8453A4FA7E404B15FDC68'){throw 'Unexpected llama-server.exe. Restore the pinned b13885 runtime.'}
    # Kill the whole private router/worker tree even if the launcher window is closed.
    if(-not ('ReadTok.Job' -as [type])){
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.ComponentModel;
namespace ReadTok {
public static class Job {
 [StructLayout(LayoutKind.Sequential)] struct Basic {
   public long ProcessTime,JobTime; public uint Flags; public UIntPtr MinWS,MaxWS;
   public uint ActiveLimit; public UIntPtr Affinity; public uint Priority,Scheduling;
 }
 [StructLayout(LayoutKind.Sequential)] struct Extended {
   public Basic Basic; public ulong R,W,O,RBytes,WBytes,OBytes;
   public UIntPtr ProcessMem,JobMem,PeakProcessMem,PeakJobMem;
 }
 [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)] static extern IntPtr CreateJobObject(IntPtr a,string n);
 [DllImport("kernel32.dll",SetLastError=true)] static extern bool SetInformationJobObject(IntPtr h,int cls,ref Extended data,uint sz);
 [DllImport("kernel32.dll",SetLastError=true)] static extern bool AssignProcessToJobObject(IntPtr h,IntPtr p);
 [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
 public static IntPtr Bind(IntPtr process) {
   var h=CreateJobObject(IntPtr.Zero,null); if(h==IntPtr.Zero) throw new Win32Exception();
   var x=new Extended(); x.Basic.Flags=0x2000;
   if(!SetInformationJobObject(h,9,ref x,(uint)Marshal.SizeOf(typeof(Extended))) || !AssignProcessToJobObject(h,process)){
      int code=Marshal.GetLastWin32Error(); CloseHandle(h); throw new Win32Exception(code);
   }
   return h;
 }
}
}
"@
    }
    $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
    try{$listener.Start();$port=$listener.LocalEndpoint.Port}finally{$listener.Stop()}
    $base="http://127.0.0.1:$port"
    $key=([Guid]::NewGuid().ToString('N')+[Guid]::NewGuid().ToString('N'))
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.UseShellExecute=$false; $info.CreateNoWindow=$true
    $info.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden
    $info.FileName=$server; $info.WorkingDirectory=$root
    $info.Arguments='--models-preset "'+$preset+'" --host 127.0.0.1 --port '+$port+' --offline --models-max 1 --no-ui --no-slots --cors-origins localhost --log-disable -c 8192 -np 1 -t '+$Threads+' -tb '+$Threads+' --reasoning off --no-mmproj --no-warmup --sleep-idle-seconds '+$IdleSeconds+$backendArgs
    $info.EnvironmentVariables.Clear()
    foreach($name in 'SystemRoot','WINDIR','TEMP','TMP','NUMBER_OF_PROCESSORS','PROCESSOR_ARCHITECTURE'){
        $v=[Environment]::GetEnvironmentVariable($name,'Process')
        if($v){$info.EnvironmentVariables[$name]=$v}
    }
    $info.EnvironmentVariables['PATH']=(Split-Path -Parent $server)+';'+[Environment]::SystemDirectory
    $cache=Join-Path $root '.cache\summary-llama'
    [IO.Directory]::CreateDirectory($cache)|Out-Null
    $info.EnvironmentVariables['LLAMA_CACHE']=$cache
    $info.EnvironmentVariables['LLAMA_API_KEY']=$key
    $proc=$null; $job=[IntPtr]::Zero
    try {
        $proc=[Diagnostics.Process]::Start($info)
        $job=[ReadTok.Job]::Bind($proc.Handle)
        for($i=0;$i -lt 100;$i++){
            if($proc.HasExited){throw "Local summary router exited ($($proc.ExitCode))."}
            try{
                $request=[Net.HttpWebRequest]::Create("$base/v1/models")
                $request.Proxy=$null; $request.Timeout=750; $request.Headers['Authorization']='Bearer '+$key
                $response=$request.GetResponse()
                try{
                    $reader=[IO.StreamReader]::new($response.GetResponseStream()); try{$reply=$reader.ReadToEnd()|ConvertFrom-Json}finally{$reader.Dispose()}
                    if(@($reply.data|ForEach-Object {$_.id}) -contains 'readtok-summary'){
                        return [pscustomobject]@{BaseUrl="$base/v1";Model='readtok-summary';ApiKey=$key;Process=$proc;Job=$job}
                    }
                }finally{$response.Close()}
            }catch [Net.WebException]{if($_.Exception.Response){$_.Exception.Response.Close()}}
            Start-Sleep -Milliseconds 100
        }
        throw 'Local summary router did not become ready.'
    }catch{
        if($job -ne [IntPtr]::Zero){[ReadTok.Job]::CloseHandle($job)|Out-Null}
        if($proc){try{if(-not $proc.HasExited){$proc.Kill()}}finally{$proc.Dispose()}}
        throw
    }
}
function Stop-ReadTokSummary {
    [CmdletBinding()]param([Parameter(Mandatory)]$Session)
    if($Session.Job -ne [IntPtr]::Zero){[ReadTok.Job]::CloseHandle($Session.Job)|Out-Null; $Session.Job=[IntPtr]::Zero}
    if($Session.Process){try{$Session.Process.WaitForExit(3000)|Out-Null}finally{$Session.Process.Dispose();$Session.Process=$null}}
    $Session.ApiKey=$null
}
