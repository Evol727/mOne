#requires -Version 7.4
# index.html is the ordered list of local scripts and styles. Resolve it once,
# before compilation, so browser tests and the WebView get the same document.
param([string]$OutputFile)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$source = Join-Path $root 'desktop'
$template = [IO.File]::ReadAllText((Join-Path $source 'index.html'))
$seen = [Collections.Generic.HashSet[string]]::new()
$pattern = '<(script|style)>/\*([A-Z][A-Z0-9_-]*)\*/</\1>|__LOGO__'
$html = [regex]::Replace($template, $pattern, {
    param($slot)
    if ($slot.Value -eq '__LOGO__') {
        return [Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $root 'docs/mOne.png')))
    }
    $tag = $slot.Groups[1].Value
    $extension = if ($tag -eq 'script') { '.js' } else { '.css' }
    $file = $slot.Groups[2].Value.ToLowerInvariant() + $extension
    if (!$seen.Add($file)) { throw "Duplicate desktop resource: $file" }
    $text = [IO.File]::ReadAllText((Join-Path $source $file))
    if ($text -match "</$tag\b") { throw "Escape the closing </$tag> tag in $file" }
    return "<$tag>$text</$tag>"
})
if ($OutputFile) {
    [IO.File]::WriteAllText($OutputFile, $html)
} else {
    # Hidden Windows processes can inherit an ANSI console code page.
    $bytes = [Text.Encoding]::UTF8.GetBytes($html)
    [Console]::OpenStandardOutput().Write($bytes, 0, $bytes.Length)
}
