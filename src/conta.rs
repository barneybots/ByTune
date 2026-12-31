//! Conta do Spotify na API Web: login no navegador (PKCE, sem segredo), renovação do acesso e
//! pedidos. O acesso fica no Gerenciador de Credenciais do Windows, nunca em arquivo.

use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail, ensure};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use ureq::{Agent, Body, http::Response};

const API: &str = "https://api.spotify.com/v1";
const TOKEN: &str = "https://accounts.spotify.com/api/token";
const PERMISSOES: &str = "playlist-read-private playlist-read-collaborative user-library-read \
                          user-library-modify user-modify-playback-state user-top-read \
                          user-read-recently-played playlist-modify-public \
                          playlist-modify-private";
const ESPERA_LOGIN: Duration = Duration::from_secs(300);
const MAXIMO_RESPOSTA: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum Falha {
    /// O acesso venceu ou foi cancelado; é preciso entrar de novo.
    Sessao,
    /// Passou do limite de uso. Tentar de novo só depois desse tempo.
    Limite(Duration),
    Negado,
    NaoAchou,
    Outra(String),
}

impl Falha {
    pub fn texto(&self) -> String {
        match self {
            Falha::Sessao => "O acesso ao Spotify venceu. Conecte a biblioteca de novo.".into(),
            Falha::Limite(tempo) => {
                let minutos = tempo.as_secs().div_ceil(60);
                if minutos <= 1 {
                    "O Spotify pediu uma pausa. Tente de novo em um minuto.".into()
                } else {
                    format!("O limite de uso do Spotify acabou por agora. Volta em cerca de {minutos} min.")
                }
            }
            Falha::Negado => "O Spotify não deixa outros apps lerem isto.".into(),
            Falha::NaoAchou => "O Spotify não encontrou isto.".into(),
            Falha::Outra(motivo) => format!("Não deu certo: {motivo}"),
        }
    }
}

fn agente() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .tls_config(crate::capas::tls())
        .build()
        .into()
}

/// Client ID do Spotify: 32 caracteres hexadecimais.
pub fn cliente_valido(texto: &str) -> bool {
    texto.len() == 32 && texto.bytes().all(|b| b.is_ascii_hexdigit())
}

fn aleatorio() -> Result<String> {
    let mut bytes = [0u8; 48];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("sem números aleatórios: {e}"))?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

fn desafio(verificador: &str) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verificador.as_bytes()))
}

pub fn codificar(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    for b in texto.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            saida.push(b as char);
        } else {
            saida.push_str(&format!("%{b:02X}"));
        }
    }
    saida
}

fn decodificar(texto: &str) -> String {
    let b = texto.as_bytes();
    let mut saida = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hexa = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        if let Some(valor) = hexa {
            saida.push(valor);
            i += 3;
        } else {
            saida.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&saida).into_owned()
}

/// Login em andamento: a página a abrir e o endereço local que espera a volta.
pub struct Entrada {
    pub pagina: String,
    pub cancelar: Arc<AtomicBool>,
    cliente: String,
    escuta: TcpListener,
    retorno: String,
    verificador: String,
    estado: String,
}

