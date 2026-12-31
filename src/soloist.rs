//! Liga o Soloist (player oficial do Spotify), conversa com ele por WebSocket local e o encerra
//! junto com o app.

use std::{
    fs::{self, File},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, anyhow, bail};
use async_tungstenite::{WebSocketStream, client_async, tungstenite::Message};
use futures::{FutureExt, StreamExt, channel::mpsc};
use serde::Deserialize;
use smol::{Async, Timer};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    },
};

use crate::{
    saida,
    som::{Nivel, Som},
};

pub const SEM_JANELA: u32 = 0x0800_0000;
const CODIGO_VENCIDO: i32 = 10;
const ESPERA_PORTA: Duration = Duration::from_secs(15);
const ESPERA_LOGIN: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq)]
pub enum Conexao {
    Ligando,
    /// O programa ainda não foi baixado.
    SemPrograma,
    /// Passou dos 90 dias.
    Vencido,
    SemChave,
    /// O Spotify não aceitou a chave guardada.
    ChaveRecusada,
    SemConta,
    Pronto,
    Erro(String),
}

/// O que o Soloist só lê ao abrir. Mudar qualquer coisa daqui pede para reabrir ele.
#[derive(Clone, Debug, Default)]
pub struct Partida {
    pub volume: u8,
    pub som: Som,
    pub nivel: Nivel,
    /// Nome interno da saída de som; sem ela, vale a padrão do Windows.
    pub saida: Option<String>,
}

impl Partida {
    /// Reabrir não mudaria nada do que se ouve. O volume não conta: ele muda com tudo aberto.
    pub fn soa_como(&self, outra: &Self) -> bool {
        self.som.soa_como(&outra.som) && self.nivel == outra.nivel && self.saida == outra.saida
    }
}

pub enum Evento {
    Conexao(Conexao),
    /// A saída escolhida não está ligada, e o som foi para a padrão do Windows.
    SemSaida,
    Mensagem(Box<Mensagem>),
}

