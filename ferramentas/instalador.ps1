# Compila o ByTune e gera o instalador em target\. Precisa do NSIS 3 (https://nsis.sourceforge.io).
param([string]$Nsis, [switch]$SemCompilar)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
if (-not $Nsis) {
    $lugares = @("${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:LOCALAPPDATA\tauri\NSIS-3.13\makensis.exe")
    $Nsis = $lugares | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $Nsis) { throw 'Nao achei o NSIS. Instale ou passe o caminho com -Nsis.' }
$linha = Select-String -Path "$raiz\Cargo.toml" -Pattern '^version = "(.+)"' | Select-Object -First 1
$versao = $linha.Matches[0].Groups[1].Value
if (-not $SemCompilar) {
    cargo build --release --manifest-path "$raiz\Cargo.toml"
    if ($LASTEXITCODE -ne 0) { throw 'O ByTune nao compilou.' }
}
& $Nsis /V2 /INPUTCHARSET UTF8 "/DVERSAO=$versao" "$raiz\ferramentas\instalador.nsi"
if ($LASTEXITCODE -ne 0) { throw 'O instalador nao foi gerado.' }
Get-Item "$raiz\target\ByTune-$versao-instalador.exe"