impl Entrada {
    pub fn nova(cliente: &str) -> Result<Self> {
        ensure!(cliente_valido(cliente), "Client ID inválido");
        let escuta = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).context("sem porta local livre")?;
        escuta.set_nonblocking(true)?;
        let retorno = format!("http://127.0.0.1:{}/callback", escuta.local_addr()?.port());
        let (verificador, estado) = (aleatorio()?, aleatorio()?);
        let pagina = format!(
            "https://accounts.spotify.com/authorize?client_id={cliente}&response_type=code\
             &redirect_uri={}&state={estado}&scope={}&code_challenge_method=S256&code_challenge={}",
            codificar(&retorno),
            codificar(PERMISSOES),
            desafio(&verificador),
        );
        Ok(Self {
            pagina,
            cancelar: Arc::default(),
            cliente: cliente.to_owned(),
            escuta,
            retorno,
            verificador,
            estado,
        })
    }

    /// Espera você aprovar no navegador. Bloqueia, então roda fora da tela.
    pub fn esperar(self) -> Result<Conta> {
        let inicio = Instant::now();
        let codigo = loop {
            if self.cancelar.load(Ordering::Relaxed) {
                bail!("login cancelado");
            }
            if inicio.elapsed() > ESPERA_LOGIN {
                bail!("o login demorou demais");
            }
            match self.escuta.accept() {
                Ok((canal, _)) => {
                    if let Some(codigo) = self.atender(canal)? {
                        break codigo;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(120));
                }
                Err(e) => return Err(e.into()),
            }
        };
        let agente = agente();
        let resposta = agente.post(TOKEN).send_form([
            ("grant_type", "authorization_code"),
            ("client_id", self.cliente.as_str()),
            ("code", codigo.as_str()),
            ("redirect_uri", self.retorno.as_str()),
            ("code_verifier", self.verificador.as_str()),
        ])?;
        let chaves = ler_chaves(resposta).map_err(|f| anyhow::anyhow!(f.texto()))?;
        let renovacao = chaves.refresh_token.context("o Spotify não mandou a renovação do acesso")?;
        cofre::guardar(&self.cliente, &renovacao)?;
        Ok(Conta {
            cliente: self.cliente,
            agente,
            sessao: Mutex::new(Sessao {
                acesso: chaves.access_token,
                vence: Instant::now() + Duration::from_secs(chaves.expires_in),
                renovacao,
                parado_ate: None,
            }),
        })
    }

    fn atender(&self, mut canal: TcpStream) -> Result<Option<String>> {
        canal.set_nonblocking(false)?;
        canal.set_read_timeout(Some(Duration::from_secs(3)))?;
        let mut dados = Vec::new();
        let mut pedaco = [0u8; 2048];
        while !dados.contains(&b'\n') && dados.len() < 16 * 1024 {
            match canal.read(&mut pedaco) {
                Ok(n) if n > 0 => dados.extend_from_slice(&pedaco[..n]),
                _ => break,
            }
        }
        let texto = String::from_utf8_lossy(&dados);
        let alvo = texto.lines().next().and_then(|l| l.split(' ').nth(1)).unwrap_or_default();
        let volta = ler_volta(alvo, &self.estado);
        let (codigo_http, recado) = match &volta {
            Volta::Outra => ("404 Not Found", ""),
            Volta::Codigo(_) => ("200 OK", "Pronto! Pode fechar esta aba e voltar ao ByTune."),
            Volta::Recusa(_) => ("200 OK", "O acesso não foi liberado. Pode fechar esta aba."),
        };
        let corpo = format!(
            "<!doctype html><meta charset=utf-8><title>ByTune</title><body style=\"margin:0;height:100vh;\
             display:grid;place-items:center;background:#0b0a10;color:#eee;font:18px 'Segoe UI'\">{recado}"
        );
        let _ = write!(
            canal,
            "HTTP/1.1 {codigo_http}\r\nContent-Type: text/html; charset=utf-8\r\n\
             Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{corpo}",
            corpo.len()
        );
        match volta {
            Volta::Outra => Ok(None),
            Volta::Codigo(codigo) => Ok(Some(codigo)),
            Volta::Recusa(motivo) if motivo == "access_denied" => bail!("você não liberou o acesso"),
            Volta::Recusa(motivo) => bail!("o Spotify recusou o login ({motivo})"),
        }
    }
}

#[derive(Debug, PartialEq)]
enum Volta {
    Codigo(String),
    Recusa(String),
    /// Pedido que não é a volta do nosso login: ícone da aba ou `state` diferente.
    Outra,
}

fn ler_volta(alvo: &str, estado: &str) -> Volta {
    let Some(consulta) = alvo.strip_prefix("/callback?") else { return Volta::Outra };
    let campo = |nome: &str| {
        consulta.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == nome).map(|(_, v)| decodificar(v))
    };
    if campo("state").as_deref() != Some(estado) {
        return Volta::Outra;
    }
    match (campo("code"), campo("error")) {
        (Some(codigo), _) if !codigo.is_empty() => Volta::Codigo(codigo),
        (_, Some(motivo)) => Volta::Recusa(motivo),
        _ => Volta::Outra,
    }
}

#[derive(Deserialize)]
struct Chaves {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
}

fn ler_corpo(mut resposta: Response<Body>) -> Result<Vec<u8>, Falha> {
    resposta
        .body_mut()
        .with_config()
        .limit(MAXIMO_RESPOSTA)
        .read_to_vec()
        .map_err(|e| Falha::Outra(e.to_string()))
}

