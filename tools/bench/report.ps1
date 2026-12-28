# What PC this is, and the table of results. Used by bench.ps1.

function Get-Pc {
    $system = Get-CimInstance Win32_OperatingSystem
    $build = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
    $disk = Get-Partition -DriveLetter $temp[0] -ErrorAction Ignore | Get-Disk | Select-Object -First 1
    $defender = try { (Get-MpComputerStatus -ErrorAction Stop).RealTimeProtectionEnabled } catch { 'not known' }
    $battery = [Windows.Forms.SystemInformation]::PowerStatus.PowerLineStatus
    $screens = Get-CimInstance Win32_VideoController | Where-Object CurrentRefreshRate | ForEach-Object {
        "$($_.Name), $($_.CurrentHorizontalResolution) x $($_.CurrentVerticalResolution), $($_.CurrentRefreshRate) Hz" }
    [ordered]@{
        'Processor' = (Get-CimInstance Win32_Processor | ForEach-Object { "$($_.Name.Trim()), $($_.NumberOfCores) cores" }) -join '; '
        'Memory' = '{0:N0} GB' -f ($system.TotalVisibleMemorySize / 1MB)
        'Disk of the test files' = "$($disk.FriendlyName), $($disk.BusType)"
        'Graphics and screen' = $screens -join '; '
        'Windows' = "$($system.Caption) $($build.DisplayVersion), build $($build.CurrentBuild).$($build.UBR)"
        'Power' = "mains: $battery; $((powercfg /getactivescheme) -replace '^.*\((.*)\).*$', '$1')"
        'Real-time virus protection' = "$defender"
    }
}

function Get-Part([double[]] $sorted, [double] $part) {
    $at = $part * ($sorted.Count - 1)
    $low = [Math]::Floor($at)
    $sorted[$low] + ($at - $low) * ($sorted[[Math]::Ceiling($at)] - $sorted[$low])
}

function Write-Report($pc, $verdicts) {
    $lines = @('# Results', '', "$(Get-Date -Format 'yyyy-MM-dd HH:mm'), $Runs runs of each test", '')
    $lines += $pc.Keys | ForEach-Object { "- $($_): $($pc[$_])" }
    $lines += ''
    foreach ($program in @($programs) + $own) {
        $file = Get-Item $program.Path
        $lines += '- {0}: version {1}, {2:N1} MB' -f $program.Name, $file.VersionInfo.ProductVersion, ($file.Length / 1MB)
    }
    foreach ($test in $numbers | Group-Object Test) {
        $lines += '', "## $($test.Name)", '', '| Program | Median | Middle half | Lowest to highest | Runs |', '|---|---|---|---|---|'
        foreach ($group in $test.Group | Group-Object Program) {
            $good = [double[]]@($group.Group | Where-Object { $null -ne $_.Value } | ForEach-Object Value | Sort-Object)
            $notes = @($group.Group.Note | Where-Object { $_ } | Select-Object -Unique) -join ', '
            $name = if ($notes) { "$($group.Name) ($notes)" } else { $group.Name }
            if ($good.Count -eq 0) { $lines += "| $name | not measured | | | 0 |"; continue }
            $lines += '| {0} | {1:N1} {2} | {3:N1} to {4:N1} | {5:N1} to {6:N1} | {7} |' -f $name, (Get-Part $good 0.5),
                $group.Group[0].Unit, (Get-Part $good 0.25), (Get-Part $good 0.75), $good[0], $good[-1], $good.Count
        }
    }
    $lines += Format-Verdicts $verdicts
    $lines += '', 'How this was measured, and what it does not say: tools/bench/README.md'
    [IO.File]::WriteAllLines("$results\results.md", $lines)
    $numbers | Export-Csv -NoTypeInformation -Encoding UTF8 "$results\every run.csv"
    $lines
    ''
    "Every number, and a picture of each program's first run: $results"
}
