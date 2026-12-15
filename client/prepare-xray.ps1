$ErrorActionPreference = 'Stop'
$version = 'v26.11.9'
$base = "https://github.com/XTLS/Xray-core/releases/download/$version"
$archive = Join-Path $env:TEMP 'cybertunnel-xray-windows.zip'
$extract = Join-Path $env:TEMP 'cybertunnel-xray-extract'
try {
  Invoke-WebRequest "$base/Xray-windows-64.zip" -OutFile $archive
  $expected = '1262522266337b824f07beb8e1375786b437683b3890105469088f8e17e0a69d'
  if ((Get-FileHash -Algorithm SHA256 $archive).Hash -ne $expected) { throw 'Xray archive SHA-256 mismatch' }
  if (Test-Path $extract) { Remove-Item $extract -Recurse -Force }
  Expand-Archive $archive -DestinationPath $extract
  New-Item -ItemType Directory -Force src-tauri/core | Out-Null
  Copy-Item (Join-Path $extract 'xray.exe') 'src-tauri/core/xray.exe' -Force
  Copy-Item (Join-Path $extract 'wintun.dll') 'src-tauri/core/wintun.dll' -Force
  Copy-Item (Join-Path $extract 'LICENSE-Wintun') 'src-tauri/core/LICENSE-Wintun.txt' -Force
  Copy-Item (Join-Path $extract 'LICENSE') 'src-tauri/core/LICENSE-Xray.txt' -Force
  Write-Host "Prepared Xray $version."
} finally {
  Remove-Item $archive -Force -ErrorAction SilentlyContinue
  Remove-Item $extract -Recurse -Force -ErrorAction SilentlyContinue
}
