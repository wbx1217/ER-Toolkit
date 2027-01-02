[CmdletBinding()]
param([switch]$CheckOnly)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$me3 = 'D:\me3-windows-amd64'
$loader = Join-Path $me3 'bin\me3.exe'
$app = Join-Path $root 'target\release\er_toolkit.exe'
$study = Join-Path $root 'target\hud-study'
$dll = Join-Path $study 'release\er_hook.dll'
$profilePath = Join-Path $study 'eldenring-study.me3'
foreach ($path in @($app,$dll,$loader)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "找不到文件 $path" }
}
if (Get-Process -Name eldenring -ErrorAction SilentlyContinue) { throw '请先退出正在运行的游戏。' }
$profileText = @"
profileVersion = "v1"
savefile_exts = []
start_online = false
disable_arxan = true

[[supports]]
game = "eldenring"

[[natives]]
path = '$dll'
optional = false
enabled = true
load_before = []
load_after = []
load_early = false

[[packages]]
enabled = true
path = '$me3\eldenring-mods'
load_after = []
load_before = []

[debug_properties]
"@
[IO.File]::WriteAllText($profilePath,$profileText,[Text.UTF8Encoding]::new($false))
& $loader profile show -f $profilePath
if ($LASTEXITCODE -ne 0) { throw '研究配置检查失败。' }
if ($CheckOnly) { return }
if (-not (Get-Process -Name steam -ErrorAction SilentlyContinue)) { throw '请先打开 Steam 并登录。' }
if (-not (Get-Process -Name er_toolkit -ErrorAction SilentlyContinue)) {
    Start-Process -FilePath $app -WorkingDirectory $root -WindowStyle Normal
}
$start = Get-Date
Start-Process -FilePath $loader -WorkingDirectory $me3 -ArgumentList ('launch -p "' + $profilePath + '"') -WindowStyle Hidden
Write-Host '正在等待游戏加载研究模块，请勿重复启动。'
while (((Get-Date) - $start).TotalSeconds -lt 120) {
    Start-Sleep -Milliseconds 750
    $game = Get-Process -Name eldenring -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $game) { continue }
    $log = Get-ChildItem -LiteralPath $env:TEMP -Filter "er-hud-study-$($game.Id)-*.tsv" |
        Where-Object { $_.CreationTime -ge $start } | Select-Object -First 1
    if ($log) {
        Write-Host '研究模块已加载。进入游戏并锁定敌人后开始记录。'
        Write-Host $log.FullName
        Start-Sleep -Seconds 3
        return
    }
}
throw '未检测到研究记录文件。请检查游戏和工具箱是否启动，先不要重复启动。'
