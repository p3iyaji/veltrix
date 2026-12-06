# Signs one file with Azure Artifact Signing (formerly Trusted Signing; E10-02). Tauri calls it
# for every binary it signs (src-tauri/tauri.windows-signing.conf.json): the app, the engine
# sidecar, the uninstaller and the setup. The key never leaves Microsoft's HSMs: signtool hands
# the digest to the Artifact Signing client library, which signs it as the identity azure/login
# signed in with (OIDC, no stored secret). The release workflow sets:
#   ARTIFACT_SIGNING_DLIB      path to Azure.CodeSigning.Dlib.dll
#   ARTIFACT_SIGNING_METADATA  path to the metadata JSON (endpoint, account, certificate profile)
param([Parameter(Mandatory = $true)][string]$Path)
$ErrorActionPreference = 'Stop'

$dlib = $env:ARTIFACT_SIGNING_DLIB
$metadata = $env:ARTIFACT_SIGNING_METADATA
if (-not $dlib -or -not (Test-Path $dlib)) { throw 'ARTIFACT_SIGNING_DLIB is not set to the signing library' }
if (-not $metadata -or -not (Test-Path $metadata)) { throw 'ARTIFACT_SIGNING_METADATA is not set to the metadata file' }

# The newest x64 signtool from the Windows SDK on the runner.
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
  Sort-Object { [version]($_.Directory.Parent.Name) } -Descending |
  Select-Object -First 1
if (-not $signtool) { throw 'signtool.exe was not found in the Windows SDK' }

& $signtool.FullName sign /v /fd SHA256 /tr 'http://timestamp.acs.microsoft.com' /td SHA256 /dlib $dlib /dmdf $metadata $Path
if ($LASTEXITCODE -ne 0) { throw "signtool could not sign $Path (exit $LASTEXITCODE)" }
