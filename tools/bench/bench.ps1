<#
.SYNOPSIS
Compares Undofold with File Explorer and other file managers on this PC.

.DESCRIPTION
How it measures, and what it cannot compare fairly, is in README.md beside this file. Read it before you share a
number. Close other programs, leave mouse and keyboard alone, and keep the screen on.

It ends with 1 when our app breaks one of its limits, which are in limits.ps1.

It writes only below its own temporary folder, closes only windows it opened, and stops only programs it started.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tools\bench\bench.ps1

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tools\bench\bench.ps1 -Keyboard -Also 'C:\Tools\Other\other.exe'
#>
#Requires -Version 5.1
#Requires -PSEdition Desktop
param(
    # Our release build, from: cargo build --release --locked -p frontend
    [string] $App,
    [ValidateRange(1, 1000)] [int] $Runs = 15,
    [int[]] $Folders = (10000, 100000),
    [int] $CopyFiles = 5000,
    [int] $IdleSeconds = 60,
    [int] $Pictures = 10000,
    # Which parts to run. Copy and Find also need -Keyboard.
    [ValidateSet('Open', 'Idle', 'Scroll', 'Copy', 'Find')] [string[]] $Parts = ('Open', 'Idle', 'Scroll', 'Copy', 'Find'),
    # Lets the script press keys in its own windows and use the clipboard. What is in the clipboard is lost.
    [switch] $Keyboard,
    # Other file managers that open the folder named as their only argument.
    [string[]] $Also = @()
)
$ErrorActionPreference = 'Stop'
if (-not $App) { $App = "$PSScriptRoot\..\..\target\release\undofold.exe" }
Add-Type -Path "$PSScriptRoot\watch.cs" -ReferencedAssemblies System.Drawing
Add-Type -AssemblyName System.Windows.Forms
. "$PSScriptRoot\programs.ps1"
. "$PSScriptRoot\report.ps1"
. "$PSScriptRoot\limits.ps1"

$quiet = 1000
$limit = 120000
$id = Get-Random -Minimum 100000 -Maximum 999999
# Not from TEMP, which can hold a short form of the name that Windows does not give back.
$temp = Join-Path "$([Environment]::GetFolderPath('LocalApplicationData'))\Temp" "undofold-bench-$id"
$results = Join-Path $temp 'results'
$null = New-Item -ItemType Directory $results
$numbers = [Collections.Generic.List[object]]::new()

function Add-Number([string] $test, $program, [string] $unit, $value, [string] $note = '') {
    $numbers.Add([pscustomobject]@{ Test = $test; Program = $program.Name; Unit = $unit; Value = $value; Note = $note })
}

function New-Files([string] $folder, [int] $count, [int] $bytes) {
    $null = [IO.Directory]::CreateDirectory($folder)
    $content = New-Object byte[] $bytes
    for ($i = 1; $i -le $count; $i++) { [IO.File]::WriteAllBytes(('{0}\file {1:d6}.txt' -f $folder, $i), $content) }
}

# Opens a folder in a program and gives back what was seen. Picture is a file name without its ending.
function Open-Folder($program, [string] $folder, [string] $picture) {
    $start = [Diagnostics.ProcessStartInfo]::new($program.Start, ($program.Arguments -f $folder))
    $start.UseShellExecute = $false
    if ($program.Data) { $start.EnvironmentVariables['UNDOFOLD_DATA'] = $program.Data }
    $title = if ($program.Class) { Split-Path -Leaf $folder }
    $file = if ($picture) { "$results\$picture.png" }
    $seen = [Watch]::Start($start, $program.Path, $program.Class, $title, $quiet, $limit, $file)
    if ($seen.Problem) { Write-Warning "$($program.Name): $($seen.Problem)" }
    $seen
}

function Close-Window($program, $seen) {
    if ($seen.Window -ne [IntPtr]::Zero) {
        [Watch]::Close($seen.Window)
        for ($i = 0; $i -lt 50 -and [Watch]::Exists($seen.Window); $i++) { Start-Sleep -Milliseconds 100 }
    }
    if (-not $program.Stays) { Stop-Started $program }
}

# Waits until a program does nothing, such as after it read all drives for the first time.
function Wait-Rest([int] $process, [int] $seconds = 120) {
    for ($i = 0; $i -lt $seconds; $i += 3) {
        $work = (Get-Process -Id $process).TotalProcessorTime
        Start-Sleep 3
        if (((Get-Process -Id $process).TotalProcessorTime - $work).TotalMilliseconds -lt 100) { return }
    }
    Write-Warning "Process $process is still busy after $seconds seconds."
}

# Every program has its turn in each round, and each round starts with another one. So a slow minute of the PC
# does not count against one program only.
function Invoke-Rounds([int] $count, [scriptblock] $work) {
    for ($round = 0; $round -lt $count; $round++) {
        for ($i = 0; $i -lt $programs.Count; $i++) {
            $program = $programs[($i + $round) % $programs.Count]
            if (-not $program.Failed) { & $work $program $round }
        }
        Write-Progress 'Measuring' -Status "$($round + 1) of $count" -PercentComplete (100 * ($round + 1) / $count)
    }
}

