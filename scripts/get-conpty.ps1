# Downloads Microsoft's latest ConPTY (conpty.dll + OpenConsole.exe) from NuGet
# and installs it in %LOCALAPPDATA%\mittens\conpty, where every mittens.exe
# finds it, wherever it lives and however often you rebuild.
#
# Why: the ConPTY built into Windows is older and slower. The NuGet one is the
# same code Windows Terminal ships. WezTerm does the same thing.
#
# Run it once (from any folder):
#   powershell -ExecutionPolicy Bypass -File .\scripts\get-conpty.ps1
# Run it again later to update. `mittens --bench` shows which ConPTY is in use.

param(
    [string]$Dest = (Join-Path $env:LOCALAPPDATA 'mittens\conpty')
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # makes Invoke-WebRequest much faster

$id = 'microsoft.windows.console.conpty'
$feed = "https://api.nuget.org/v3-flatcontainer/$id"

# Newest stable version (skip previews like 1.25.0-preview).
$version = (Invoke-RestMethod "$feed/index.json").versions |
    Where-Object { $_ -notmatch '-' } |
    Select-Object -Last 1
Write-Host "Downloading ConPTY $version ..."

$work = Join-Path $env:TEMP "mittens-conpty-$version"
$zip = "$work.zip"   # a .nupkg is a zip file
Invoke-WebRequest "$feed/$version/$id.$version.nupkg" -OutFile $zip
Expand-Archive $zip $work -Force

New-Item -ItemType Directory -Force $Dest | Out-Null
foreach ($name in 'conpty.dll', 'OpenConsole.exe') {
    $file = Get-ChildItem $work -Recurse -Filter $name |
        Where-Object { $_.FullName -match '\\(win-)?x64\\' } |
        Select-Object -First 1
    if (-not $file) { throw "$name (x64) was not found in the package" }
    try {
        Copy-Item $file.FullName $Dest -Force
    } catch {
        throw "Could not replace $name. Close every mittens window and run this again."
    }
}
Set-Content (Join-Path $Dest 'VERSION.txt') $version

Remove-Item $zip, $work -Recurse -Force
Write-Host "Installed ConPTY $version in $Dest"
Write-Host "Start mittens again to use it. Check with: mittens --bench (the title bar says 'ConPTY $version')."
