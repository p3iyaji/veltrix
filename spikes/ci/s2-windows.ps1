# Spike S2 on Windows: engine named pipe security. Runs the server, then tries to connect as a
# different local user (must be refused by the DACL). Usage: s2-windows.ps1 <path-to-exe>
param([string]$Exe)
$ErrorActionPreference = "Stop"
$pub = "C:\Users\Public\veltrix-s2"
New-Item -ItemType Directory -Force -Path $pub | Out-Null
Copy-Item $Exe "$pub\s2.exe" -Force
$pipe = "\\.\pipe\veltrix-s2-$PID"

# A second local user (throwaway, runner only)
$pw = "Vx!" + [guid]::NewGuid().ToString("N").Substring(0, 20) + "aA1"
New-LocalUser -Name veltrixspike -Password (ConvertTo-SecureString $pw -AsPlainText -Force) -PasswordNeverExpires -AccountNeverExpires | Out-Null
$cred = New-Object System.Management.Automation.PSCredential("$env:COMPUTERNAME\veltrixspike", (ConvertTo-SecureString $pw -AsPlainText -Force))

$server = Start-Process -FilePath "$pub\s2.exe" -ArgumentList "pipe-server", $pipe, "25" `
  -RedirectStandardOutput "$pub\server.txt" -RedirectStandardError "$pub\server.err" -PassThru -NoNewWindow
for ($i = 0; $i -lt 60; $i++) { if ((Test-Path "$pub\server.txt") -and (Select-String -Path "$pub\server.txt" -Pattern "^READY" -Quiet)) { break }; Start-Sleep -Milliseconds 500 }

try {
  $client = Start-Process -FilePath "$pub\s2.exe" -ArgumentList "pipe-client", $pipe -Credential $cred `
    -RedirectStandardOutput "$pub\client.txt" -RedirectStandardError "$pub\client.err" -PassThru -Wait -WorkingDirectory $pub
  $code = $client.ExitCode
  $out = (Get-Content "$pub\client.txt" -Raw) -replace "`r?`n", " "
  $status = if ($code -eq 2) { "PASS" } else { "FAIL" }
  Write-Output "RESULT s2-other-user-refused $status exit=$code $out"
} catch {
  Write-Output "RESULT s2-other-user-refused INFO could not start a process as another user: $_"
}
try {
  $sq = Start-Process -FilePath "$pub\s2.exe" -ArgumentList "pipe-squat", $pipe -Credential $cred `
    -RedirectStandardOutput "$pub\squat.txt" -RedirectStandardError "$pub\squat.err" -PassThru -Wait -WorkingDirectory $pub
  $out = (Get-Content "$pub\squat.txt" -Raw) -replace "`r?`n", " "
  $status = if ($sq.ExitCode -eq 2) { "PASS" } else { "FAIL" }
  Write-Output "RESULT s2-other-user-cannot-squat $status exit=$($sq.ExitCode) $out"
} catch {
  Write-Output "RESULT s2-other-user-cannot-squat INFO could not start a process as another user: $_"
}
$server.WaitForExit(40000) | Out-Null
Get-Content "$pub\server.txt"
if (Test-Path "$pub\server.err") { Get-Content "$pub\server.err" | Select-Object -First 5 | ForEach-Object { "SERVER-ERR $_" } }
Remove-LocalUser -Name veltrixspike
