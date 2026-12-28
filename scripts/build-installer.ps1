#requires -Version 7.4
# Only invoked on a freshly staged, verified Windows distribution.
param([Parameter(Mandatory)][string]$Stage, [string]$OutputFile, [string]$Archive)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$source = Join-Path $root 'desktop'
$stagePath = (Resolve-Path -LiteralPath $Stage).Path
$out = if ($OutputFile) { $OutputFile } else { "$stagePath-Setup.exe" }
$compiler = Join-Path $env:SystemRoot 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
$work = Join-Path $root ("target/setup-" + [guid]::NewGuid().ToString("N"))
$payload = Join-Path $work 'package.zip'
$checksum = Join-Path $work 'package.sha256'
New-Item -ItemType Directory -Path $work | Out-Null
if (Test-Path -LiteralPath $out) { throw "Installer already exists: $out" }
if (Get-ChildItem -LiteralPath $stagePath -Recurse -Force -Attributes ReparsePoint) {
    throw 'Unexpected reparse point in the release folder.'
}
[IO.Compression.ZipFile]::CreateFromDirectory($stagePath,$payload,[IO.Compression.CompressionLevel]::Optimal,$false)
[IO.File]::WriteAllText($checksum,(Get-FileHash -LiteralPath $payload -Algorithm SHA256).Hash)
$argsList = @('/nologo','/target:winexe','/platform:x64','/optimize+','/codepage:65001',
    "/out:$out","/win32icon:$root\assets\mOne.ico","/win32manifest:$source\app.manifest",
    '/reference:Microsoft.CSharp.dll','/reference:System.IO.Compression.dll',
    "/resource:$payload,package.zip","/resource:$checksum,package.sha256","$source\Setup.cs")
& $compiler @argsList
if ($LASTEXITCODE -ne 0) { throw 'Installer build failed.' }
$verification = Start-Process -FilePath $out -ArgumentList '--verify' -Wait -PassThru -WindowStyle Hidden
if ($verification.ExitCode -ne 0) { throw 'Installer payload verification failed.' }
if ($Archive) { Copy-Item -LiteralPath $payload -Destination $Archive }
Write-Output $out