function Test-Open([string] $name, [string] $folder) {
    Invoke-Rounds $Runs {
        param($program, $round)
        $seen = Open-Folder $program $folder $(if (-not $round) { "$name - $($program.Name)" })
        Close-Window $program $seen
        # One failure is enough. A program that does not follow must not leave more windows behind.
        if ($seen.Problem) { $program.Failed = $true; return Add-Number $name $program 'ms' $null $seen.Problem }
        Add-Number "$name, window shows" $program 'ms' $seen.Shown
        Add-Number "$name, ready" $program 'ms' $seen.Ready
        Add-Number 'Longest time between two looks at the screen' $program 'ms' $seen.Gap
    }
}

# Processor and memory of a program that nobody touches. State is where its window is.
function Add-Idle($program, [int] $process, [string] $state, [string] $note = '') {
    $idle = Measure-Idle $process $IdleSeconds
    Add-Number "Idle $state, processor" $program '% of one core' $idle.Processor $note
    Add-Number "Idle $state, memory" $program 'MB' $idle.Memory $note
    Add-Number "Idle $state, memory with what Windows moved out" $program 'MB' $idle.Reserved $note
}

function Test-Idle([string] $folder) {
    foreach ($program in $programs | Where-Object { -not $_.Failed }) {
        $shell = Get-ShellProcess
        $before = Get-Memory $shell
        $seen = Open-Folder $program $folder
        if (-not $seen.Problem) {
            Wait-Rest $seen.Process
            # File Explorer may show its windows in the process that also has the desktop and the taskbar.
            $note = if ($seen.Process -eq $shell) { 'with desktop and taskbar, not comparable' }
            $null = [Watch]::BringToFront($seen.Window)
            Add-Idle $program $seen.Process 'in front' $note
            if ($program.Class) {
                Add-Number 'Idle, memory the window added to the shell' $program 'MB' ((Get-Memory $shell) - $before)
            }
            $cover = Show-Cover
            [Watch]::SendToBack($seen.Window)
            Wait-Rest $seen.Process
            Add-Idle $program $seen.Process 'behind another window' $note
            $cover.Dispose()
            [Watch]::Minimise($seen.Window)
            Wait-Rest $seen.Process
            Add-Idle $program $seen.Process 'minimised' $note
        }
        Close-Window $program $seen
        if ($program.Data -and $program.Stays -and -not $seen.Problem) {
            # The app gives memory back a minute after its last window.
            Start-Sleep 70
            Add-Idle $program $seen.Process 'without a window'
        }
    }
    $program = New-Own 'UndofoldNoIndex' 'Undofold, without its index' '{"welcomed": true, "index": false}'
    $seen = Open-Folder $program $folder
    if ($seen.Problem) { Add-Number 'Idle without a window and without the index, memory' $program 'MB' $null $seen.Problem }
    Close-Window $program $seen
    if (-not $seen.Problem) {
        Start-Sleep 70
        Add-Idle $program $seen.Process 'without a window and without the index'
    }
}

# A window over the whole screen, so that nothing behind it is seen.
function Show-Cover {
    $cover = [Windows.Forms.Form]@{ FormBorderStyle = 'None'; WindowState = 'Maximized'; TopMost = $true; ShowInTaskbar = $false }
    $cover.Show()
    $cover.Refresh()
    $cover
}

# Only for our app: the wheel of others may belong to a part of their window that the script does not know.
function Test-Scroll {
    $folder = "$temp\pictures $id"
    $null = New-Item -ItemType Directory $folder
    [Watch]::MakePictures($folder, $Pictures)
    $program = New-Own 'UndofoldPictures' 'Undofold, with pictures' '{"welcomed": true, "open_as": "icons", "keep_running": false}'
    $name = 'Scroll through pictures, longest frame'
    # The first time the small pictures are made, and later they are read again.
    foreach ($round in 1..[Math]::Min(3, $Runs)) {
        $seen = Open-Folder $program $folder $(if ($round -eq 1) { "Scroll - $($program.Name)" })
        $frame = if (-not $seen.Problem) { [Watch]::Scroll($seen.Window, 10000) }
        $problem = if ($seen.Problem) { $seen.Problem } elseif ($frame -lt 0) { 'did not scroll, or was covered' }
        Add-Number $name $program 'ms' $(if (-not $problem) { $frame }) $problem
        Close-Window $program $seen
    }
}

function Get-FileState([string] $folder) {
    $count = 0; $bytes = 0L
    if ([IO.Directory]::Exists($folder)) {
        foreach ($file in [IO.DirectoryInfo]::new($folder).EnumerateFiles()) { $count++; $bytes += $file.Length }
    }
    "$count $bytes"
}

