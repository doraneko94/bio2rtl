param([Parameter(Mandatory)][string]$Xous,[Parameter(Mandatory)][string]$Output)
$ErrorActionPreference='Stop'
$here=$PSScriptRoot
$dst=Join-Path $env:TEMP ('bio-performance-console-'+[guid]::NewGuid().ToString('N'))
git clone --quiet --local --no-hardlinks $Xous $dst
if ($LASTEXITCODE) {throw 'Cannot create isolated Xous checkout'}
robocopy $Xous $dst /E /XD target .git /NFL /NDL /NJH /NJS /NP | Out-Null
if ($LASTEXITCODE -ge 8) {throw 'Source overlay failed'}
python (Join-Path $here '../../counter_capture_8bit/console/install.py') $dst
if ($LASTEXITCODE) {throw 'Counter install failed'}
python (Join-Path $here 'install.py') $dst
if ($LASTEXITCODE) {throw 'Performance install failed'}
Set-Location $dst
Write-Output "Build checkout $dst"
cmd /c 'cargo xtask dabao dabao-console > performance-build.log 2>&1'
if ($LASTEXITCODE) {Get-Content performance-build.log -Tail 30; throw 'Xous build failed'}
Copy-Item target/riscv32imac-unknown-xous-elf/release/apps.uf2 $Output
Get-FileHash $Output
