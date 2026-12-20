# Windows PowerShell 5.1. All paths are literal. Never invoke release text as code.
$ErrorActionPreference = 'Stop'
$target = $env:VASYAN_TARGET
$staged = $env:VASYAN_STAGED
$expected = $env:VASYAN_HASH
$directory = [IO.Path]::GetDirectoryName($staged)
$ready = [IO.Path]::Combine($directory, 'ready')
$cancel = [IO.Path]::Combine($directory, 'cancel')
$suffix = [Guid]::NewGuid().ToString('N')
$next = $target + '.' + $suffix + '.new'
$backup = $target + '.' + $suffix + '.bak'
$parentExited = $false
$installed = $false
$started = $null

function Test-PackageHash([string]$path) {
    $stream = [IO.File]::OpenRead($path)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $actual = [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '')
        if ($actual -ne $expected) { throw 'Checksum mismatch' }
    } finally {
        $sha.Dispose()
        $stream.Dispose()
    }
}

function Start-Player([bool]$restored) {
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $target
    $info.WorkingDirectory = [IO.Path]::GetDirectoryName($target)
    $info.UseShellExecute = $false
    foreach ($key in @('VASYAN_PARENT','VASYAN_TARGET','VASYAN_STAGED','VASYAN_HASH','VASYAN_RESTORED')) {
        $info.EnvironmentVariables.Remove($key)
    }
    if ($restored) { $info.EnvironmentVariables['VASYAN_RESTORED'] = '1' }
    return [Diagnostics.Process]::Start($info)
}

try {
    $parentProcess = [Diagnostics.Process]::GetProcessById([int]$env:VASYAN_PARENT)
    $null = $parentProcess.Handle
    if (![IO.File]::Exists($target)) { throw 'Missing original' }
    # Prepare on the destination volume. File.Replace needs same-volume files.
    [IO.File]::Copy($staged, $next, $false)
    Test-PackageHash $next
    [IO.File]::WriteAllText($ready, 'ready')
    if (!$parentProcess.WaitForExit(60000)) { throw 'Parent is still running' }
    if (![IO.File]::Exists($ready) -or [IO.File]::Exists($cancel)) { throw 'Cancelled' }
    $parentExited = $true
    Test-PackageHash $next
    [IO.File]::Replace($next, $target, $backup)
    $installed = $true
    Test-PackageHash $target
    $started = Start-Player $false
    # Keep the backup until the new GUI has a real, responsive window.
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 200
        $started.Refresh()
        if ($started.HasExited) { throw 'Startup failed' }
        if ($started.MainWindowHandle -ne [IntPtr]::Zero -and $started.Responding) { break }
        if ($timer.Elapsed.TotalSeconds -ge 30) { throw 'No application window' }
    } while ($true)
    Start-Sleep -Milliseconds 1000
    if ($started.HasExited) { throw 'Startup failed' }
    try { [IO.File]::Delete($backup) } catch { }
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    if ($parentExited) {
        if ($installed -and $null -ne $started -and !$started.HasExited) {
            $started.Kill()
            $null = $started.WaitForExit(5000)
        }
        if ([IO.File]::Exists($backup)) {
            if ([IO.File]::Exists($target)) {
                [IO.File]::Replace($backup, $target, $next)
            } else {
                [IO.File]::Move($backup, $target)
            }
        }
        $null = Start-Player $true
    }
    exit 1
} finally {
    foreach ($file in @($next,$ready,$cancel,$staged)) {
        try { [IO.File]::Delete($file) } catch { }
    }
    try { [IO.Directory]::Delete($directory, $false) } catch { }
}
