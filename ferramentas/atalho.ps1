# Cria o atalho do ByTune no Menu Iniciar do usuario atual.
$exe = Join-Path (Split-Path $PSScriptRoot) 'target\release\bytune.exe'
if (-not (Test-Path $exe)) { Write-Error "Compile antes: cargo build --release"; exit 1 }
$atalho = Join-Path ([Environment]::GetFolderPath('Programs')) 'ByTune.lnk'
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($atalho)
$s.TargetPath = $exe
$s.WorkingDirectory = Split-Path $exe
$s.IconLocation = "$exe,0"
$s.Description = 'Player leve para o Spotify'
$s.Save()
Write-Output "Atalho criado: $atalho"
