# Run in iced-demo after building both release configurations.
$ErrorActionPreference='Stop'
foreach ($mode in 'gpu','eco') {
    $flags = @('build','--locked','--release','--bin','arcanix-gallery')
    if ($mode -eq 'eco') { $flags += @('--no-default-features','--features','software') }
    & cargo @flags
    if ($LASTEXITCODE -ne 0) { throw "Release build failed for $mode" }
    Copy-Item target/release/arcanix-gallery.exe "target/release/arcanix-$mode.exe"
}
$root=(Resolve-Path target).Path
$timer=[Diagnostics.Stopwatch]::StartNew()
$writer=[IO.StreamWriter]::new((Join-Path $root 'windows-idle.csv'))
$writer.WriteLine('ms,renderer,working_set_bytes,peak_bytes,cpu_ms')
$apps=@{}
try{
foreach($mode in 'gpu','eco'){
$apps[$mode]=Start-Process -FilePath ".\target\release\arcanix-$mode.exe" -WindowStyle Hidden -PassThru -RedirectStandardError "target/$mode-run.log"
}
while($timer.ElapsedMilliseconds -lt 305000){
foreach($mode in 'gpu','eco'){
$p=$apps[$mode];$p.Refresh()
if($p.HasExited){throw "Unexpected exit $mode"}
$writer.WriteLine("$($timer.ElapsedMilliseconds),$mode,$($p.WorkingSet64),$($p.PeakWorkingSet64),$([int]$p.TotalProcessorTime.TotalMilliseconds)")
}
[Threading.Thread]::Sleep(4)
}
}finally{
$writer.Dispose()
foreach($p in $apps.Values){if(!$p.HasExited){$null=$p.CloseMainWindow();if(!$p.WaitForExit(3000)){$p.Kill()}}}
}
Get-Content target/windows-idle.csv -Tail 2
