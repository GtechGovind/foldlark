<#
.SYNOPSIS
Tries the installer: install, replace while it runs, uninstall, and give folders back.

.DESCRIPTION
Changes the registry of the signed-in user and installs the app, so it runs only on GitHub's machines, which are
thrown away afterwards.
#>
param([Parameter(Mandatory)] [string] $Setup)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This changes the registry of the user. It runs only on GitHub.' }

$app = "$env:LOCALAPPDATA\Programs\Undofold"
$program = "$app\Undofold.exe"
$programs = & "$PSScriptRoot\..\tools\programs.ps1" | ForEach-Object Name
$data = "$env:LOCALAPPDATA\Undofold"
$classes = 'HKCU:\Software\Classes'
$before = 'HKCU:\Software\Undofold\Before'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

function Assert([bool] $right, [string] $what) {
    if (-not $right) { throw "Wrong: $what" }
    Write-Output "ok: $what"
}

function Get-Default([string] $key) { if (Test-Path $key) { (Get-Item $key).GetValue('') } }

function Set-Default([string] $key, [string] $value) {
    if (-not (Test-Path $key)) { $null = New-Item -Force $key }
    Set-Item $key $value
}

function Install-App([string[]] $more) {
    $words = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/LOG=setup.log') + $more | Where-Object { $_ }
    # Not -Wait, which also waits for the app that Setup opens after an update.
    $done = Start-Process $Setup $words -PassThru
    # Without this, PowerShell forgets the exit code.
    $null = $done.Handle
    if (-not $done.WaitForExit(300000)) { throw 'Setup does not end.' }
    if ($done.ExitCode) { Get-Content setup.log | Write-Host }
    Assert ($done.ExitCode -eq 0) 'Setup ends without an error'
    foreach ($name in $programs) { Assert (Test-Path "$app\$name") "$name is in its place" }
}

# The list of folders as it is written, and what a new terminal makes of it.
function Get-Folders { (Get-Item HKCU:\Environment).GetValue('Path', $null, 'DoNotExpandEnvironmentNames') }

function Assert-Command([bool] $found) {
    $folders = [Environment]::GetEnvironmentVariable('Path', 'User') -split ';'
    Assert (($folders -contains $app) -eq $found) "a terminal finds the command: $found"
}

# The uninstaller goes on in a copy of itself, so its own end says nothing.
function Uninstall-App {
    Start-Process "$app\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/LOG=uninstall.log'
    for ($i = 0; $i -lt 120 -and (Test-Path $app); $i++) { Start-Sleep -Milliseconds 500 }
    if (Test-Path $app) { Get-Content uninstall.log | Write-Host; Get-ChildItem $app | Out-String | Write-Host }
    Assert (-not (Test-Path $app)) 'the program folder is gone'
}

# What the switch in Settings writes, for the double-click on a folder. Another program was there before.
function Set-TakenOver {
    Set-Default "$before\Directory\shell\open\command" 'before.exe "%1"'
    Set-Default "$before\Directory\shell" 'theirs'
    Set-Default "$classes\Directory\shell\open\command" "`"$program`" `"%1`""
    Set-ItemProperty "$classes\Directory\shell\open\command" DelegateExecute ''
    Set-Default "$classes\Directory\shell" 'open'
    # Nothing was there before for Win+E.
    $winE = "$classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command"
    Set-Default $winE "`"$program`""
    Set-ItemProperty $winE DelegateExecute ''
    if (-not (Test-Path $run)) { $null = New-Item -Force $run }
    Set-ItemProperty $run Undofold "`"$program`" --background"
}

function Assert-GivenBack {
    $command = Get-Default "$classes\Directory\shell\open\command"
    Assert ($command -eq 'before.exe "%1"') 'a double-click starts the earlier program again'
    Assert ((Get-Default "$classes\Directory\shell") -eq 'theirs') 'the earlier choice is back'
    $winE = "$classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command"
    Assert (-not (Get-Default $winE)) 'Win+E belongs to Windows again'
    Assert (-not (Test-Path $before)) 'the notes about it are gone'
    Assert ($null -eq (Get-Item $run).GetValue('Undofold')) 'it does not start with Windows any more'
}

function Start-Hidden {
    $copy = Start-Process $program '--background' -PassThru
    Start-Sleep 5
    Assert (-not $copy.HasExited) 'a copy without a window stays'
    $copy
}

$foldersBefore = Get-Folders
Install-App
Assert-Command $true
Assert ((& "$app\undofold.com" --version) -match '^undofold \d') 'the command works'
Assert (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Undofold.lnk") 'it is in the Start menu'
$copy = Start-Hidden
# A plugin that a later version does not have any more.
Copy-Item "$app\undofold.com" "$app\undofold-gone.exe"
Install-App '/TASKS='
Assert $copy.HasExited 'Setup ended the old copy'
Assert (-not (Test-Path "$app\undofold-gone.exe")) 'an old plugin is gone'
Assert-Command $false
Install-App '/TASKS=terminal'
Assert-Command $true

# As the app starts it for an update.
Install-App '/UPDATE'
Start-Sleep 5
$opened = Get-Process Undofold -ErrorAction SilentlyContinue | Where-Object Path -eq $program
Assert ([bool] $opened) 'the app opens again after an update'
$opened | Stop-Process -Force
Start-Sleep 1

Set-TakenOver
$copy = Start-Hidden
Uninstall-App
Assert $copy.HasExited 'the uninstaller ended the copy'
Assert-GivenBack
Assert ((Get-Folders) -ceq $foldersBefore) 'the folders of terminals are as before'
Assert (Test-Path $data) 'settings stay when nobody was asked'

Install-App
Set-TakenOver
Remove-Item $program
Uninstall-App
Assert-GivenBack
