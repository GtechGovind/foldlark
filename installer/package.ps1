<#
.SYNOPSIS
Makes the files of a release: the installer and the zip.

.DESCRIPTION
Build the programs first: the app and all plugins that tools\programs.ps1 lists.

    $packages = tools\programs.ps1 | ForEach-Object { '-p', $_.Package }
    cargo build --release --locked $packages

The installer needs Inno Setup 6 (https://jrsoftware.org/isinfo.php). GitHub's Windows machines have it. With
-ZipOnly it is not needed. Nothing is installed or changed on this PC.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File installer\package.ps1 -Out target\release-files -ZipOnly
#>
param(
    [Parameter(Mandatory)] [string] $Out,
    # The folder with the programs. Without it, target\release.
    [string] $Programs,
    [ValidateSet('x64', 'arm64')] [string] $Architecture = 'x64',
    [switch] $ZipOnly
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $Programs) { $Programs = "$root\target\release" }
$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$target = @{ x64 = 'x86_64-pc-windows-msvc'; arm64 = 'aarch64-pc-windows-msvc' }[$Architecture]

$Out = (New-Item -ItemType Directory -Force $Out).FullName
$files = Join-Path $Out "files-$Architecture"
if (Test-Path $files) { Remove-Item -Recurse $files }
$null = New-Item -ItemType Directory $files

# The same names as in backend/system/src/shell/program.rs.
foreach ($one in & "$root\tools\programs.ps1") {
    $name = $one.File
    $program = Join-Path $Programs $name
    if (-not (Test-Path $program)) { throw "$name is not in $Programs. Build all programs first." }
    if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($program)).Contains('VCRUNTIME140')) {
        throw "$name needs a file that a new Windows does not have. See .cargo/config.toml."
    }
    Copy-Item $program "$files\$($one.Name)"
}
Copy-Item "$PSScriptRoot\give-back.cmd" "$files\Give folders back to File Explorer.cmd"
Copy-Item "$root\LICENSE" "$files\LICENSE.txt"
& "$root\tools\licences.ps1" -Out "$files\LICENCES OF OTHERS.txt" -Target $target

$zip = Join-Path $Out "Undofold-$version-$Architecture.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path "$files\*" -DestinationPath $zip

if (-not $ZipOnly) {
    $places = ${env:ProgramFiles(x86)}, $env:ProgramFiles, "$env:LOCALAPPDATA\Programs"
    $compiler = $places | ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $compiler) { throw 'Inno Setup 6 is not on this PC. Use -ZipOnly, or let GitHub make the installer.' }
    & $compiler /Q "/DVersion=$version" "/DArchitecture=$Architecture" "/DFiles=$files" "/DOut=$Out" "$PSScriptRoot\setup.iss"
    if ($LASTEXITCODE) { throw 'Inno Setup failed.' }
}
Remove-Item -Recurse $files
Get-ChildItem -File $Out | ForEach-Object { '{0}  {1:N1} MB' -f $_.Name, ($_.Length / 1MB) }