#[derive(Deserialize, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Mensagem {
    AuthState { logged_in: bool, is_active: bool },
    PlaybackState(Estado),
    TrackChanged { item: Entidade },
    PlaybackChanged { status: String },
    VolumeChanged { volume: f32 },
    DeviceChanged { is_active: bool },
    ContextChanged { context: Entidade },
    OptionsChanged { options: Opcoes },
    PositionSync { position: Posicao },
    QueueChanged { previous: Vec<NaFila>, upcoming: Vec<NaFila> },
    Error { message: String },
    #[serde(other)]
    Outra,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Estado {
    pub status: String,
    pub item: Entidade,
    pub context: Entidade,
    pub position: Posicao,
    pub volume: f32,
    pub is_active: bool,
    pub options: Opcoes,
    pub audio_quality: Qualidade,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Qualidade {
    pub tier: String,
}

#[derive(Deserialize, Debug, Default, Clone, Copy)]
#[serde(default)]
pub struct Posicao {
    pub position_ms: f64,
    pub timestamp_ms: f64,
    pub speed: f64,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Opcoes {
    pub shuffle: bool,
    pub repeat: String,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct NaFila {
    /// `context`, `queue` ou `autoplay`, que é o que o Spotify emenda quando a lista acaba.
    pub source: String,
    pub item: Entidade,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Entidade {
    pub uri: String,
    pub entity_type: String,
    pub decorations: Detalhes,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Detalhes {
    pub identity: Nome,
    pub visual_identity: Visual,
    pub parent: Option<Box<Parente>>,
    pub creators: Vec<Parente>,
    pub playback: Duracao,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Nome {
    pub name: String,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Visual {
    pub cover: Vec<Capa>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Capa {
    pub url: String,
    pub size: String,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Parente {
    pub entity: Entidade,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Duracao {
    pub duration_ms: f64,
}

/// Onde ficam o programa, a conta e o cache do Soloist.
#[derive(Clone)]
pub struct Pasta(PathBuf);

impl Pasta {
    /// Procura `soloist/app/soloist.exe` ao lado do ByTune e nas pastas acima dele. Sem nenhuma,
    /// usa a pasta de dados do usuário, que é a do ByTune instalado.
    pub fn achar() -> Self {
        if let Some(pasta) = std::env::var_os("BYTUNE_SOLOIST") {
            return Self(pasta.into());
        }
        let exe = std::env::current_exe().unwrap_or_default();
        let perto = exe
            .ancestors()
            .skip(1)
            .map(|p| p.join("soloist"))
            .find(|p| p.join("app/soloist.exe").is_file());
        Self(perto.unwrap_or_else(|| {
            let dados = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
            dados.join("ByTune").join("soloist")
        }))
    }

    #[cfg(test)]
    pub fn em(pasta: PathBuf) -> Self {
        Self(pasta)
    }

    pub fn app(&self) -> PathBuf {
        self.0.join("app")
    }

    pub fn programa(&self) -> PathBuf {
        self.app().join("soloist.exe")
    }

    pub fn tem_chave(&self) -> bool {
        fs::metadata(self.dados().join("credentials/api_key")).is_ok_and(|m| m.len() > 0)
    }

    pub fn ajustes(&self) -> PathBuf {
        self.0.join("ajustes.json")
    }

    pub fn dados(&self) -> PathBuf {
        self.0.join("dados")
    }

    /// Nome do ByTune para a API do Spotify.
    pub fn aparelho(&self) -> Option<String> {
        let id = fs::read_to_string(self.dados().join(".device_id")).ok()?;
        Some(id.trim().to_owned()).filter(|id| !id.is_empty())
    }

    fn registro(&self) -> PathBuf {
        self.0.join("soloist.log")
    }

    fn porta(&self) -> Option<u16> {
        fs::read_to_string(self.dados().join("ws.port")).ok()?.trim().parse().ok()
    }
}

/// Processo do Soloist preso a um "job" do Windows: se o ByTune fechar, travar ou for morto,
/// o Windows encerra o Soloist junto.
struct Processo {
    filho: Child,
    job: HANDLE,
}

// O HANDLE é só um número do kernel; pode ser fechado de qualquer thread.
unsafe impl Send for Processo {}

impl Processo {
    fn abrir(pasta: &Pasta, partida: &Partida, saida: Option<&str>) -> Result<Self> {
        let dados = pasta.dados();
        // Sem o equalizador ainda há música, então um erro aqui não impede de abrir.
        if let Err(erro) = partida.som.gravar(&dados) {
            eprintln!("não gravei o equalizador: {erro}");
        }
        // Sobras de uma execução que foi encerrada à força apontariam para uma porta morta.
        let _ = fs::remove_file(dados.join("ws.port"));
        let _ = fs::remove_file(dados.join("ws.addr"));
        let registro = File::create(pasta.registro()).context("não criei o registro do Soloist")?;
        let filho = Command::new(pasta.programa())
            .args(["-n", "ByTune", "-z", "500", "--ws", "127.0.0.1:0", "-i", &partida.volume.to_string()])
            .args(["--volume-normalization", partida.nivel.opcao()])
            .args(saida.into_iter().flat_map(|id| ["-d", id]))
            .arg("-D")
            .arg(&dados)
            .arg("-C")
            .arg(pasta.0.join("cache"))
            .stdin(Stdio::null())
            .stdout(registro.try_clone()?)
            .stderr(registro)
            .creation_flags(SEM_JANELA)
            .spawn()
            .context("não consegui abrir o Soloist")?;
        let mut processo = Self { filho, job: HANDLE::default() };
        processo.prender().context("não prendi o Soloist ao app")?;
        Ok(processo)
    }

    fn prender(&mut self) -> Result<()> {
        // SAFETY: o job é criado aqui, a estrutura tem o tamanho informado e o processo é nosso.
        unsafe {
            self.job = CreateJobObjectW(None, None)?;
            let mut limites = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limites.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                self.job,
                JobObjectExtendedLimitInformation,
                (&raw const limites).cast(),
                size_of_val(&limites) as u32,
            )?;
            AssignProcessToJobObject(self.job, HANDLE(self.filho.as_raw_handle()))?;
        }
        Ok(())
    }

    fn saiu(&mut self) -> Option<i32> {
        self.filho.try_wait().ok().flatten().map(|s| s.code().unwrap_or(-1))
    }
}

impl Drop for Processo {
    fn drop(&mut self) {
        let _ = self.filho.kill();
        if !self.job.is_invalid() {
            // SAFETY: fecha uma única vez o job criado em `prender`; isso encerra os filhos dele.
            unsafe {
                let _ = CloseHandle(self.job);
            }
        }
        let _ = self.filho.wait();
    }
}

/// Mantém o Soloist ligado até `comandos` fechar. Se ele cair, tenta de novo algumas vezes.
pub async fn manter(
    pasta: Pasta,
    partida: Partida,
    mut comandos: mpsc::UnboundedReceiver<String>,
    eventos: mpsc::UnboundedSender<Evento>,
) {
    let mut falhas = 0;
    loop {
        let _ = eventos.unbounded_send(Evento::Conexao(Conexao::Ligando));
        let inicio = Instant::now();
        let erro = match sessao(&pasta, &partida, &mut comandos, &eventos).await {
            Ok(()) => return,
            Err(erro) => erro,
        };
        if inicio.elapsed() > Duration::from_secs(60) {
            falhas = 0;
        }
        falhas += 1;
        if let Some(Definitivo(situacao)) = erro.downcast_ref::<Definitivo>() {
            let _ = eventos.unbounded_send(Evento::Conexao(situacao.clone()));
            return;
        }
        if falhas > 3 {
            let _ = eventos.unbounded_send(Evento::Conexao(Conexao::Erro(format!("{erro}"))));
            return;
        }
        Timer::after(Duration::from_secs(2 * falhas)).await;
    }
}

/// Erro que tentar de novo não resolve.
#[derive(Debug)]
struct Definitivo(Conexao);

impl std::fmt::Display for Definitivo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

impl std::error::Error for Definitivo {}

type Canal = WebSocketStream<Async<TcpStream>>;

async fn conectar(porta: u16) -> Result<Canal> {
    let endereco = SocketAddr::from((Ipv4Addr::LOCALHOST, porta));
    let tentativa = async {
        let tcp = Async::<TcpStream>::connect(endereco).await?;
        let (canal, _) = client_async(format!("ws://{endereco}/"), tcp).await?;
        anyhow::Ok(canal)
    };
    futures::select_biased! {
        canal = tentativa.fuse() => canal,
        _ = FutureExt::fuse(Timer::after(Duration::from_secs(3))) => bail!("o Soloist não respondeu"),
    }
}

async fn abrir(
    pasta: &Pasta,
    partida: &Partida,
    eventos: &mpsc::UnboundedSender<Evento>,
) -> Result<(Option<Processo>, Canal)> {
    // Já existe um Soloist nosso rodando (outra janela do ByTune, por exemplo): usa ele.
    if let Some(porta) = pasta.porta()
        && let Ok(canal) = conectar(porta).await
    {
        return Ok((None, canal));
    }
    // Um fone desligado deixaria a música muda.
    let saida = partida.saida.as_deref().filter(|id| saida::ligada(id));
    if saida.is_none() && partida.saida.is_some() {
        let _ = eventos.unbounded_send(Evento::SemSaida);
    }
    let mut processo = Processo::abrir(pasta, partida, saida)?;
    let inicio = Instant::now();
    loop {
        if let Some(codigo) = processo.saiu() {
            return Err(motivo_da_saida(codigo, &pasta.registro()));
        }
        if let Some(porta) = pasta.porta()
            && let Ok(canal) = conectar(porta).await
        {
            return Ok((Some(processo), canal));
        }
        if inicio.elapsed() > ESPERA_PORTA {
            bail!("o Soloist abriu, mas não respondeu em {} segundos", ESPERA_PORTA.as_secs());
        }
        Timer::after(Duration::from_millis(100)).await;
    }
}

fn motivo_da_saida(codigo: i32, registro: &Path) -> anyhow::Error {
    if codigo == CODIGO_VENCIDO {
        return Definitivo(Conexao::Vencido).into();
    }
    if chave_recusada(registro) {
        return recusa();
    }
    anyhow!("O Soloist fechou sozinho (código {codigo}).")
}

fn chave_recusada(registro: &Path) -> bool {
    fs::read(registro)
        .is_ok_and(|bytes| String::from_utf8_lossy(&bytes).to_lowercase().contains("login failed"))
}

fn recusa() -> anyhow::Error {
    Definitivo(Conexao::ChaveRecusada).into()
}

async fn sessao(
    pasta: &Pasta,
    partida: &Partida,
    comandos: &mut mpsc::UnboundedReceiver<String>,
    eventos: &mpsc::UnboundedSender<Evento>,
) -> Result<()> {
    let (mut processo, canal) = abrir(pasta, partida, eventos).await?;
    let (mut envio, chegada) = canal.split();
    let mut chegada = chegada.fuse();
    let mut limite_login = FutureExt::fuse(Timer::after(ESPERA_LOGIN));
    let mut com_conta = false;
    loop {
        futures::select! {
            comando = comandos.next() => match comando {
                Some(texto) => envio.send(Message::text(texto)).await?,
                None => return Ok(()),
            },
            chegou = chegada.next() => {
                let texto = match chegou {
                    Some(Ok(Message::Text(texto))) => texto,
                    Some(Ok(Message::Close(_))) | None => {
                        // Dá tempo de o processo terminar, para dizer o motivo certo.
                        Timer::after(Duration::from_millis(400)).await;
                        if let Some(codigo) = processo.as_mut().and_then(Processo::saiu) {
                            return Err(motivo_da_saida(codigo, &pasta.registro()));
                        }
                        bail!("A conexão com o Soloist caiu.");
                    }
                    Some(Ok(_)) => continue,
                    Some(Err(erro)) => return Err(erro.into()),
                };
                let mensagem: Mensagem = match serde_json::from_str(texto.as_str()) {
                    Ok(mensagem) => mensagem,
                    Err(erro) => {
                        eprintln!("mensagem do Soloist que não entendi: {erro}");
                        continue;
                    }
                };
                if let Mensagem::AuthState { logged_in, .. } = mensagem {
                    if logged_in {
                        let _ = eventos.unbounded_send(Evento::Conexao(Conexao::Pronto));
                    } else if com_conta {
                        let _ = eventos.unbounded_send(Evento::Conexao(Conexao::SemConta));
                    }
                    com_conta = logged_in;
                }
                let _ = eventos.unbounded_send(Evento::Mensagem(Box::new(mensagem)));
            },
            // Ao abrir, o Soloist leva alguns segundos para restaurar a conta. Só depois disso
            // vale pedir para parear.
            _ = limite_login => if !com_conta {
                if chave_recusada(&pasta.registro()) {
                    return Err(recusa());
                }
                let _ = eventos.unbounded_send(Evento::Conexao(Conexao::SemConta));
            },
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_estado_completo_e_ignora_campos_novos() {
        let texto = r#"{"type":"playback_state","status":"playing","novo":1,
            "item":{"uri":"spotify:track:x","entity_type":"track","decorations":{
              "identity":{"name":"Nome"},
              "visual_identity":{"cover":[{"url":"https://a/b","size":"small"}]},
              "parent":{"entity":{"decorations":{"identity":{"name":"Album"}}}},
              "creators":[{"entity":{"decorations":{"identity":{"name":"Artista"}}}}],
              "playback":{"duration_ms":1000,"content_ratings":[]}}},
            "audio_quality":{"tier":"high","source_bit_depth":null},
            "position":{"position_ms":5,"timestamp_ms":6,"speed":1},"volume":30,"is_active":true,
            "options":{"shuffle":true,"repeat":"off","modes":{}}}"#;
        let Mensagem::PlaybackState(e) = serde_json::from_str(texto).unwrap() else { panic!() };
        assert_eq!(e.item.decorations.identity.name, "Nome");
        assert_eq!(e.item.decorations.creators[0].entity.decorations.identity.name, "Artista");
        assert_eq!((e.volume, e.options.shuffle), (30., true));
    }

    #[test]
    fn so_reabre_quando_o_som_muda() {
        let base = Partida::default();
        assert!(base.soa_como(&Partida { volume: 90, ..base.clone() }));
        assert!(!base.soa_como(&Partida { nivel: Nivel::Alto, ..base.clone() }));
        assert!(!base.soa_como(&Partida { saida: Some("x".into()), ..base.clone() }));
    }

    #[test]
    fn mensagens_vazias_ou_desconhecidas_nao_quebram() {
        for texto in [
            r#"{"type":"coisa_nova","x":[1]}"#,
            r#"{"type":"command_result","command":"pause"}"#,
            r#"{"type":"playback_state","status":"idle","item":{},"context":{}}"#,
            r#"{"type":"queue_changed","previous":[],"upcoming":[{"item":{"uri":"spotify:track:y","decorations":{}}}]}"#,
        ] {
            serde_json::from_str::<Mensagem>(texto).unwrap();
        }
    }
}