# Time until every file is there with its full size.
function Measure-Copy([string] $to, [string] $whole, [scriptblock] $begin) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    if ((& $begin) -eq $false) { return }
    while ($clock.ElapsedMilliseconds -lt $limit) {
        if ((Get-FileState $to) -eq $whole) { return $clock.Elapsed.TotalMilliseconds }
        Start-Sleep -Milliseconds 20
    }
}

function Test-Copy {
    $source = "$temp\small files"
    New-Files $source $CopyFiles 4096
    $whole = Get-FileState $source
    $name = "Copy $CopyFiles files of 4 KB"
    Invoke-Rounds $Runs {
        param($program, $round)
        $target = "$temp\copy $id $round $($programs.IndexOf($program))"
        $null = New-Item -ItemType Directory $target
        $seen = Open-Folder $program $target
        $time = $null
        if (-not $seen.Problem -and [Watch]::BringToFront($seen.Window)) {
            $files = [Collections.Specialized.StringCollection]::new()
            $null = $files.Add($source)
            [Windows.Forms.Clipboard]::SetFileDropList($files)
            # Ctrl+V
            $time = Measure-Copy "$target\small files" $whole { [Watch]::Press($seen.Window, (0x11, 0x56)) }
        }
        Add-Number $name $program 'ms' $time $(if (-not $time) { 'did not paste, or did not get the keyboard' })
        # A message about the end of the copy may still be there.
        Start-Sleep 1
        Close-Window $program $seen
        Remove-Item -Recurse -Force $target
    }
    $robocopy = @{ Name = 'robocopy, for comparison' }
    for ($round = 0; $round -lt $Runs; $round++) {
        $target = "$temp\robocopy $round"
        $time = Measure-Copy $target $whole { $null = robocopy $source $target /E /R:0 }
        Add-Number $name $robocopy 'ms' $time
        Remove-Item -Recurse -Force $target
    }
    [Windows.Forms.Clipboard]::Clear()
}

function Test-Find {
    $folder = "$temp\names $id"
    foreach ($part in 1..100) { New-Files "$folder\part $part" 100 0 }
    # A new name each time, so that no program can remember the answer.
    foreach ($round in 0..($Runs - 1)) { [IO.File]::WriteAllText("$folder\part 50\needle$id-$round.txt", '') }
    Invoke-Rounds $Runs {
        param($program, $round)
        if (-not $program.Find) { return }
        $seen = Open-Folder $program $folder
        if (-not $seen.Problem) {
            Wait-Rest $seen.Process
            $picture = if (-not $round) { "$results\Find a name - $($program.Name).png" }
            $found = if ([Watch]::BringToFront($seen.Window)) {
                [Watch]::Type($seen.Window, $program.Find, "needle$id-$round", $program.Enter, $quiet, $limit, $picture)
            }
            $problem = if (-not $found) { 'did not get the keyboard' } else { $found.Problem }
            Add-Number 'Find a name' $program 'ms' $(if (-not $problem) { $found.Ready }) $problem
        }
        Close-Window $program $seen
    }
}

# Copies of our app with other settings. They are not compared with other programs.
$own = [Collections.Generic.List[object]]::new()
$programs = [Collections.Generic.List[object]]::new()
Get-Programs | ForEach-Object { $programs.Add($_) }
try {
    $pc = Get-Pc
    $busy = (Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average
    if ($busy -gt 10) { Write-Warning "This PC is busy ($busy %). The numbers will not be good." }

    Write-Output "Making the test files in $temp"
    New-Files "$temp\few $id" 20 0
    foreach ($count in $Folders) { New-Files "$temp\many $count $id" $count 0 }

    # Not counted: the first start reads the program from the disk, and ours reads the names on all drives.
    foreach ($program in $programs) {
        $seen = Open-Folder $program "$temp\few $id"
        if ($seen.Problem) { $program.Failed = $true; Add-Number 'First start' $program 'ms' $null $seen.Problem }
        else { Wait-Rest $seen.Process }
        Close-Window $program $seen
    }

    if ($Parts -contains 'Open') {
        Test-Open 'Start with 20 files' "$temp\few $id"
        foreach ($count in $Folders) { Test-Open "Start with $count files" "$temp\many $count $id" }
    }
    if ($Parts -contains 'Idle') { Test-Idle "$temp\few $id" }
    if ($Parts -contains 'Scroll') { Test-Scroll }
    if ($Keyboard -and $Parts -contains 'Copy') { Test-Copy }
    if ($Keyboard -and $Parts -contains 'Find') { Test-Find }
    foreach ($program in @($programs) + $own | Where-Object Data) { Add-OwnTimes $program }
    $verdicts = @(Get-Verdicts)
    Write-Report $pc $verdicts
}
finally {
    foreach ($program in @($programs) + $own) { Stop-Started $program }
    # Only our own folder, and in it everything but the results.
    Get-ChildItem $temp | Where-Object Name -ne 'results' | Remove-Item -Recurse -Force
}
$broken = @($verdicts | Where-Object Broken)
if ($broken) {
    Write-Warning "$($broken.Count) of our limits are broken: $(($broken | ForEach-Object Name) -join '; ')"
    exit 1
}
