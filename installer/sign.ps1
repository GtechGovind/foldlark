<#
.SYNOPSIS
Signs an update, so that the app installs it. Only the owner can, on their own PC.

.DESCRIPTION
The app has the public key from installer\update-key.txt inside. The private key belongs to the owner and must
never be on GitHub, in a chat or in a screenshot: whoever has it can give programs to everybody who uses the app.
installer\README.md says how to keep it.

-NewKey makes the two keys, once in the life of the app. The private one goes to -Backup as plain text, such as on a
USB stick, and to -KeyFile, where Windows locks it so that only this user on this PC can read it.
-Restore reads the backup again on another PC.
-Setup signs a setup program and writes update-<architecture>.txt beside it, which belongs into the same release.

.EXAMPLE
installer\sign.ps1 -NewKey -Backup E:\undofold-key.txt

.EXAMPLE
installer\sign.ps1 -Setup Undofold-0.2.0-x64-setup.exe
#>
[CmdletBinding(DefaultParameterSetName = 'Sign')]
param(
    [Parameter(Mandatory, ParameterSetName = 'New')] [switch] $NewKey,
    [Parameter(Mandatory, ParameterSetName = 'New')] [string] $Backup,
    [Parameter(Mandatory, ParameterSetName = 'Restore')] [string] $Restore,
    [Parameter(Mandatory, ParameterSetName = 'Sign')] [string] $Setup,
    [string] $KeyFile = "$env:APPDATA\Undofold signing key.txt",
    [string] $Public
)
$ErrorActionPreference = 'Stop'
# Not above: with "powershell -File" the folder of the script is not known there yet.
if (-not $Public) { $Public = "$PSScriptRoot\update-key.txt" }
Add-Type -AssemblyName System.Core
$privateKind = [Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob
$publicKind = [Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob

function ConvertTo-Hex([byte[]] $bytes) { [BitConverter]::ToString($bytes).Replace('-', '').ToLower() }

function Get-FullPath([string] $path) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($path) }

# The public half without its head of 8 bytes, as the app has it.
function Get-Public($key) { ConvertTo-Hex ($key.Export($publicKind)[8..71]) }

function Assert-NoKey { if (Test-Path $KeyFile) { throw "There is a key in $KeyFile already. It is not replaced." } }

function Save-Key([string] $text) {
    Assert-NoKey
    ConvertTo-SecureString $text -AsPlainText -Force | ConvertFrom-SecureString | Set-Content $KeyFile
}

function Read-Key([string] $text) { [Security.Cryptography.CngKey]::Import([Convert]::FromBase64String($text), $privateKind) }

if ($NewKey) {
    $known = @(Get-Content $Public)
    if ($known -match '^[0-9a-f]') { throw 'The app has a key. With another one, no installed copy could update any more.' }
    $Backup = Get-FullPath $Backup
    if (Test-Path $Backup) { throw "$Backup exists already." }
    Assert-NoKey
    $how = New-Object Security.Cryptography.CngKeyCreationParameters
    $how.ExportPolicy = 'AllowPlaintextExport'
    # Not $null: PowerShell would make an empty name of it, and Windows would then keep the key.
    $key = [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, [NullString]::Value, $how)
    $text = [Convert]::ToBase64String($key.Export($privateKind))
    # First, so that a stick that cannot be written leaves nothing behind.
    [IO.File]::WriteAllText($Backup, $text)
    Save-Key $text
    [IO.File]::WriteAllText((Get-FullPath $Public), (($known + (Get-Public $key)) -join "`n") + "`n")
    "Made. The private key is in $Backup. Put it in a safe place, away from this PC."
    "The public key is in $Public. Commit that file."
}
elseif ($Restore) {
    $text = [IO.File]::ReadAllText((Get-FullPath $Restore)).Trim()
    if ((Get-Content $Public) -notcontains (Get-Public (Read-Key $text))) { throw 'This is not the key of the app.' }
    Save-Key $text
    'The key is back.'
}
else {
    if (-not (Test-Path $KeyFile)) { throw "There is no key in $KeyFile. Use -NewKey or -Restore." }
    $file = Get-Item $Setup
    if ($file.Name -cnotmatch '^Undofold-\d+\.\d+\.\d+-(x64|arm64)-setup\.exe$') { throw "$($file.Name) is not a setup program of ours." }
    $architecture = $Matches[1]
    $secret = Get-Content $KeyFile | ConvertTo-SecureString
    $key = Read-Key ([Net.NetworkCredential]::new('', $secret).Password)
    if ((Get-Content $Public) -notcontains (Get-Public $key)) { throw 'This is not the key of the app.' }
    $hash = (Get-FileHash $file.FullName -Algorithm SHA256).Hash.ToLower()
    $signed = "$($file.Name) $($file.Length) $hash`n"
    $signature = [Security.Cryptography.ECDsaCng]::new($key).SignData([Text.Encoding]::ASCII.GetBytes($signed))
    $out = Join-Path $file.DirectoryName "update-$architecture.txt"
    [IO.File]::WriteAllText($out, "$(ConvertTo-Hex $signature)`n$signed")
    "Signed: $out"
}
