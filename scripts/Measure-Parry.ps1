# Windows PowerShell 5.1. Read-only summary of the analysis CSV.
param([string]$Path = (Join-Path $env:TEMP 'er_parry.csv'))
$ErrorActionPreference = 'Stop'
$groups = @{}
$frames = 0
$dropped = 0
Import-Csv -LiteralPath $Path | ForEach-Object {
    $row = $_
    if ($row.owner -eq 'frame') {
        $frames++
        $dropped = [Math]::Max([long]$dropped, [long]$row.dropped)
    } elseif ($row.owner -in 'player','bullet') {
        $key = "$($row.anim)/$($row.owner)/$($row.attack)/$($row.hit_type)/$($row.shape)/$($row.kind)/$($row.full)"
        if (-not $groups.ContainsKey($key)) {
            $groups[$key] = [PSCustomObject]@{
                Anim = $row.anim
                Owner = $row.owner
                Attack = $row.attack
                Type = $row.hit_type
                Shape = $row.shape
                Kind = $row.kind
                Full = $row.full
                Nodes = 0
                Drawn = 0
                RadiusMin = $null
                RadiusMax = $null
                MaxCenterToEdge = $null
                ParamCompared = 0
                RadiusDiff = 0
            }
        }
        $g = $groups[$key]
        $g.Nodes++
        if ($row.drawn -eq 'true') { $g.Drawn++ }
        if ($row.shape -in 'sphere','capsule' -and $row.radius) {
            $r = [double]$row.radius
            if ($null -eq $g.RadiusMin -or $r -lt $g.RadiusMin) { $g.RadiusMin = $r }
            if ($null -eq $g.RadiusMax -or $r -gt $g.RadiusMax) { $g.RadiusMax = $r }
            foreach ($end in 'a','b') {
                $dx = [double]$row.($end+'x') - [double]$row.px
                $dy = [double]$row.($end+'y') - [double]$row.py
                $dz = [double]$row.($end+'z') - [double]$row.pz
                $edge = [Math]::Round([Math]::Sqrt($dx*$dx+$dy*$dy+$dz*$dz)+$r,4)
                if ($edge -gt $g.MaxCenterToEdge) { $g.MaxCenterToEdge = $edge }
            }
            if ($row.closest_param_radius) {
                $g.ParamCompared++
                if ([Math]::Abs($r - [double]$row.closest_param_radius) -gt 0.001) { $g.RadiusDiff++ }
            }
        }
    }
}
if ($frames -eq 0) { throw 'No frame markers in trace.' }
if ($dropped) { Write-Warning "Queue dropped $dropped records since launch." }
if ($groups.Count -eq 0) { Write-Warning "No active player shapes in $frames frames." }
$groups.Values | Sort-Object Anim,Owner,Attack,Type
