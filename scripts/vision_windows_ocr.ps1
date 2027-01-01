# Embedded by the Rust binary, not a downloaded script. JSON paths arrive on stdin.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
[Console]::InputEncoding = New-Object System.Text.UTF8Encoding($false)
# Windows PowerShell 5 returns a JSON array as one pipeline item; do not nest it.
$files = ConvertFrom-Json -InputObject ([Console]::In.ReadToEnd())
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime]
$null = [Windows.Storage.Streams.IRandomAccessStream,Windows.Storage.Streams,ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder,Windows.Graphics.Imaging,ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.SoftwareBitmap,Windows.Graphics.Imaging,ContentType=WindowsRuntime]
$null = [Windows.Media.Ocr.OcrEngine,Windows.Foundation,ContentType=WindowsRuntime]
$null = [Windows.Media.Ocr.OcrResult,Windows.Foundation,ContentType=WindowsRuntime]
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Length -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
} | Select-Object -First 1
function Wait-Result($operation, [Type]$resultType) {
    $task = $asTask.MakeGenericMethod($resultType).Invoke($null, @($operation))
    if (-not $task.Wait(8000)) { throw 'OCR operation timed out' }
    $task.Result
}
$available = @([Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages)
$preferred = $env:TTA_OCR_LANG
function New-Engine([string]$tag) {
    $lang = $available | Where-Object { $_.LanguageTag -eq $tag -or $_.LanguageTag.StartsWith($tag + '-') } | Select-Object -First 1
    if ($lang) { return [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($lang) }
    return $null
}
# Explicit language remains authoritative. Otherwise run English and Russian engines on the same
# bitmap; Russian OCR can turn English glyphs such as "you" into visually similar Cyrillic.
$engines = @{}
if ($preferred -and $preferred -ne 'auto') {
    $engine = New-Engine $preferred
    if (-not $engine) { $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages() }
    if (-not $engine -and $available.Count) { $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($available[0]) }
    if ($engine) { $engines[$engine.RecognizerLanguage.LanguageTag] = $engine }
} else {
    foreach ($lang in @('en','ru')) {
        $engine = New-Engine $lang
        if ($engine) { $engines[$lang] = $engine }
    }
    if (-not $engines.Count) {
        $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
        if (-not $engine -and $available.Count) { $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($available[0]) }
        if ($engine) { $engines[$engine.RecognizerLanguage.LanguageTag] = $engine }
    }
}
if (-not $engines.Count) { throw 'No OCR language pack available' }
# Only language-selection evidence, not a spell checker: never rewrite words or correct numbers.
$enWords = '\b(?:the|a|an|you|your|yours|we|our|they|their|he|she|it|its|is|are|was|were|be|been|being|to|of|in|on|at|for|from|with|as|and|or|but|not|no|if|that|this|these|those|what|when|who|why|where|how|have|has|had|can|could|will|would|should|do|does|did|so|than|then|there|here|more|most|much|about|after|before|every|other|people|them|us|my|me|like|time|know|see|look|think|one|two|three|count|hello|video|gap|test|first|second|last|report|apple|apples)\b'
$ruWords = '\b(?:и|в|во|на|не|но|это|что|как|ты|тебя|тебе|вы|вас|вам|я|мы|они|он|она|оно|кто|где|когда|почему|для|или|если|по|от|до|за|про|при|из|под|над|без|есть|был|была|будет|быть|можно|нужно|тоже|очень|только|который|которые|которое|нет|да|тест|кадр|кадра|привет|яблоко|яблока|яблок|первый|второй|пять|два)\b'
function Evidence([string]$s) {
    $n = [regex]::Matches($s,'\p{L}').Count
    $c = [regex]::Matches($s,'[\u0400-\u045F]').Count
    $l = [regex]::Matches($s,'[A-Za-z]').Count
    # Distinctively Cyrillic glyphs, excluding usual Latin look-alikes (A, B, C, E, K, M, O, P, T, X, y).
    # Case-sensitive lowercase letters like n-shaped Cyrillic "п" need care; guard using entire script ratio.
    $d = [regex]::Matches($s,'[\u0411\u0413\u0414\u0416\u0417\u0418\u0419\u041B\u041F\u0426\u0427\u0428\u0429\u042A\u042B\u042C\u042D\u042E\u042F\u0431\u0433\u0434\u0436\u0437\u0438\u0439\u043B\u043F\u0446\u0447\u0448\u0449\u044A\u044B\u044C\u044D\u044E\u044F\u0401\u0451]').Count
    $e = [regex]::Matches($s,$enWords,[Text.RegularExpressions.RegexOptions]::IgnoreCase).Count
    $r = [regex]::Matches($s,$ruWords,[Text.RegularExpressions.RegexOptions]::IgnoreCase).Count
    @{letters=$n;latin=$l;cyr=$c;distinct=$d;en=$e;ru=$r;ratio=($c/[Math]::Max(1,$n))}
}
function Choose-Language([string]$en, [string]$ru) {
    if ([string]::IsNullOrWhiteSpace($en)){return 'ru'}
    if ([string]::IsNullOrWhiteSpace($ru)){return 'en'}
    $e=Evidence $en; $r=Evidence $ru
    # For long English passages, scattered Cyrillic letters are OCR errors, not a second language.
    if ($r.ratio -lt 0.45) { return 'en' }
    if ($e.en -ge 2 -and $r.ru -lt $e.en -and $r.ratio -lt 0.75) { return 'en' }
    if ($r.ratio -ge 0.8 -and $r.cyr -ge 3 -and (($r.distinct -gt 0) -or ($r.ru -gt 0)) -and $e.en -eq 0) { return 'ru' }
    if ($r.cyr -ge 5 -and $r.ratio -ge 0.5 -and $r.distinct -ge 2 -and ($r.ru -ge 2 -or $e.en -lt 2)) { return 'ru' }
    if ($r.ratio -ge 0.85 -and $r.distinct -ge 3 -and $r.ru -gt 0 -and $r.ru -ge $e.en) {return 'ru'}
    return 'en'
}
function Select-Text($reads) {
    if (-not ($reads.ContainsKey('en') -and $reads.ContainsKey('ru'))) {
        $k = @($reads.Keys)[0]; return ($reads[$k] -join [Environment]::NewLine)
    }
    $en = @($reads['en']); $ru = @($reads['ru'])
    $wholeEn = $en -join [Environment]::NewLine
    $wholeRu = $ru -join [Environment]::NewLine
    $major = Choose-Language $wholeEn $wholeRu
    $wholeEvidenceEn = Evidence $wholeEn; $wholeEvidenceRu = Evidence $wholeRu
    if ($major -eq 'en' -and $wholeEvidenceEn.en -ge 5 -and $wholeEvidenceRu.ratio -lt 0.3) { return $wholeEn }
    # Preserve a bilingual heading or separate bilingual lines, if the engines segment them similarly.
    # Otherwise prefer one whole recognition to avoid duplicating or dropping line fragments.
    if ($en.Count -eq $ru.Count -and $en.Count -gt 1) {
        $compatible = $true
        for($i=0;$i -lt $en.Count;$i++){
            if ([Math]::Abs($en[$i].Length - $ru[$i].Length) -gt [Math]::Max(5,[Math]::Max($en[$i].Length,$ru[$i].Length)*0.4)){ $compatible = $false; break }
        }
        if ($compatible) {
            $lines=@(for($i=0;$i -lt $en.Count;$i++) {
                $lineLang = Choose-Language $en[$i] $ru[$i]
                $e = Evidence $en[$i]; $r = Evidence $ru[$i]
                if ($major -eq 'en' -and $lineLang -eq 'ru' -and ($r.distinct -ge 2 -or ($r.distinct -ge 1 -and $r.cyr -ge 5) -or $r.ru -ge 2)) {$ru[$i]}
                elseif ($major -eq 'ru' -and $lineLang -eq 'en' -and ($r.ratio -lt 0.3 -or $e.en -ge 2)) {$en[$i]}
                elseif ($major -eq 'ru') {$ru[$i]}
                else {$en[$i]}
            })
            return ($lines -join [Environment]::NewLine)
        }
    }
    if ($major -eq 'ru'){return $wholeRu}; return $wholeEn
}
$results = @(foreach ($path in $files) {
    $stream = $null
    $bitmap = $null
    try {
        $file = Wait-Result ([Windows.Storage.StorageFile]::GetFileFromPathAsync([string]$path)) ([Windows.Storage.StorageFile])
        $stream = Wait-Result ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
        $decoder = Wait-Result ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
        if ($decoder.PixelWidth -gt 4096 -or $decoder.PixelHeight -gt 4096) { throw 'Frame too large' }
        $bitmap = Wait-Result ($decoder.GetSoftwareBitmapAsync([Windows.Graphics.Imaging.BitmapPixelFormat]::Bgra8,[Windows.Graphics.Imaging.BitmapAlphaMode]::Ignore)) ([Windows.Graphics.Imaging.SoftwareBitmap])
        $reads = @{}
        foreach ($lang in $engines.Keys) {
            try {
                $recognized = Wait-Result ($engines[$lang].RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
                $reads[$lang] = @($recognized.Lines | ForEach-Object {$_.Text})
            } catch { }
        }
        if (-not $reads.Count) { throw 'OCR failed in available engines' }
        $s = [string](Select-Text $reads)
        @{text = $s.Substring(0,[Math]::Min(4000,$s.Length)); failed = $false}
    } catch { @{text = ''; failed = $true} }
    finally {
        if ($bitmap) { $bitmap.Dispose() }
        if ($stream) { $stream.Dispose() }
    }
})
[Console]::Write((ConvertTo-Json -InputObject $results -Compress))
