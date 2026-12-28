# The speed limits of our app, and whether the numbers keep them. Used by bench.ps1.

# Event: how our app logs the time itself, because these moments cannot be seen from outside.
# Worst: every run must keep the limit. Without it the median must, since a PC always has a slow moment.
$limits = @(
    @{ Test = 'First picture of the window, by our log'; Event = 'app.window.first_frame'; Most = 150; Unit = 'ms' }
    @{ Test = 'First rows of a folder, by our log'; Event = 'folder.open.first_rows'; Most = 30; Unit = 'ms' }
    @{ Test = 'Search for each key, by our log'; Event = 'search.run.done'; Most = 30; Unit = 'ms' }
    @{ Test = 'Menu, by our log'; Event = 'menu.open.done'; Most = 50; Unit = 'ms' }
    @{ Test = 'Preview, by our log'; Event = 'preview.open.done'; Most = 80; Unit = 'ms' }
    @{ Test = 'Idle in front, processor'; Most = 0; Unit = '% of one core'; Worst = $true }
    @{ Test = 'Idle behind another window, processor'; Most = 0; Unit = '% of one core'; Worst = $true }
    @{ Test = 'Idle minimised, processor'; Most = 0; Unit = '% of one core'; Worst = $true }
    @{ Test = 'Idle without a window, processor'; Most = 0; Unit = '% of one core'; Worst = $true }
    @{ Test = 'Idle without a window and without the index, processor'; Most = 0; Unit = '% of one core'; Worst = $true }
    @{ Test = 'Idle without a window and without the index, memory'; Most = 60; Unit = 'MB'; Worst = $true }
    # One picture of a screen with 60 Hz takes 16.7 ms.
    @{ Test = 'Scroll through pictures, longest frame'; Most = 17; Unit = 'ms'; Worst = $true }
)

# Adds the times that our app logged while it was measured.
function Add-OwnTimes($program) {
    foreach ($file in Get-ChildItem "$($program.Data)\logs" -File -ErrorAction Ignore) {
        # Unlike ReadAllLines, this can read a log that our app still writes to.
        foreach ($text in Get-Content -LiteralPath $file.FullName -Encoding utf8) {
            # The last line is cut off when the app was ended.
            $line = try { $text | ConvertFrom-Json } catch { continue }
            foreach ($limit in $limits | Where-Object { $_.Event -and $_.Event -eq $line.event }) {
                if ($null -ne $line.ms) { Add-Number $limit.Test $program $limit.Unit $line.ms }
            }
        }
    }
}

# One line for each limit and program: kept, broken or not measured. A limit that was not measured is not kept, but
# it breaks nothing either, because -Parts and -Keyboard choose what is measured.
function Get-Verdicts {
    foreach ($limit in $limits) {
        $ours = $numbers | Where-Object { $_.Test -eq $limit.Test -and $_.Program -like 'Undofold*' }
        if (-not $ours) { [pscustomobject]@{ Name = $limit.Test; Limit = $limit; Value = $null; Broken = $false }; continue }
        foreach ($group in $ours | Group-Object Program) {
            $good = [double[]]@($group.Group | Where-Object { $null -ne $_.Value } | ForEach-Object Value | Sort-Object)
            $value = if (-not $good.Count) { $null } elseif ($limit.Worst) { $good[-1] } else { Get-Part $good 0.5 }
            # A test that ran and has no number did not work.
            $broken = $null -eq $value -or $value -gt $limit.Most
            [pscustomobject]@{ Name = "$($limit.Test) ($($group.Name))"; Limit = $limit; Value = $value; Broken = $broken }
        }
    }
}

function Format-Verdicts($verdicts) {
    '', '## Our limits', '', '| Limit | At most | Measured | |', '|---|---|---|---|'
    foreach ($verdict in $verdicts) {
        $value = if ($null -eq $verdict.Value) { 'not measured' } else { '{0:N1} {1}' -f $verdict.Value, $verdict.Limit.Unit }
        $word = if ($verdict.Broken) { '**broken**' } elseif ($null -ne $verdict.Value) { 'kept' }
        "| $($verdict.Name) | $($verdict.Limit.Most) $($verdict.Limit.Unit) | $value | $word |"
    }
}