fn ler_chaves(resposta: Response<Body>) -> Result<Chaves, Falha> {
    let status = resposta.status().as_u16();
    let corpo = ler_corpo(resposta)?;
    if status == 200 {
        return serde_json::from_slice(&corpo).map_err(|e| Falha::Outra(e.to_string()));
    }
    let erro: Value = serde_json::from_slice(&corpo).unwrap_or_default();
    match erro["error"].as_str() {
        Some("invalid_grant") => Err(Falha::Sessao),
        Some(motivo) => Err(Falha::Outra(motivo.to_owned())),
        None => Err(Falha::Outra(format!("erro {status} no login"))),
    }
}

struct Sessao {
    acesso: String,
    vence: Instant,
    renovacao: String,
    parado_ate: Option<Instant>,
}

pub struct Conta {
    cliente: String,
    agente: Agent,
    /// Trancada durante o pedido inteiro: um por vez, para não estourar o limite do Spotify.
    sessao: Mutex<Sessao>,
}

#[derive(Clone, Copy)]
enum Verbo {
    Ler,
    Por,
    Tirar,
    /// Repetir um destes faria a mesma coisa duas vezes.
    Acrescentar,
}

impl Conta {
    /// Conta de um login anterior, se houver.
    pub fn salva() -> Option<Self> {
        let (cliente, renovacao) = cofre::ler()?;
        Some(Self {
            cliente,
            agente: agente(),
            sessao: Mutex::new(Sessao {
                acesso: String::new(),
                vence: Instant::now(),
                renovacao,
                parado_ate: None,
            }),
        })
    }

    /// Client ID, para liberar uma permissão nova sem colar tudo outra vez.
    pub fn cliente(&self) -> &str {
        &self.cliente
    }

    pub fn esquecer() {
        cofre::apagar();
    }

    fn renovar(&self, sessao: &mut Sessao) -> Result<(), Falha> {
        let resposta = self
            .agente
            .post(TOKEN)
            .send_form([
                ("grant_type", "refresh_token"),
                ("refresh_token", sessao.renovacao.as_str()),
                ("client_id", self.cliente.as_str()),
            ])
            .map_err(|e| Falha::Outra(e.to_string()))?;
        let chaves = ler_chaves(resposta)?;
        sessao.acesso = chaves.access_token;
        sessao.vence = Instant::now() + Duration::from_secs(chaves.expires_in);
        if let Some(nova) = chaves.refresh_token.filter(|n| *n != sessao.renovacao) {
            // A antiga deixa de valer; sem guardar a nova, o próximo início pediria login.
            if let Err(erro) = cofre::guardar(&self.cliente, &nova) {
                eprintln!("não guardei o novo acesso: {erro}");
            }
            sessao.renovacao = nova;
        }
        Ok(())
    }

