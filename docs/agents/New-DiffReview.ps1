#requires -Version 7.4
# Build a new review-only example under the selected mone-agents folder.
param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$target = Join-Path ([IO.Path]::GetFullPath($Directory, $PWD.Path)) 'diff-review'
if (Test-Path -LiteralPath $target) { throw "Folder already exists: $target" }
New-Item -ItemType Directory -Path $target | Out-Null
$exe = Join-Path $target 'agent.exe'
$compiler = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
& $compiler /nologo /codepage:65001 /platform:x64 /reference:System.Web.Extensions.dll "/out:$exe" (Join-Path $PSScriptRoot 'DiffReview.cs')
$manifest = [ordered]@{
    protocol = 1
    name = 'DiffReview'
    version = '1.0.0'
    roles = @('review')
    sha256 = (Get-FileHash -LiteralPath $exe).Hash.ToLowerInvariant()
}
$manifest | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $target 'agent.json') -Encoding utf8NoBOM
Write-Output $target
