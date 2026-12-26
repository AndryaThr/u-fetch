# Sur une machine jetable : installe la dernière version publiée, puis le paquet de
# `packages` par-dessus, puis désinstalle. Les données restent.
$ErrorActionPreference = 'Stop'
$last = gh release list --exclude-drafts --limit 20 --json tagName --jq '.[].tagName' |
  Where-Object { $_ -ne $env:PUBLISH } | Select-Object -First 1
if (-not $last) { 'aucune version publiée : rien à mettre à jour'; exit 0 }
gh release download $last --dir previous --pattern 'u-fetch-*-setup.exe'

$dir = Join-Path $env:RUNNER_TEMP 'u-fetch'
$data = Join-Path $env:LOCALAPPDATA 'u-fetch'
New-Item -ItemType Directory -Force $data | Out-Null
Set-Content (Join-Path $data 'temoin.txt') 'garde'
foreach ($folder in 'previous', 'packages') {
  $setup = Get-ChildItem $folder -Recurse -Filter 'u-fetch-*-setup.exe' # `packages` : rangés par version
  Start-Process $setup.FullName -ArgumentList '/S', "/D=$dir" -Wait
  if (-not (Test-Path "$dir/u-fetch.exe")) { throw "$($setup.Name) : application absente" }
  $expected = $setup.Name -replace '^u-fetch-(.+)-setup\.exe$', '$1'
  $found = & "$dir/ufetch.exe" --version
  if (-not "$found".Contains($expected)) { throw "$found au lieu de $expected" }
}
# Le désinstalleur se copie ailleurs et rend la main aussitôt.
Start-Process "$dir/uninstall.exe" -ArgumentList '/S' -Wait
$limit = (Get-Date).AddMinutes(2)
while ((Test-Path "$dir/u-fetch.exe") -and (Get-Date) -lt $limit) { Start-Sleep -Milliseconds 500 }
if (Test-Path "$dir/u-fetch.exe") { throw 'désinstallation incomplète' }
if (-not (Test-Path (Join-Path $data 'temoin.txt'))) { throw 'données supprimées' }
"mise à jour depuis $last réussie"