    fn pedir(&self, verbo: Verbo, caminho: &str, corpo: Option<&Value>) -> Result<Vec<u8>, Falha> {
        let mut sessao = self.sessao.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(falta) = sessao.parado_ate.and_then(|t| t.checked_duration_since(Instant::now())) {
            return Err(Falha::Limite(falta));
        }
        let mut renovou = false;
        let mut esperas = 0;
        loop {
            if sessao.vence.saturating_duration_since(Instant::now()) < Duration::from_secs(60) {
                self.renovar(&mut sessao)?;
                renovou = true;
            }
            let url = format!("{API}{caminho}");
            let acesso = format!("Bearer {}", sessao.acesso);
            let enviado = match verbo {
                Verbo::Ler => self.agente.get(&url).header("Authorization", &acesso).call(),
                Verbo::Tirar => self.agente.delete(&url).header("Authorization", &acesso).call(),
                Verbo::Por | Verbo::Acrescentar => {
                    let pedido = match verbo {
                        Verbo::Por => self.agente.put(&url),
                        _ => self.agente.post(&url),
                    };
                    let pedido = pedido.header("Authorization", &acesso);
                    match corpo {
                        Some(corpo) => {
                            pedido.header("Content-Type", "application/json").send(corpo.to_string())
                        }
                        None => pedido.send_empty(),
                    }
                }
            };
            let resposta = enviado.map_err(|e| Falha::Outra(e.to_string()))?;
            let status = resposta.status().as_u16();
            let espera = resposta
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()?.parse().ok())
                .map_or(Duration::from_secs(2), Duration::from_secs);
            let dados = ler_corpo(resposta)?;
            match status {
                200..=299 => return Ok(dados),
                401 if !renovou => sessao.vence = Instant::now(),
                401 => return Err(Falha::Sessao),
                403 => return Err(Falha::Negado),
                404 => return Err(Falha::NaoAchou),
                429 => {
                    let cota = motivo(&dados).0 == "QUOTA_EXCEEDED";
                    if cota || esperas >= 2 || espera > Duration::from_secs(5) {
                        sessao.parado_ate = Some(Instant::now() + espera);
                        return Err(Falha::Limite(espera));
                    }
                    esperas += 1;
                    std::thread::sleep(espera);
                }
                500..=599 if esperas < 1 && !matches!(verbo, Verbo::Acrescentar) => {
                    esperas += 1;
                    std::thread::sleep(Duration::from_millis(800));
                }
                _ => {
                    let texto = motivo(&dados).1;
                    return Err(Falha::Outra(if texto.is_empty() { format!("erro {status}") } else { texto }));
                }
            }
        }
    }

    fn ler<T: DeserializeOwned>(&self, caminho: &str) -> Result<T, Falha> {
        let dados = self.pedir(Verbo::Ler, caminho, None)?;
        serde_json::from_slice(&dados).map_err(|e| Falha::Outra(format!("resposta inesperada ({e})")))
    }

    pub fn playlists(&self, inicio: usize) -> Result<Folha<PlaylistApi>, Falha> {
        self.ler(&format!("/me/playlists?limit=50&offset={inicio}"))
    }

    /// O seu nome interno no Spotify, para saber quais playlists são suas.
    pub fn quem_sou(&self) -> Result<String, Falha> {
        self.ler::<Autor>("/me").map(|eu| eu.id)
    }

    /// Põe a música no fim da playlist.
    pub fn por_na_playlist(&self, playlist: &str, uri: &str) -> Result<(), Falha> {
        let corpo = json!({ "uris": [uri] });
        self.pedir(Verbo::Acrescentar, &format!("/playlists/{}/items", codificar(playlist)), Some(&corpo)).map(drop)
    }

    pub fn albuns(&self, inicio: usize) -> Result<Folha<AlbumSalvo>, Falha> {
        self.ler(&format!("/me/albums?limit=50&offset={inicio}"))
    }

    pub fn curtidas(&self, inicio: usize) -> Result<Folha<ItemLista>, Falha> {
        self.ler(&format!("/me/tracks?limit={}&offset={inicio}", FOLHA_CURTIDAS))
    }

    pub fn da_playlist(&self, id: &str, inicio: usize) -> Result<Folha<ItemLista>, Falha> {
        self.ler(&format!("/playlists/{}/items?limit={FOLHA_PLAYLIST}&offset={inicio}", codificar(id)))
    }

    pub fn do_album(&self, id: &str, inicio: usize) -> Result<Folha<FaixaApi>, Falha> {
        self.ler(&format!("/albums/{}/tracks?limit={FOLHA_ALBUM}&offset={inicio}", codificar(id)))
    }

    /// `tipo` é `track`, `artist`, `album` ou `playlist`; só o campo dele vem preenchido.
    pub fn buscar(&self, texto: &str, tipo: &str, inicio: usize) -> Result<Achados, Falha> {
        self.ler(&format!("/search?type={tipo}&limit={FOLHA_BUSCA}&offset={inicio}&q={}", codificar(texto)))
    }

    pub fn artista(&self, id: &str) -> Result<ArtistaApi, Falha> {
        self.ler(&format!("/artists/{}", codificar(id)))
    }

    pub fn albuns_do_artista(&self, id: &str, inicio: usize) -> Result<Folha<AlbumApi>, Falha> {
        self.ler(&format!(
            "/artists/{}/albums?include_groups=album,single&limit={FOLHA_BUSCA}&offset={inicio}",
            codificar(id)
        ))
    }

    /// As mais ouvidas do último mês.
    pub fn mais_ouvidas(&self, inicio: usize) -> Result<Folha<FaixaApi>, Falha> {
        self.ler(&format!("/me/top/tracks?time_range=short_term&limit={FOLHA_CURTIDAS}&offset={inicio}"))
    }

    /// As últimas 50. O Spotify não guarda mais que isso para outros apps.
    pub fn recentes(&self) -> Result<Folha<ItemLista>, Falha> {
        let mut f: Folha<ItemLista> = self.ler(&format!("/me/player/recently-played?limit={FOLHA_CURTIDAS}"))?;
        f.total = f.items.len();
        Ok(f)
    }

    /// Diz quais músicas estão nas Curtidas. No máximo 40 por vez.
    pub fn curtiu(&self, uris: &[String]) -> Result<Vec<bool>, Falha> {
        self.ler(&format!("/me/library/contains?uris={}", codificar(&uris.join(","))))
    }

    pub fn curtir(&self, uri: &str, curtir: bool) -> Result<(), Falha> {
        let verbo = if curtir { Verbo::Por } else { Verbo::Tirar };
        self.pedir(verbo, &format!("/me/library?uris={}", codificar(uri)), None).map(drop)
    }

    pub fn tocar(&self, aparelho: Option<&str>, corpo: &Value) -> Result<(), Falha> {
        let alvo = aparelho.map(|a| format!("?device_id={}", codificar(a))).unwrap_or_default();
        self.pedir(Verbo::Por, &format!("/me/player/play{alvo}"), Some(corpo)).map(drop)
    }
}

