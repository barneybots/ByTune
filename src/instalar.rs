//! Baixa e atualiza o Soloist direto do Spotify, e guarda a chave de quem usa.
//! O Soloist não pode ser redistribuído, então ele nunca vai junto com o ByTune.

use std::{
    fs,
    io::{Cursor, Read, Write},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context as _, Result, bail, ensure};
use windows::{
    Win32::{
        Foundation::HWND,
        Security::{
            Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW},
            WinTrust::{
                WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
                WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
                WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
            },
        },
    },
    core::PCWSTR,
};

use crate::soloist::{Pasta, SEM_JANELA};

pub const PAGINA_DA_CHAVE: &str = "https://developer.spotify.com/dashboard/soloist";
pub const PAGINA_DO_SOLOIST: &str =
    "https://developer.spotify.com/personal/documentation/soloist/reference/downloads-and-updates";
const PACOTE: &str = "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip";
const DONO: &str = "Spotify AB";
const MAXIMO: usize = 80 * 1024 * 1024;
const VALIDADE: u64 = 90;
/// A partir de quantos dias do vencimento o app avisa.
pub const AVISAR_COM: i64 = 14;

/// Baixa, confere e troca o programa. Bloqueia, então roda fora da tela.
/// `andamento` recebe de 0 a 100.
pub fn baixar(pasta: &Pasta, andamento: impl Fn(u8)) -> Result<()> {
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .https_only(true)
        .tls_config(crate::capas::tls())
        .build()
        .into();
    let mut resposta = agente.get(PACOTE).call().context("não consegui falar com o Spotify")?;
    let total = resposta.body().content_length().unwrap_or(0) as usize;
    ensure!(total <= MAXIMO, "o arquivo veio grande demais");
    let mut leitor = resposta.body_mut().as_reader();
    let mut pacote = Vec::with_capacity(total);
    let mut pedaco = vec![0u8; 64 * 1024];
    loop {
        let n = leitor.read(&mut pedaco).context("o download parou no meio")?;
        if n == 0 {
            break;
        }
        pacote.extend_from_slice(&pedaco[..n]);
        ensure!(pacote.len() <= MAXIMO, "o arquivo veio grande demais");
        if let Some(parte) = (pacote.len() * 100).checked_div(total) {
            andamento(parte.min(100) as u8);
        }
    }
    let app = pasta.app();
    let nova = app.join("nova");
    let _ = fs::remove_dir_all(&nova);
    fs::create_dir_all(&nova).context("não criei a pasta do Soloist")?;
    let resultado = abrir_pacote(&pacote, &nova).and_then(|()| {
        conferir_assinatura(&nova.join("soloist.exe"))?;
        trocar(&nova, &app)
    });
    let _ = fs::remove_dir_all(&nova);
    resultado
}

/// Só saem do pacote os arquivos esperados, sempre dentro de `destino`.
fn abrir_pacote(pacote: &[u8], destino: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(pacote)).context("o arquivo baixado veio estragado")?;
    for i in 0..zip.len() {
        let mut item = zip.by_index(i)?;
        let nome = item.name().rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        if !["soloist.exe", "CHANGELOG.md", "THIRD_PARTY_LICENSES.txt"].contains(&nome.as_str()) {
            continue;
        }
        let mut dados = Vec::new();
        item.by_ref().take(MAXIMO as u64).read_to_end(&mut dados).context("o arquivo baixado veio estragado")?;
        fs::write(destino.join(&nome), dados)?;
    }
    ensure!(destino.join("soloist.exe").is_file(), "o pacote do Spotify mudou e não achei o programa nele");
    Ok(())
}

