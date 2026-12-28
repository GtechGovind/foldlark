<#
.SYNOPSIS
Lists the programs people get: the app and one for each plugin.

.DESCRIPTION
Reads them from the workspace, so a new plugin is built, packed and removed without a word here. Each line has
the package, its id for "cargo metadata", and the name of the program file.

.EXAMPLE
tools\programs.ps1 | Format-Table
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$json = cargo metadata --format-version 1 --no-deps --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'cargo metadata failed.' }
$plugins = [IO.Path]::GetFullPath("$root\plugins") + '\'
foreach ($package in ("$json" | ConvertFrom-Json).packages) {
    $place = [IO.Path]::GetFullPath($package.manifest_path)
    if ($package.name -ne 'frontend' -and -not $place.StartsWith($plugins, 'OrdinalIgnoreCase')) { continue }
    foreach ($program in $package.targets | Where-Object { $_.kind -contains 'bin' }) {
        [pscustomobject]@{ Package = $package.name; Id = $package.id; File = "$($program.name).exe" }
    }
}
