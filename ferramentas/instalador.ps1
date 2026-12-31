# Compila o ByTune e gera o instalador em target\. Precisa do NSIS 3 (https://nsis.sourceforge.io) e de Python.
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
    # O Rust grava no programa o caminho das bibliotecas, com o nome do usuario do Windows. Aqui ele sai.
    # A pasta propria evita recompilar tudo no proximo "cargo run".
    $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
    cargo build --release --locked --manifest-path "$raiz\Cargo.toml" --target-dir "$raiz\target\instalador"
    $codigo = $LASTEXITCODE
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS
    if ($codigo -ne 0) { throw 'O ByTune nao compilou.' }
    python "$raiz\ferramentas\licencas.py" "$raiz\target\licencas.txt"
    if ($LASTEXITCODE -ne 0) { throw 'Nao juntei as licencas.' }
}
& $Nsis /V2 /INPUTCHARSET UTF8 "/DVERSAO=$versao" "$raiz\ferramentas\instalador.nsi"
if ($LASTEXITCODE -ne 0) { throw 'O instalador nao foi gerado.' }
Get-Item "$raiz\target\ByTune-$versao-instalador.exe"
