# Only run on a disposable Windows runner. NSIS registers a URL protocol in HKCU.
param([ValidateSet('debug', 'release')] [string] $BuildProfile = 'debug')

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Run this check only in a GitHub-hosted Windows VM.'
}
$root = Join-Path $env:RUNNER_TEMP 'VIsta installer test'
$protocol = 'Registry::HKEY_CURRENT_USER\Software\Classes\gtavista'
if ((Test-Path -LiteralPath $root) -or (Test-Path -LiteralPath $protocol)) { throw 'Expected a clean runner' }
$setup = @(Get-ChildItem -Path "target/$BuildProfile/bundle/nsis/*-setup.exe")
if ($setup.Count -ne 1) { throw 'Expected one local NSIS package' }
$env:GTAVISTA_LOCALAPPDATA = Join-Path $env:RUNNER_TEMP 'test-profile'
$env:GTAVISTA_HOME = Join-Path $env:GTAVISTA_LOCALAPPDATA 'GTAVista'
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $env:RUNNER_TEMP 'test-webview'
$exe = Join-Path $root 'gtavista.exe'
function Install-Preview {
    $setupProcess = Start-Process -FilePath $setup[0].FullName -ArgumentList "/S /D=$root" -Wait -PassThru -WindowStyle Hidden
    if ($setupProcess.ExitCode -ne 0) { throw "Installer returned $($setupProcess.ExitCode)" }
    foreach ($file in 'gtavista.exe','uninstall.exe','LICENSE.txt','THIRD-PARTY-NOTICES.txt') {
        if (!(Test-Path -LiteralPath (Join-Path $root $file))) { throw "Missing $file" }
    }
    $command = (Get-Item -LiteralPath "$protocol\shell\open\command").GetValue('')
    if (!$command.Contains('gtavista.exe')) { throw 'Missing protocol handler' }
}
Install-Preview
$app = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
try {
    $cache = Join-Path $env:GTAVISTA_HOME 'cache/official-index.signed.json'
    for ($i = 0; $i -lt 60 -and !(Test-Path -LiteralPath $cache); $i++) {
        Start-Sleep -Seconds 1
        if ($app.HasExited) { throw "Unexpected app exit $($app.ExitCode)" }
    }
    if (!(Test-Path -LiteralPath $cache)) { throw 'First launch did not fetch the signed catalog' }
    Write-Host 'First launch loaded the verified registry without selecting a game.'
} finally {
    if (!$app.HasExited) {
        $null = $app.CloseMainWindow()
        if (!$app.WaitForExit(5000)) { Stop-Process -InputObject $app -Force }
    }
}
Install-Preview
$remove = Start-Process -FilePath (Join-Path $root 'uninstall.exe') -ArgumentList '/S' -Wait -PassThru -WindowStyle Hidden
if ($remove.ExitCode -ne 0 -or (Test-Path -LiteralPath $exe) -or (Test-Path -LiteralPath $protocol)) {
    throw 'Uninstall did not clean up the executable and protocol'
}
Write-Host 'Install, launch, reinstall and uninstall passed.'
