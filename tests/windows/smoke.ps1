# Smoke test for a real Windows PC.
#
#   powershell -ExecutionPolicy Bypass -File tests\windows\smoke.ps1
#
# It runs the automatic tests, builds mittens, starts it on a set of known
# screens with both renderers and saves a picture of each window. At the end
# it zips them to target\smoke.zip: send that file to whoever is helping you
# and they can see what mittens really looks like on your PC.
#
# Keep the PC unlocked and don't put other windows in front while it runs
# (about a minute): the pictures are taken from the screen.

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
$root = Get-Location
$out  = Join-Path $root 'target\smoke'
$exe  = Join-Path $root 'target\release\mittens.exe'
$failed = @()

function Step($text) { Write-Host "`n== $text" -ForegroundColor Cyan }

Step 'cargo test'
cargo test
if ($LASTEXITCODE -ne 0) { $failed += 'cargo test' }

Step 'cargo build --release'
cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'the build failed' }

if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory $out | Out-Null

Step 'basic commands'
Start-Process -Wait -NoNewWindow -FilePath $exe -ArgumentList '--version'
Start-Process -Wait -NoNewWindow -FilePath $exe -ArgumentList '--list-shells'

Add-Type -AssemblyName System.Drawing
function Shot($name, $arguments) {
    $bmp = Join-Path $out "$name.bmp"
    $png = Join-Path $out "$name.png"
    $all = @($arguments) + @('--screenshot', "`"$bmp`"", '--exit-after', '4500')
    $p = Start-Process -Wait -PassThru -FilePath $exe -ArgumentList $all
    if ($p.ExitCode -ne 0 -or -not (Test-Path $bmp)) {
        Write-Host "  FAILED  $name (exit code $($p.ExitCode))" -ForegroundColor Red
        $script:failed += $name
        return
    }
    $img = [System.Drawing.Image]::FromFile($bmp)
    $img.Save($png, [System.Drawing.Imaging.ImageFormat]::Png)
    $img.Dispose()
    Remove-Item $bmp
    Write-Host "  ok      $name"
}

$fx = Join-Path $root 'tests\fixtures'
Step 'screenshots'
foreach ($renderer in 'gpu', 'gdi') {
    Shot "session-$renderer" @('--renderer', $renderer, '--replay', "`"$fx\shell_session.ans`"")
    Shot "nvim-$renderer"    @('--renderer', $renderer, '--replay', "`"$fx\nvim_like.ans`"")
    Shot "icons-$renderer"   @('--renderer', $renderer, '--replay', "`"$fx\icons.ans`"")
    Shot "colors-$renderer"  @('--renderer', $renderer, '--replay', "`"$fx\colors.ans`"")
    Shot "unicode-$renderer" @('--renderer', $renderer, '--replay', "`"$fx\unicode_wide.ans`"")
    Shot "splits-$renderer"  @('--renderer', $renderer, '--replay', "`"$fx\shell_session.ans`"", '--commands', 'split_right,split_down')
    Shot "tabs-$renderer"    @('--renderer', $renderer, '--replay', "`"$fx\shell_session.ans`"", '--commands', 'split_right,new_tab,split_down,new_tab,tab_2')
}
# A real shell: your default one, then cmd.
Shot 'shell-default' @('--renderer', 'auto')
Shot 'shell-cmd'     @('--renderer', 'auto', '--shell', 'cmd')

Step 'zip'
$zip = Join-Path $root 'target\smoke.zip'
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path "$out\*" -DestinationPath $zip

if ($failed.Count -gt 0) {
    Write-Host "`nFAILED: $($failed -join ', ')" -ForegroundColor Red
    Write-Host "Pictures: $zip"
    exit 1
}
Write-Host "`nAll good. Pictures: $zip" -ForegroundColor Green
