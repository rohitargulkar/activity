# Puts Activity in place, so that Start and Spotlight find it. Run it from a normal terminal.
#   powershell -ExecutionPolicy Bypass -File install.ps1            puts it in place
#   powershell -ExecutionPolicy Bypass -File install.ps1 -Remove    takes it away again
param([switch]$Remove)
$built = Join-Path $PSScriptRoot 'target\release\activity.exe'; $exe = Join-Path $PSScriptRoot 'Activity.exe'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Activity.lnk'
$settings = Join-Path $env:LOCALAPPDATA 'Activity'; $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$open = @(Get-Process activity -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe })
$open | Stop-Process -Force -Confirm:$false; if ($open) { Start-Sleep -Milliseconds 400 }
if ($Remove) {
  foreach ($f in $link, $exe) { if (Test-Path $f) { Remove-Item $f -Confirm:$false } }
  if (Test-Path (Join-Path $settings 'settings.txt')) { Remove-Item (Join-Path $settings 'settings.txt') -Confirm:$false }
  Remove-ItemProperty $run -Name 'Activity' -ErrorAction SilentlyContinue
  'Activity is gone. Its code is still in this folder.'; exit 0
}
if (-not (Test-Path $built)) { 'Run "bash build.sh build --release" first.'; exit 1 }
Copy-Item $built $exe -Force
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($link); $s.TargetPath = $exe; $s.WorkingDirectory = $PSScriptRoot; $s.Description = 'What is using this PC, in plain words'; $s.Save()
if (-not (Test-Path $link)) { 'The shortcut could not be made.'; exit 1 }
'Activity is ready. Open it from Start or Spotlight. It does not start by itself.'
