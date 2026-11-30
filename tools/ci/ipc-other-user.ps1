# E04-01 on Windows CI: another local user can neither connect to the engine's pipe nor add an
# instance of it (squatting). Usage: ipc-other-user.ps1 -Exe <veltrix-engine.exe>
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = "Stop"
$pub = "C:\Users\Public\vx-ipc-$PID"
New-Item -ItemType Directory -Force -Path $pub | Out-Null
$data = Join-Path $env:RUNNER_TEMP "vx-ou-$PID"
New-Item -ItemType Directory -Force -Path $data | Out-Null
$user = "vxother$PID"
$fail = 0

# Runs as the other user. Exit 2 = access denied (expected), 1 = it worked, 3 = other error.
@'
param([string]$Name, [string]$Mode)
try {
  if ($Mode -eq "connect") {
    $c = New-Object System.IO.Pipes.NamedPipeClientStream(".", $Name, [System.IO.Pipes.PipeDirection]::InOut)
    $c.Connect(3000); "CONNECTED"; exit 1
  } else {
    $s = New-Object System.IO.Pipes.NamedPipeServerStream($Name, [System.IO.Pipes.PipeDirection]::InOut, -1)
    "CREATED AN INSTANCE"; exit 1
  }
} catch [System.UnauthorizedAccessException] { "DENIED: $($_.Exception.Message)"; exit 2 }
catch { "OTHER: $($_.Exception.GetType().FullName): $($_.Exception.Message)"; exit 3 }
'@ | Set-Content -Path "$pub\probe.ps1" -Encoding UTF8

$saved = $env:LOCALAPPDATA
$env:LOCALAPPDATA = $data
$engine = Start-Process -FilePath (Resolve-Path $Exe) -ArgumentList "serve" -PassThru -NoNewWindow `
  -RedirectStandardError "$pub\engine.err"
$env:LOCALAPPDATA = $saved
try {
  $info = Join-Path $data "Veltrix\run\engine.json"
  for ($i = 0; $i -lt 100 -and -not (Test-Path $info); $i++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 200
  $endpoint = (Get-Content $info -Raw | ConvertFrom-Json).endpoint
  $name = $endpoint -replace '^\\\\\.\\pipe\\', ''
  Write-Output "engine PID $($engine.Id), endpoint $endpoint"

  $pw = "Vx!" + [guid]::NewGuid().ToString("N").Substring(0, 20) + "aA1"
  $secure = ConvertTo-SecureString $pw -AsPlainText -Force
  New-LocalUser -Name $user -Password $secure -PasswordNeverExpires -AccountNeverExpires | Out-Null
  $cred = New-Object System.Management.Automation.PSCredential("$env:COMPUTERNAME\$user", $secure)

  foreach ($mode in @("connect", "squat")) {
    $p = Start-Process -FilePath "powershell.exe" -Credential $cred -WorkingDirectory $pub -PassThru -Wait `
      -ArgumentList "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "$pub\probe.ps1", $name, $mode `
      -RedirectStandardOutput "$pub\$mode.txt" -RedirectStandardError "$pub\$mode.err"
    $out = ((Get-Content "$pub\$mode.txt" -Raw) + (Get-Content "$pub\$mode.err" -Raw)) -replace "`r?`n", " "
    if ($p.ExitCode -eq 2) { Write-Output "PASS other user can't $mode`: $out" }
    else { Write-Output "FAIL other user $mode`: exit $($p.ExitCode): $out"; $fail = 1 }
  }
} finally {
  Stop-Process -Id $engine.Id -Force -ErrorAction SilentlyContinue
  Remove-LocalUser -Name $user -ErrorAction SilentlyContinue
}
exit $fail
