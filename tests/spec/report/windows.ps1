# Run with Windows PowerShell from a WSL checkout opened by UNC path.
param([Parameter(Mandatory=$true)][string]$Root)
$ErrorActionPreference = "Continue"
$edge = Join-Path ${env:ProgramFiles(x86)} "Microsoft\Edge\Application\msedge.exe"
$profileDir = Join-Path $env:TEMP ("bio2spec-render-" + [Guid]::NewGuid().ToString("N"))
$folder = Join-Path $Root "docs\report-design"
$flags = @("--headless", "--disable-gpu", "--no-first-run", "--disable-sync", "--disable-background-networking",
           "--disable-component-update", "--user-data-dir=$profileDir", "--window-size=1366,768", "--virtual-time-budget=1500")
$record = [ordered]@{}
try {
    foreach ($demo in @("counter_capture_8bit","serial_pdm_8bit")) {
        $report = Join-Path $Root "examples\$demo\report\report.html"
        $url = ([Uri]::new($report)).AbsoluteUri
        if (-not $url.StartsWith("file://") -or -not ([Uri]$url).IsUnc) { throw "Expected a WSL UNC file URL" }
        $dom = & $edge @flags "--dump-dom" $url 2>$null | Out-String
        if ($LASTEXITCODE -ne 0 -or !$dom.Contains('aria-current="location"') -or !$dom.Contains('id="rate-input"')) {
            throw "Did not render the interactive report for $demo"
        }
        $shot = Join-Path $profileDir "$demo-edge.png"
        & $edge @flags "--screenshot=$shot" $url 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0 -or !(Test-Path $shot)) { throw "Missing screenshot for $demo" }
        Copy-Item -LiteralPath $shot -Destination (Join-Path $folder "$demo-edge.png") -Force -ErrorAction Stop
        $record[$demo] = [ordered]@{ rendered = $true; navigation_script = $true; transport = "file over WSL UNC" }
    }
    $record['browser'] = (Get-Item $edge).VersionInfo.ProductVersion
    $json = ($record | ConvertTo-Json) -replace "`r`n", "`n"
    [IO.File]::WriteAllText((Join-Path $folder "windows-edge.json"), $json + "`n", [Text.UTF8Encoding]::new($false))
} finally {
    # Isolate the test from the personal Edge profile.
    if (Test-Path $profileDir) { Remove-Item -LiteralPath $profileDir -Force -Recurse -ErrorAction SilentlyContinue }
}
