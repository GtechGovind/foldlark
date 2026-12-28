<#
.SYNOPSIS
Writes the licences of everything that is inside the app and its plugins into one text file.

.DESCRIPTION
Reads the libraries from Cargo.lock through "cargo metadata", and their licence files from cargo's own
folder. Needs nothing but cargo. The same text is written once, with the names of all libraries that use it.
Stops when a library has no licence text we may show, so that a release cannot leave one out.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tools\licences.ps1 -Out licences.txt
#>
param(
    [Parameter(Mandatory)] [string] $Out,
    [string] $Target = 'x86_64-pc-windows-msvc'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
[Console]::OutputEncoding = [Text.Encoding]::UTF8

function Read-Text([string] $path) { [IO.File]::ReadAllText($path).Replace("`r", '').Trim() }

# For the few libraries that name a licence but forgot to put its text into their package.
$mit = @'
Copyright (c) {0}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and
to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of
the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO
THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF
CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS
IN THE SOFTWARE.
'@

# The licence texts of one library.
function Get-Notice($package) {
    $files = @(Get-ChildItem -File (Split-Path $package.manifest_path) |
        Where-Object Name -match '^(licen[sc]e|copying|copyright|notice|unlicense)')
    # With a choice of licences we take MIT, which is short. Notices and copyright lines always stay.
    $short = @($files | Where-Object Name -match 'mit|copyright|notice')
    if ($package.license -match 'MIT' -and $package.license -notmatch ' AND ' -and "$($short.Name)" -match 'mit') {
        $files = $short
    }
    if ($files) { return $files | ForEach-Object { Read-Text $_.FullName } }
    if ($package.license -match '\bMIT\b' -and $package.license -notmatch ' AND ') {
        $authors = ($package.authors -replace '\s*<.*?>') -join ', '
        if (-not $authors) { $authors = "the authors of $($package.name)" }
        return $mit.Replace("`r", '') -f $authors
    }
    throw "$($package.name) $($package.version) ($($package.license)) has no licence text."
}

$json = cargo metadata --format-version 1 --locked --filter-platform $Target --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'cargo metadata failed.' }
$metadata = "$json" | ConvertFrom-Json
$packages = @{}; foreach ($package in $metadata.packages) { $packages[$package.id] = $package }
$nodes = @{}; foreach ($node in $metadata.resolve.nodes) { $nodes[$node.id] = $node }

# Everything the programs need. Helpers for tests and for building are not inside them.
$start = & "$PSScriptRoot\programs.ps1" | ForEach-Object Id
$found = [Collections.Generic.HashSet[string]]::new([string[]]$start)
$open = [Collections.Generic.Queue[string]]::new([string[]]$start)
while ($open.Count) {
    foreach ($needed in $nodes[$open.Dequeue()].deps) {
        $inside = @($needed.dep_kinds | Where-Object { $null -eq $_.kind })
        if ($inside -and $found.Add($needed.pkg)) { $open.Enqueue($needed.pkg) }
    }
}

$texts = @{}
$changed = [IO.Path]::GetFullPath("$root\vendor") + '\'
$libraries = $found | ForEach-Object { $packages[$_] } |
    Where-Object { $_.source -or [IO.Path]::GetFullPath($_.manifest_path).StartsWith($changed, 'OrdinalIgnoreCase') } |
    Sort-Object name, version
foreach ($package in $libraries) {
    foreach ($text in Get-Notice $package) {
        $same = $text -replace '\s+', ' '
        if (-not $texts[$same]) { $texts[$same] = @{ Text = $text; Names = @() } }
        $texts[$same].Names += "$($package.name) $($package.version)"
    }
}

# Rust's own library is inside every Rust program. Its list names the parts for all systems, so keep only those
# that came with the library for this one.
$sysroot = rustc --print sysroot
$ours = Get-ChildItem "$sysroot\lib\rustlib\$Target\lib\lib*.rlib" | ForEach-Object { $_.Name -replace '^lib|-[0-9a-f]+\.rlib$' }
$list = Read-Text "$sysroot\share\doc\rust\COPYRIGHT-library.html"
$list = [Net.WebUtility]::HtmlDecode(($list -replace '<[^>]+>'))
$parts = [regex]::Matches($list, '(?m)^\W*([\w-]+)-(\d\S*)\s+URL: \S+\s+Authors: (.*)\s+License: (.*)$') |
    Where-Object { $ours -contains $_.Groups[1].Value.Replace('-', '_') } |
    ForEach-Object {
        $name, $version, $authors, $licence = $_.Groups[1..4].Value
        "$name $version, $licence, $($authors -replace '\s*<.*?>')".TrimEnd(', ')
    }
if (-not $parts) { throw "The list of Rust's own library has a new form." }

$line = '=' * 80
$icons = (Read-Text "$root\assets\icons\README.md") -replace '(?s)^.*?(?=## Lucide)'
if ($icons -notmatch 'ISC License') { throw 'The licence of the icons was not found.' }
$all = @(
    "This program contains the work of many people. Thank you.`n`nIts own code is under the Apache License 2.0, see LICENSE.txt."
    "Icons`n`n$icons"
    "SQLite is in the public domain. https://sqlite.org/copyright.html"
    "The Rust Standard Library`n`nCopyright: The Rust Project Developers (see https://thanks.rust-lang.org)`n" +
        "Under the Apache License 2.0 or the MIT licence, as you choose. It contains:`n`n" + ($parts -join "`n")
    "Libraries`n`n" + (($libraries | ForEach-Object { "$($_.name) $($_.version), $($_.license), $($_.repository)" }) -join "`n")
)
$all += $texts.Values | Sort-Object { $_.Names[0] } | ForEach-Object { "$(($_.Names | Select-Object -Unique) -join ', ')`n`n$($_.Text)" }
$all += "Apache License 2.0`n`n" + (Read-Text "$root\LICENSE")

$path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
[IO.File]::WriteAllText($path, ($all -join "`n`n$line`n`n").Replace("`n", "`r`n") + "`r`n")
"$(@($libraries).Count) libraries, $($texts.Count) texts, $([int]((Get-Item $path).Length / 1KB)) KB: $path"
