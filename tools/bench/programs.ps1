# Which programs are compared, how each one is started with a folder, and what may be stopped. Used by bench.ps1.

# Start: the file to start. Path: the file of the process that has the window. Class: only for File Explorer, whose
# process also owns the desktop. Stays: the process goes on without a window. Find: the keys for its search box.
function New-Program([string] $name, [string] $start, [hashtable] $more = @{}) {
    $program = @{ Name = $name; Start = $start; Path = $start; Arguments = '"{0}"'; Class = $null; Stays = $false
        Data = $null; Find = $null; Enter = $false; Failed = $false; Ours = $true }
    foreach ($key in $more.Keys) { $program[$key] = $more[$key] }
    $program
}

# A copy of our app with a name, a folder for its data and settings of its own. It stays without a window.
function New-Own([string] $file, [string] $name, [string] $settings) {
    $path = "$temp\program\$file.exe"
    Copy-Item "$temp\program\Undofold.exe" $path
    $data = "$temp\data $file"
    $null = New-Item -ItemType Directory $data
    [IO.File]::WriteAllText("$data\settings.json", $settings)
    $program = New-Program $name $path @{ Data = $data; Stays = $settings -notmatch '"keep_running": false' }
    $own.Add($program)
    $program
}

function Get-Programs {
    # A copy with an old date. A newer one would replace the program that this user has installed.
    $copy = "$temp\program\Undofold.exe"
    $null = New-Item -ItemType Directory (Split-Path $copy)
    Copy-Item $App $copy
    (Get-Item $copy).LastWriteTime = '2000-01-01'
    foreach ($data in 'data from nothing', 'data ready') { $null = New-Item -ItemType Directory "$temp\$data" }
    [IO.File]::WriteAllText("$temp\data from nothing\settings.json", '{"keep_running": false}')
    $ctrlK = 0x11, 0x4B
    New-Program 'Undofold, from nothing' $copy @{ Data = "$temp\data from nothing"; Find = $ctrlK }
    # The same file under another name, so that the two can be told apart.
    $ready = "$temp\program\UndofoldReady.exe"
    Copy-Item $copy $ready
    New-Program 'Undofold, already running' $ready @{ Data = "$temp\data ready"; Stays = $true; Find = $ctrlK }

    $opens = (Get-Item 'HKCU:\Software\Classes\Directory\shell\open\command' -ErrorAction Ignore)
    if ($opens -and $opens.GetValue('') -match 'Undofold') {
        Write-Warning 'File Explorer is left out, because Undofold opens folders now. Switch that off in its settings.'
    }
    else {
        $ctrlE = 0x11, 0x45
        New-Program 'File Explorer, already running' "$env:SystemRoot\explorer.exe" @{
            Class = 'CabinetWClass'; Stays = $true; Ours = $false; Find = $ctrlE; Enter = $true }
    }

    $x86 = ${env:ProgramFiles(x86)}
    $others = @(
        @('Total Commander', '/N /L="{0}"', "$env:ProgramFiles\totalcmd\TOTALCMD64.EXE", 'C:\totalcmd\TOTALCMD64.EXE'),
        @('Double Commander', '-L "{0}"', "$env:ProgramFiles\Double Commander\doublecmd.exe"),
        @('FreeCommander', '/L="{0}"', "$x86\FreeCommander XE\FreeCommander.exe"),
        @('XYplorer', '"{0}"', "$x86\XYplorer\XYplorer.exe"),
        @('OneCommander', '"{0}"', "$env:LOCALAPPDATA\OneCommander\OneCommander.exe")
    )
    foreach ($other in $others) {
        $file = $other[2..($other.Count - 1)] | Where-Object { Test-Path $_ } | Select-Object -First 1
        if ($file) { Get-Other $other[0] $file $other[1] }
    }
    foreach ($file in $Also) { Get-Other (Get-Item $file).BaseName (Get-Item $file).FullName '"{0}"' }
}

function Get-Other([string] $name, [string] $file, [string] $arguments) {
    if (Get-Process | Where-Object Path -eq $file) {
        Write-Warning "$name is left out, because you have it open. Close it to compare it."
        return
    }
    New-Program $name $file @{ Arguments = $arguments }
}

# Ends the processes of a program that this script started. None of them ran before, see Get-Other. Never File Explorer.
function Stop-Started($program) {
    if (-not $program.Ours) { return }
    for ($i = 0; $i -lt 30; $i++) {
        $running = @(Get-Process | Where-Object Path -eq $program.Path)
        if (-not $running) { return }
        Start-Sleep -Milliseconds 100
    }
    foreach ($process in $running) { Stop-Process -Id $process.Id -Force -ErrorAction Ignore }
    Start-Sleep -Milliseconds 500
}

function Get-ShellProcess {
    (Get-Process explorer | Where-Object Path -eq "$env:SystemRoot\explorer.exe" | Sort-Object StartTime)[0].Id
}

# Memory that only this process uses, as in the Task Manager.
function Get-Memory([int] $process) {
    $row = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess = $process"
    $row.WorkingSetPrivate / 1MB
}

function Measure-Idle([int] $process, [int] $seconds) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $before = (Get-Process -Id $process).TotalProcessorTime
    Start-Sleep $seconds
    $work = (Get-Process -Id $process).TotalProcessorTime - $before
    @{ Processor = 100 * $work.TotalMilliseconds / $clock.Elapsed.TotalMilliseconds; Memory = Get-Memory $process
        Reserved = (Get-Process -Id $process).PrivateMemorySize64 / 1MB }
}
