#requires -Version 7.4
# After cargo build --release, run ./scripts/check-desktop.ps1.
# -Prepare installs the test driver only. -BuildView also checks the WebView2 host.
param(
    [string]$Engine = 'target/release/mOne.exe',
    [switch]$Prepare,
    [switch]$BuildView
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if (!$IsWindows) { throw 'The desktop smoke test requires Windows and Microsoft Edge.' }
$priorNodePath = $env:NODE_PATH
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    $exe = (Resolve-Path -LiteralPath $Engine).Path
    node scripts/test-desktop.cjs
    node scripts/test-bridge.cjs
    node scripts/test-agent-roster.cjs

    $stage = New-Item -ItemType Directory -Path target/desktop-check -Force
    if ($BuildView) {
        ./scripts/build-desktop.ps1 -Stage $stage.FullName
    }
    # Use the installed Edge channel, never Playwright's downloaded browser.
    if ($Prepare) {
        npm install --prefix $stage.FullName --no-save --package-lock=false --no-audit --no-fund --ignore-scripts playwright@1.56.1
    }
    $modules = Join-Path $stage.FullName 'node_modules'
    if (Test-Path -LiteralPath $modules) {
        $env:NODE_PATH = (@($modules, $priorNodePath) | Where-Object { $_ }) -join [IO.Path]::PathSeparator
    }
    node scripts/test-workbench.cjs $exe
    node scripts/test-recovery.cjs $exe
} finally {
    $env:NODE_PATH = $priorNodePath
    Pop-Location
}
