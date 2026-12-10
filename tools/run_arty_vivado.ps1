# Launch Windows Vivado on a generated board project, including projects on WSL.
param(
    [Parameter(Mandatory = $true)][string]$BoardProject,
    [string]$Vivado = "vivado.bat"
)
$ErrorActionPreference = "Stop"
$exe = (Get-Command $Vivado -CommandType Application -ErrorAction Stop).Source
$board = (Resolve-Path -LiteralPath $BoardProject).Path
$root = Join-Path ([IO.Path]::GetTempPath()) ("bio2rtl-arty-" + [guid]::NewGuid().ToString("N"))
$work = Join-Path $root "board"
New-Item -ItemType Directory -Path $work -Force | Out-Null
Copy-Item -LiteralPath (Join-Path (Split-Path $board) "core.sv") -Destination $root
foreach ($name in @("build.tcl", "pins.xdc", "top.sv")) {
    Copy-Item -LiteralPath (Join-Path $board $name) -Destination $work
}
Write-Host "Windows build directory: $work"
Get-FileHash (Join-Path $root "core.sv")
Push-Location $work
try {
    & $exe -mode batch -source build.tcl
    if ($LASTEXITCODE -ne 0) { throw "Vivado failed ($LASTEXITCODE); see $work\vivado.log" }
    foreach ($name in @("utilization.rpt","timing.rpt","route.rpt","top.bit","bitstream.ok")) {
        if (!(Test-Path -LiteralPath $name -PathType Leaf)) { throw "Missing result: $name" }
    }
    Get-FileHash top.bit
} finally {
    Pop-Location
}