/// O Windows deixa renomear um programa aberto, então a versão antiga pode estar tocando.
fn trocar(nova: &Path, app: &Path) -> Result<()> {
    let (atual, antiga) = (app.join("soloist.exe"), app.join("soloist.antigo.exe"));
    let _ = fs::remove_file(&antiga);
    let havia = atual.is_file();
    if havia {
        fs::rename(&atual, &antiga).context("não consegui guardar a versão antiga")?;
    }
    if let Err(erro) = fs::rename(nova.join("soloist.exe"), &atual) {
        if havia {
            let _ = fs::rename(&antiga, &atual);
        }
        return Err(erro).context("não consegui pôr a versão nova no lugar");
    }
    for nome in ["CHANGELOG.md", "THIRD_PARTY_LICENSES.txt"] {
        let _ = fs::rename(nova.join(nome), app.join(nome));
    }
    Ok(())
}

/// Recusa qualquer programa que não tenha a assinatura digital válida do Spotify.
fn conferir_assinatura(arquivo: &Path) -> Result<()> {
    let caminho: Vec<u16> = arquivo.as_os_str().encode_wide().chain([0]).collect();
    let mut ficha = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(caminho.as_ptr()),
        ..Default::default()
    };
    let mut pedido = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut ficha },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let mut acao = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: as estruturas valem durante as chamadas, e o estado aberto aqui é fechado aqui.
    let (codigo, dono) = unsafe {
        let codigo = WinVerifyTrust(HWND::default(), &mut acao, (&raw mut pedido).cast());
        let dono = if codigo == 0 { quem_assinou(&pedido) } else { None };
        pedido.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(HWND::default(), &mut acao, (&raw mut pedido).cast());
        (codigo, dono)
    };
    ensure!(codigo == 0, "a assinatura digital do Soloist não é válida, então não usei o arquivo");
    match dono.as_deref() {
        Some(DONO) => Ok(()),
        _ => bail!("o arquivo não foi assinado pelo Spotify, então não usei"),
    }
}

unsafe fn quem_assinou(pedido: &WINTRUST_DATA) -> Option<String> {
    // SAFETY: os ponteiros vêm do estado aberto por WinVerifyTrust e são conferidos antes do uso.
    unsafe {
        let prova = WTHelperProvDataFromStateData(pedido.hWVTStateData);
        if prova.is_null() {
            return None;
        }
        let assinante = WTHelperGetProvSignerFromChain(prova, 0, false, 0).as_ref()?;
        let certificado = assinante.pasCertChain.as_ref().filter(|_| assinante.csCertChain > 0)?.pCert;
        let mut nome = [0u16; 256];
        let n = CertGetNameStringW(certificado, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut nome));
        Some(String::from_utf16_lossy(&nome[..(n as usize).saturating_sub(1)]))
    }
}

/// Apaga a versão trocada. Se ela ainda estiver fechando, some na próxima abertura.
pub fn limpar_antiga(pasta: &Pasta) {
    let _ = fs::remove_file(pasta.app().join("soloist.antigo.exe"));
}

/// Dias que faltam para o Soloist parar de abrir. Negativo se já venceu.
pub fn dias_restantes(pasta: &Pasta) -> Option<i64> {
    let saida = Command::new(pasta.programa())
        .arg("--version")
        .stdin(Stdio::null())
        .creation_flags(SEM_JANELA)
        .output()
        .ok()?;
    let feito = quando_foi_feito(&String::from_utf8_lossy(&saida.stdout))?;
    let agora = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(((feito + VALIDADE * 86_400) as i64 - agora as i64).div_euclid(86_400))
}

/// "soloist 2.1.1.23 build 1798632126 (20261230) …"
fn quando_foi_feito(texto: &str) -> Option<u64> {
    texto.split("build ").nth(1)?.split_whitespace().next()?.parse().ok()
}

/// Diz por que o texto copiado não pode ser a chave, ou `None` se puder. A chave costuma ser "spak_"
/// e mais 32 letras, mas quem decide se ela vale é o Spotify; aqui só saem os enganos claros.
pub fn problema_da_chave(texto: &str) -> Option<&'static str> {
    if texto.is_empty() {
        return Some("Não há texto copiado. Copie a chave na página do Spotify e clique aqui de novo.");
    }
    if texto.len() == 32 && texto.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some("Isso parece o Client ID ou o Client secret. A chave do Soloist fica em outra página: a do passo 2.");
    }
    let letras = texto.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.=+/".contains(&b));
    (!letras || !(20..=512).contains(&texto.len()))
        .then_some("O que está copiado não é a chave do Soloist. Gere a chave na página do Spotify e copie.")
}

