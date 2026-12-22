# Builds a separate package that cannot write to Snapink's real startup entry.
param([string]$Compiler = 'ISCC.exe')
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$installer = Join-Path $root 'target\release\Snapink-Setup-Test.exe'
$source = Join-Path $root 'target\release\Snapink.exe'
$dest = Join-Path $root 'target\Snapink install test'
$exe = Join-Path $dest 'Snapink.exe'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Snapink Setup Test.lnk'
$prefs = 'HKCU:\Software\SnapinkSetupTest'
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Snapink.SetupTest_is1'
if ((Test-Path -LiteralPath $dest) -or (Test-Path -LiteralPath $link) -or
    (Test-Path -LiteralPath $uninstall) -or (Get-ItemProperty -LiteralPath $prefs -Name StartMenuTarget -ErrorAction SilentlyContinue)) {
    throw 'A previous test installation exists. Refusing to overwrite it.'
}
& $Compiler /Q /DSmokeTest (Join-Path $PSScriptRoot 'Snapink.iss')
if ($LASTEXITCODE) { throw 'Test installer build failed' }

function Invoke-SetupTest([string]$Task, [bool]$Startup) {
    $arguments = '/VERYSILENT /NORESTART /SUPPRESSMSGBOXES /DIR="' + $dest + '" /LOG="' + $root + '\target\setup-test.log" ' + $Task
    $run = Start-Process -FilePath $installer -ArgumentList $arguments -Wait -PassThru -WindowStyle Hidden
    if ($run.ExitCode) { throw "Setup failed ($($run.ExitCode)). See target\setup-test.log" }
    if ((Get-FileHash -LiteralPath $exe).Hash -ne (Get-FileHash -LiteralPath $source).Hash) { throw 'EXE mismatch' }
    if ((Get-ItemPropertyValue -LiteralPath $prefs -Name StartMenuTarget) -ne $exe) { throw 'Incorrect menu target' }
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
    if ($shortcut.TargetPath -ne $exe -or $shortcut.Arguments -ne '--show') { throw 'Incorrect shortcut' }
    $command = (Get-ItemProperty -LiteralPath "$prefs\Run" -ErrorAction SilentlyContinue).'Snapink Setup Test'
    if ($Startup -and $command -ne ('"' + $exe + '" --tray')) { throw 'Missing or invalid startup command' }
    if (!$Startup -and $command) { throw 'Unexpected startup command' }
    if ((Get-ItemPropertyValue -LiteralPath $uninstall -Name DisplayVersion) -ne (Get-Item $exe).VersionInfo.ProductVersion) { throw 'Installed version mismatch' }
    Write-Output "Passed setup $Task (startup enabled = $Startup)"
}
Invoke-SetupTest '' $false
Invoke-SetupTest '/TASKS="startup"' $true
Invoke-SetupTest '' $true
Invoke-SetupTest '/MERGETASKS="!startup"' $false
Invoke-SetupTest '/TASKS="startup"' $true
$remove = Start-Process -FilePath (Join-Path $dest 'unins000.exe') -ArgumentList '/VERYSILENT /NORESTART /SUPPRESSMSGBOXES' -Wait -PassThru -WindowStyle Hidden
if ($remove.ExitCode -or (Test-Path -LiteralPath $exe) -or (Test-Path -LiteralPath $link) -or
    (Test-Path -LiteralPath $uninstall) -or (Get-ItemProperty -LiteralPath $prefs -Name StartMenuTarget -ErrorAction SilentlyContinue) -or
    (Get-ItemProperty -LiteralPath "$prefs\Run" -Name 'Snapink Setup Test' -ErrorAction SilentlyContinue)) {
    throw 'Test uninstallation left a file, shortcut or registration'
}
Write-Output 'Passed uninstall'