pub const FOLHA_CURTIDAS: usize = 50;
pub const FOLHA_PLAYLIST: usize = 100;
pub const FOLHA_ALBUM: usize = 50;
pub const FOLHA_BUSCA: usize = 10;

/// Motivo e mensagem de um erro da API.
fn motivo(dados: &[u8]) -> (String, String) {
    let v: Value = serde_json::from_slice(dados).unwrap_or_default();
    let campo = |nome: &str| v["error"][nome].as_str().unwrap_or_default().to_owned();
    (campo("reason"), campo("message"))
}

// ---- Respostas ----

/// O Spotify manda `null` em campos de músicas locais ou retiradas do catálogo.
fn ou_vazio<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

#[derive(Deserialize)]
#[serde(bound = "T: Deserialize<'de>")]
pub struct Folha<T> {
    #[serde(default = "Vec::new")]
    pub items: Vec<Option<T>>,
    #[serde(default)]
    pub total: usize,
}

impl<T> Default for Folha<T> {
    fn default() -> Self {
        Self { items: Vec::new(), total: 0 }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Imagem {
    pub url: String,
    pub width: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Autor {
    #[serde(deserialize_with = "ou_vazio")]
    pub id: String,
    #[serde(deserialize_with = "ou_vazio")]
    pub uri: String,
    #[serde(deserialize_with = "ou_vazio")]
    pub name: String,
    #[serde(deserialize_with = "ou_vazio")]
    pub display_name: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Total {
    pub total: usize,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct PlaylistApi {
    pub uri: String,
    #[serde(deserialize_with = "ou_vazio")]
    pub name: String,
    #[serde(deserialize_with = "ou_vazio")]
    pub images: Vec<Imagem>,
    pub owner: Option<Autor>,
    #[serde(deserialize_with = "ou_vazio")]
    pub collaborative: bool,
    pub items: Option<Total>,
    pub tracks: Option<Total>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Achados {
    pub tracks: Option<Folha<FaixaApi>>,
    pub artists: Option<Folha<ArtistaApi>>,
    pub albums: Option<Folha<AlbumApi>>,
    pub playlists: Option<Folha<PlaylistApi>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ArtistaApi {
    pub uri: String,
    #[serde(deserialize_with = "ou_vazio")]
    pub name: String,
    #[serde(deserialize_with = "ou_vazio")]
    pub images: Vec<Imagem>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AlbumSalvo {
    pub album: AlbumApi,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AlbumApi {
    #[serde(deserialize_with = "ou_vazio")]
    pub uri: String,
    #[serde(deserialize_with = "ou_vazio")]
    pub name: String,
    #[serde(deserialize_with = "ou_vazio")]
    pub images: Vec<Imagem>,
    #[serde(deserialize_with = "ou_vazio")]
    pub artists: Vec<Autor>,
    #[serde(deserialize_with = "ou_vazio")]
    pub release_date: String,
    pub total_tracks: usize,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct FaixaApi {
    #[serde(deserialize_with = "ou_vazio")]
    pub uri: String,
    #[serde(deserialize_with = "ou_vazio")]
    pub name: String,
    pub duration_ms: f64,
    #[serde(deserialize_with = "ou_vazio")]
    pub artists: Vec<Autor>,
    pub album: Option<AlbumApi>,
}

/// Item de playlist (`item`) ou das Curtidas (`track`).
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ItemLista {
    pub item: Option<FaixaApi>,
    pub track: Option<FaixaApi>,
}

/// Gerenciador de Credenciais do Windows.
mod cofre {
    use anyhow::{Context as _, Result, ensure};
    use windows::{
        Win32::Security::Credentials::{
            CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW,
            CredDeleteW, CredFree, CredReadW, CredWriteW,
        },
        core::{HSTRING, PWSTR, w},
    };

    const NOME: windows::core::PCWSTR = w!("ByTune/Spotify");

    pub fn guardar(cliente: &str, renovacao: &str) -> Result<()> {
        let mut segredo = renovacao.as_bytes().to_vec();
        ensure!(segredo.len() <= CRED_MAX_CREDENTIAL_BLOB_SIZE as usize, "acesso grande demais");
        let usuario = HSTRING::from(cliente);
        let credencial = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(NOME.as_ptr().cast_mut()),
            CredentialBlobSize: segredo.len() as u32,
            CredentialBlob: segredo.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(usuario.as_ptr().cast_mut()),
            ..Default::default()
        };
        // SAFETY: os ponteiros valem durante a chamada e o Windows só lê deles.
        unsafe { CredWriteW(&credencial, 0) }.context("o Windows não guardou o acesso")
    }

    pub fn ler() -> Option<(String, String)> {
        let mut achada: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: em caso de sucesso o Windows devolve uma credencial válida, copiada e liberada aqui.
        unsafe {
            CredReadW(NOME, CRED_TYPE_GENERIC, None, &mut achada).ok()?;
            let c = &*achada;
            let segredo = if c.CredentialBlob.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
            };
            let usuario = if c.UserName.is_null() { None } else { c.UserName.to_string().ok() };
            CredFree(achada.cast_const().cast());
            let renovacao = String::from_utf8(segredo).ok().filter(|s| !s.is_empty())?;
            Some((usuario.filter(|u| super::cliente_valido(u))?, renovacao))
        }
    }

    pub fn apagar() {
        // SAFETY: só recebe o nome fixo. Não existir também serve.
        let _ = unsafe { CredDeleteW(NOME, CRED_TYPE_GENERIC, None) };
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn desafio_segue_o_exemplo_da_rfc_7636() {
        assert_eq!(
            desafio("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let v = aleatorio().unwrap();
        assert!((43..=128).contains(&v.len()) && v != aleatorio().unwrap());
    }

    #[test]
    fn volta_so_aceita_o_proprio_login() {
        assert_eq!(ler_volta("/callback?code=a%2Fb&state=certo", "certo"), Volta::Codigo("a/b".into()));
        assert_eq!(ler_volta("/callback?code=a&state=errado", "certo"), Volta::Outra);
        assert_eq!(ler_volta("/callback?code=a", "certo"), Volta::Outra);
        assert_eq!(ler_volta("/favicon.ico", "certo"), Volta::Outra);
        assert_eq!(ler_volta("/callback?error=access_denied&state=certo", "certo"), Volta::Recusa("access_denied".into()));
    }

    #[test]
    fn pagina_de_login_tem_o_que_o_spotify_pede() {
        let e = Entrada::nova("0123456789abcdef0123456789abcdef").unwrap();
        for parte in ["code_challenge_method=S256", "response_type=code", "redirect_uri=http%3A%2F%2F127.0.0.1%3A", "%2Fcallback&"] {
            assert!(e.pagina.contains(parte), "{parte}");
        }
        assert!(!e.pagina.contains(&e.verificador));
        assert!(Entrada::nova("curto").is_err());
    }

    #[test]
    fn codifica_e_decodifica_acentos() {
        assert_eq!(codificar("é & 1"), "%C3%A9%20%26%201");
        assert_eq!(decodificar("%C3%A9%20%26%201%"), "é & 1%");
    }

    #[test]
    fn respostas_com_nulos_nao_quebram() {
        let f: Folha<ItemLista> = serde_json::from_str(
            r#"{"total":3,"items":[null,{"item":null,"track":null},
            {"item":{"uri":"spotify:local:x","name":null,"artists":null,"album":{"images":null,"uri":null}}}]}"#,
        )
        .unwrap();
        assert_eq!((f.total, f.items.len()), (3, 3));
        let p: Folha<PlaylistApi> = serde_json::from_str(
            r#"{"total":1,"items":[{"uri":"spotify:playlist:a","name":"x","images":null,"owner":{"display_name":null},"items":{"total":9}}]}"#,
        )
        .unwrap();
        assert_eq!(p.items[0].as_ref().unwrap().items.as_ref().unwrap().total, 9);
    }

    #[test]
    fn separa_cota_de_limite() {
        assert_eq!(motivo(br#"{"error":{"status":429,"message":"m","reason":"QUOTA_EXCEEDED"}}"#).0, "QUOTA_EXCEEDED");
        assert_eq!(motivo(b"nada"), (String::new(), String::new()));
    }
}