/// Entrega a chave ao próprio Soloist, que é quem guarda. Vai pela entrada, nunca como argumento,
/// para não aparecer na lista de processos.
pub fn guardar_chave(pasta: &Pasta, chave: &str) -> Result<()> {
    fs::create_dir_all(pasta.dados())?;
    let mut filho = Command::new(pasta.programa())
        .arg("setup-api-key")
        .arg("-D")
        .arg(pasta.dados())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(SEM_JANELA)
        .spawn()
        .context("não abri o Soloist")?;
    if let Some(mut entrada) = filho.stdin.take() {
        writeln!(entrada, "{chave}")?;
    }
    ensure!(filho.wait()?.success() && pasta.tem_chave(), "o Soloist não aceitou a chave");
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_a_data_da_versao() {
        let texto = "soloist 2.1.1.23 build 1798632126 (20261230) (gf827bc67b2) (windows/x86_64)";
        assert_eq!(quando_foi_feito(texto), Some(1_798_632_126));
        assert_eq!(quando_foi_feito("outra coisa"), None);
    }

    #[test]
    fn chave_nao_se_confunde_com_client_id() {
        assert!(problema_da_chave(&"a1".repeat(16)).is_some_and(|m| m.contains("Client ID")));
        assert!(problema_da_chave("").is_some());
        assert!(problema_da_chave("duas palavras que não são uma chave de verdade mesmo").is_some());
        assert!(problema_da_chave("https://developer.spotify.com/dashboard/soloist").is_some());
    }

    #[test]
    fn aceita_os_formatos_de_chave() {
        assert_eq!(problema_da_chave(&format!("spak_{}", "aB3x".repeat(8))), None);
        assert_eq!(problema_da_chave(&"a1".repeat(32)), None);
    }

    #[test]
    fn so_aceita_programa_assinado_pelo_spotify() {
        // Este teste não tem assinatura; o Explorer tem, mas é da Microsoft.
        assert!(conferir_assinatura(&std::env::current_exe().unwrap()).is_err());
        assert!(conferir_assinatura(Path::new(r"C:\Windows\explorer.exe")).is_err());
    }

    #[test]
    fn pacote_so_solta_os_arquivos_esperados() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opcoes = zip::write::SimpleFileOptions::default();
        for nome in ["../../fora.txt", "pasta/soloist.exe", "CHANGELOG.md"] {
            zip.start_file(nome, opcoes).unwrap();
            zip.write_all(b"x").unwrap();
        }
        let destino = std::env::temp_dir().join(format!("bytune-teste-{}", std::process::id()));
        fs::create_dir_all(&destino).unwrap();
        abrir_pacote(&zip.finish().unwrap().into_inner(), &destino).unwrap();
        let mut nomes: Vec<_> =
            fs::read_dir(&destino).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        nomes.sort();
        fs::remove_dir_all(&destino).unwrap();
        assert_eq!(nomes, ["CHANGELOG.md", "soloist.exe"]);
    }

    /// Baixa de verdade, por isso só roda quando pedido: cargo test -- --ignored
    #[test]
    #[ignore]
    fn baixa_do_spotify() {
        let raiz = std::env::temp_dir().join(format!("bytune-soloist-{}", std::process::id()));
        let pasta = Pasta::em(raiz.clone());
        for _ in 0..2 {
            baixar(&pasta, |_| {}).unwrap();
        }
        let dias = dias_restantes(&pasta).unwrap();
        guardar_chave(&pasta, &format!("spak_{}", "aB3x".repeat(8))).unwrap();
        assert!(pasta.tem_chave());
        fs::remove_dir_all(&raiz).unwrap();
        assert!((1..=90).contains(&dias), "{dias}");
    }
}
