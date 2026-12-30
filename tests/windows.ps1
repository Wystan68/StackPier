# Run on a disposable Windows GitHub runner with a clean user profile.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This test installs and removes StackPier. Only run on GitHub-hosted Windows.'
}
Set-Location "$PSScriptRoot/../dist"
$program = '栈桥-StackPier.exe'
$setup = "$PWD\StackPier-Windows-x64-Setup.exe"
$standalone = "$PWD\StackPier-Windows-x64.exe"
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) '栈桥-StackPier.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) '栈桥-StackPier.lnk'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StackPier'
function Test-Interface([string]$exe) {
    $app = Start-Process $exe -WorkingDirectory (Split-Path $exe) -ArgumentList '--check-ui' -PassThru
    if (!$app.WaitForExit(45000)) {
        $app.Refresh()
        $title = $app.MainWindowTitle
        $app.Kill($true)
        throw "UI check timed out. Window title: $title"
    }
    if ($app.ExitCode -ne 0) { throw "UI check failed for $exe, exit code $($app.ExitCode)" }
    Write-Host "Verified login form, IPC and settings in $exe"
}
function Invoke-Setup([string]$exe, [string]$options) {
    $result = Start-Process $exe -ArgumentList $options -Wait -PassThru
    if ($result.ExitCode -ne 0) { throw "$exe exited with $($result.ExitCode)" }
}
$isolated = New-Item -Type Directory "$env:RUNNER_TEMP\single file"
Copy-Item $standalone $isolated.FullName
Test-Interface "$isolated\StackPier-Windows-x64.exe"
foreach ($choice in 0, 1) {
    $dir = "$env:RUNNER_TEMP\自定义目录 $choice\StackPier"
    Invoke-Setup $setup "/S /DESKTOP=$choice /D=$dir"
    if ((Get-ItemProperty $key).InstallLocation -ne $dir) { throw 'Incorrect install location' }
    if (!(Test-Path $menu) -or (Test-Path $desktop) -ne [bool]$choice) { throw 'Incorrect shortcuts' }
    if ((Get-FileHash "$dir\$program").Hash -ne (Get-FileHash $standalone).Hash) { throw 'Payload mismatch' }
    if (Test-Path "$dir\WebView2Loader.dll") { throw 'Unexpected external loader' }
    Test-Interface "$dir\$program"
    Invoke-Setup "$dir\Uninstall.exe" '/S'
    foreach ($path in $menu, $desktop, $key, "$dir\$program") {
        if (Test-Path $path) { throw "Not removed: $path" }
    }
}
