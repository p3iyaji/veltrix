# Checks a Windows release setup (E10-02): installs it silently into a throwaway folder, checks
# what it installed, smoke-tests the installed app with its engine (tools/ci/desktop-smoke.sh)
# or, when elevated (GitHub's runners), checks that the installed engine refuses to run, then
# uninstalls it.
#   check-windows.ps1 -Setup <path to the NSIS setup .exe> -Signed <$true|$false>
# Signed builds: the setup, the app, the engine and the uninstaller have valid Authenticode
# signatures with a timestamp, all from the same publisher.
param(
  [Parameter(Mandatory = $true)][string]$Setup,
  [Parameter(Mandatory = $true)][bool]$Signed
)
$ErrorActionPreference = 'Stop'
function Fail($message) { Write-Output "::error::$message"; exit 1 }

if (-not (Test-Path $Setup)) { Fail "no setup at $Setup" }
$dir = Join-Path $env:RUNNER_TEMP ("veltrix-install-" + [guid]::NewGuid().ToString('N').Substring(0, 8))

# NSIS: /S is silent; /D= must come last, unquoted.
$p = Start-Process -FilePath $Setup -ArgumentList '/S', "/D=$dir" -Wait -PassThru
if ($p.ExitCode -ne 0) { Fail "the setup exited with $($p.ExitCode)" }

$engine = Join-Path $dir 'veltrix-engine.exe'
$uninstaller = Join-Path $dir 'uninstall.exe'
$app = Get-ChildItem $dir -Filter *.exe | Where-Object { $_.Name -notin @('veltrix-engine.exe', 'uninstall.exe') } | Select-Object -First 1
if (-not $app) { Fail "the app's executable isn't in $dir" }
if (-not (Test-Path $engine)) { Fail "the engine sidecar isn't next to the app in $dir" }
if (-not (Test-Path $uninstaller)) { Fail "no uninstaller in $dir" }
Write-Output "Installed $($app.Name) and veltrix-engine.exe into $dir"

if ($Signed) {
  $publishers = @()
  foreach ($file in @($Setup, $app.FullName, $engine, $uninstaller)) {
    $sig = Get-AuthenticodeSignature -FilePath $file
    if ($sig.Status -ne 'Valid') { Fail "$(Split-Path $file -Leaf) isn't validly signed: $($sig.Status) $($sig.StatusMessage)" }
    if (-not $sig.TimeStamperCertificate) { Fail "$(Split-Path $file -Leaf) has no timestamp" }
    $publishers += $sig.SignerCertificate.Subject
  }
  if (($publishers | Select-Object -Unique).Count -ne 1) { Fail "the files are signed by different publishers: $($publishers -join '; ')" }
  Write-Output "Signed by $($publishers[0]), with timestamps."
} else {
  Write-Output 'Unsigned build (no Artifact Signing configuration).'
}

$elevated = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
  [Security.Principal.WindowsBuiltInRole]::Administrator)
if ($elevated) {
  # GitHub's Windows runners run everything elevated, and a shipped engine always refuses to run
  # elevated (Engine Spec §3.3, E03-06; the debug-only override doesn't exist in release builds).
  # So here the check is that the installed engine starts and refuses, with exit code 4.
  $env:LOCALAPPDATA = Join-Path $env:RUNNER_TEMP ("veltrix-home-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
  $proc = Start-Process -FilePath $engine -ArgumentList 'serve' -PassThru -NoNewWindow
  if (-not $proc.WaitForExit(60000)) { $proc.Kill(); Fail 'the installed engine kept running elevated' }
  if ($proc.ExitCode -ne 4) { Fail "the installed engine exited with $($proc.ExitCode), not 4 (refused: elevated)" }
  Write-Output 'The installed engine starts, and refuses to run elevated (exit code 4), as shipped builds must.'
} else {
  # The installed app starts the installed engine (E03-03); the script adds .exe itself.
  $appPath = Join-Path $dir ([IO.Path]::GetFileNameWithoutExtension($app.Name))
  & bash tools/ci/desktop-smoke.sh ($appPath -replace '\\', '/')
  if ($LASTEXITCODE -ne 0) { Fail 'the installed app failed the smoke test' }
}

Get-Process veltrix-engine -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$dir*" } | Stop-Process -Force
$u = Start-Process -FilePath $uninstaller -ArgumentList '/S' -Wait -PassThru
if ($u.ExitCode -ne 0) { Fail "the uninstaller exited with $($u.ExitCode)" }
Write-Output 'Uninstalled.'
