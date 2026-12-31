//! Letra da música, linha a linha, no tempo certo.
//!
//! A fonte é o LRCLIB, sem conta e sem chave. Ele recebe só os dados da música: título, artista,
//! álbum e duração. A letra fica na memória e nunca vai para o disco.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow};
use gpui::{Context, Pixels, ScrollHandle, SharedString, Task, point, px};
use serde::Deserialize;

use crate::{
    capas,
    estado::{ByTune, Pagina},
    musica::{Musica, SEM_NOME},
};

const ENDERECO: &str = "https://lrclib.net/api";
const MAXIMO_BYTES: u64 = 2 * 1024 * 1024;
/// A linha acende um pouco antes de ser cantada, que é como o olho espera.
const ADIANTO: f32 = 0.15;
/// Pular várias músicas seguidas não pode virar uma busca para cada.
const ESPERA_BUSCA: Duration = Duration::from_millis(400);
/// Depois de rolar com o mouse, a letra espera isto antes de voltar a andar sozinha.
const ESPERA_ROLAGEM: Duration = Duration::from_secs(4);
const GUARDADAS: usize = 20;
const QUADROS: u32 = 18;

#[derive(Clone, Debug, PartialEq)]
pub struct Linha {
    pub inicio: f32,
    /// Vazio nos trechos sem voz.
    pub texto: SharedString,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Letra {
    Buscando,
    NoTempo(Arc<[Linha]>),
    /// Existe a letra, mas sem os tempos.
    Parada(Arc<[SharedString]>),
    Instrumental,
    NaoAchei,
    Falhou(&'static str),
}

/// Tudo o que a página da letra guarda.
pub struct Painel {
    pub letra: Letra,
    /// Música da letra que está aí em cima.
    de: SharedString,
    pub linha: Option<usize>,
    pub rolagem: ScrollHandle,
    mexeu: Option<Instant>,
    guardadas: VecDeque<(SharedString, Letra)>,
    busca: Option<Task<()>>,
    animacao: Option<Task<()>>,
}

impl Default for Painel {
    fn default() -> Self {
        Self {
            letra: Letra::Buscando,
            de: SharedString::default(),
            linha: None,
            rolagem: ScrollHandle::new(),
            mexeu: None,
            guardadas: VecDeque::new(),
            busca: None,
            animacao: None,
        }
    }
}

// ---- LRCLIB ----

#[derive(Deserialize, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
struct Achada {
    duration: Option<f64>,
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl Achada {
    /// Linha cantada depois do fim da música é sinal de tempos feitos para outra gravação.
    fn no_tempo(&self, segundos: f32) -> Option<Letra> {
        let linhas = ler_lrc(self.synced_lyrics.as_deref()?);
        let cabe = linhas.iter().rfind(|l| !l.texto.is_empty()).is_some_and(|l| l.inicio <= segundos);
        cabe.then(|| Letra::NoTempo(linhas.into()))
    }

    fn parada(&self) -> Option<Letra> {
        let texto = self.plain_lyrics.as_deref()?.trim();
        (!texto.is_empty()).then(|| Letra::Parada(texto.lines().map(|l| l.trim().to_owned().into()).collect()))
    }

    fn diferenca(&self, segundos: f32) -> f64 {
        self.duration.map_or(f64::MAX, |d| (d - f64::from(segundos)).abs())
    }
}

/// Lê o formato LRC. Uma linha pode ter vários tempos, quando se repete na música.
fn ler_lrc(texto: &str) -> Vec<Linha> {
    let mut linhas = Vec::new();
    for linha in texto.lines() {
        let mut resto = linha.trim();
        let mut tempos = Vec::new();
        while let Some((marca, depois)) = resto.strip_prefix('[').and_then(|r| r.split_once(']')) {
            // "[ar:Fulano]" e parecidos são informação, não tempo.
            let Some(tempo) = ler_tempo(marca) else { break };
            tempos.push(tempo);
            resto = depois.trim_start();
        }
        let texto = SharedString::from(resto.trim().to_owned());
        linhas.extend(tempos.into_iter().map(|inicio| Linha { inicio, texto: texto.clone() }));
    }
    linhas.sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
    // Dois trechos sem voz seguidos viram um só.
    linhas.dedup_by(|b, a| a.texto.is_empty() && b.texto.is_empty());
    linhas
}

fn ler_tempo(marca: &str) -> Option<f32> {
    let (minutos, segundos) = marca.split_once(':')?;
    let minutos: u32 = minutos.trim().parse().ok()?;
    let segundos: f32 = segundos.trim().replace(':', ".").parse().ok()?;
    (segundos.is_finite() && (0. ..60.).contains(&segundos)).then_some(minutos as f32 * 60. + segundos)
}

/// Tira do título o que muda de uma edição para outra: "- Remastered 2011", "(feat. Fulana)".
fn titulo_limpo(titulo: &str) -> String {
    let sobra = |t: &str| {
        let t = t.to_lowercase();
        ["remaster", "feat", "ft.", "with ", "deluxe", "bonus", "mono", "stereo", "single version", "album version"]
            .iter()
            .any(|p| t.contains(p))
    };
    let mut limpo = titulo.to_owned();
    if let Some((antes, depois)) = titulo.split_once(" - ")
        && sobra(depois)
    {
        limpo = antes.to_owned();
    }
    for (abre, fecha) in [('(', ')'), ('[', ']')] {
        if let Some(inicio) = limpo.find(abre)
            && let Some(tamanho) = limpo[inicio..].find(fecha)
            && sobra(&limpo[inicio..inicio + tamanho])
        {
            limpo.replace_range(inicio..=inicio + tamanho, "");
        }
    }
    let limpo = limpo.split_whitespace().collect::<Vec<_>>().join(" ");
    if limpo.is_empty() { titulo.to_owned() } else { limpo }
}

/// Com tempos, a duração precisa bater, senão a letra anda fora da música. Parada, serve de outra edição.
fn escolher(achadas: &[Achada], segundos: f32) -> Option<Letra> {
    let mut ordem: Vec<&Achada> = achadas.iter().collect();
    ordem.sort_by(|a, b| a.diferenca(segundos).total_cmp(&b.diferenca(segundos)));
    let perto = |a: &&&Achada, folga: f64| a.diferenca(segundos) <= folga;
    ordem
        .iter()
        .filter(|a| perto(a, 2.5))
        .find_map(|a| a.no_tempo(segundos))
        .or_else(|| ordem.iter().filter(|a| perto(a, 20.)).find_map(|a| a.parada()))
        .or_else(|| ordem.iter().find(|a| perto(a, 2.5) && a.instrumental).map(|_| Letra::Instrumental))
}

fn pedir<T: for<'a> Deserialize<'a>>(caminho: &str, dados: &[(&str, &str)]) -> Result<Option<T>> {
    static AGENTE: OnceLock<ureq::Agent> = OnceLock::new();
    let agente = AGENTE.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(12)))
            .user_agent("lyrics-client/1.0")
            .tls_config(capas::tls())
            .build()
            .into()
    });
    let pedido = dados.iter().fold(agente.get(format!("{ENDERECO}/{caminho}")), |p, (nome, valor)| p.query(*nome, *valor));
    match pedido.call() {
        Ok(mut resposta) => {
            let bytes = resposta.body_mut().with_config().limit(MAXIMO_BYTES).read_to_vec()?;
            Ok(Some(serde_json::from_slice(&bytes)?))
        }
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(ureq::Error::StatusCode(429)) => Err(anyhow!("limite")),
        Err(erro) => Err(erro.into()),
    }
}

fn procurar(titulo: &str, artista: &str, album: &str, segundos: f32) -> Result<Letra> {
    // O serviço pede um pedido de cada vez.
    static VEZ: Mutex<()> = Mutex::new(());
    let _vez = VEZ.lock().unwrap_or_else(PoisonError::into_inner);
    let duracao = segundos.round().to_string();
    let exata: Option<Achada> = pedir(
        "get",
        &[("track_name", titulo), ("artist_name", artista), ("album_name", album), ("duration", &duracao)],
    )?;
    if let Some(letra) = exata.as_ref().and_then(|a| a.no_tempo(segundos)) {
        return Ok(letra);
    }
    if exata.as_ref().is_some_and(|a| a.instrumental) {
        return Ok(Letra::Instrumental);
    }
    // Outra edição da mesma gravação pode ter a letra, ou os tempos que faltaram.
    let busca = pedir::<Vec<Achada>>("search", &[("track_name", &titulo_limpo(titulo)), ("artist_name", artista)]);
    let parada = exata.as_ref().and_then(Achada::parada);
    match busca {
        Ok(achadas) => {
            let melhor = escolher(&achadas.unwrap_or_default(), segundos);
            Ok(match (melhor, parada) {
                (Some(letra @ Letra::NoTempo(_)), _) => letra,
                (_, Some(parada)) => parada,
                (Some(letra), None) => letra,
                (None, None) => Letra::NaoAchei,
            })
        }
        Err(erro) => parada.ok_or(erro),
    }
}

// ---- Acompanhar ----

fn linha_em(linhas: &[Linha], segundos: f32) -> Option<usize> {
    linhas.partition_point(|l| l.inicio <= segundos).checked_sub(1)
}

/// Versos inventados, para mexer no visual sem som e sem internet.
fn da_demo(segundos: f32) -> Letra {
    const VERSOS: [&str; 8] = [
        "A janela acesa às três da manhã",
        "e o teclado contando segredo",
        "",
        "Deixa a cidade dormir devagar",
        "que eu ainda não tenho medo",
        "Se a noite pedir mais um verso comprido, desses que não cabem numa linha só",
        "eu respondo baixinho",
        "e apago a luz",
    ];
    let linhas = (0..).map(|n| 2. + n as f32 * 3.).take_while(|t| *t < segundos - 4.).enumerate();
    Letra::NoTempo(linhas.map(|(n, inicio)| Linha { inicio, texto: VERSOS[n % VERSOS.len()].into() }).collect())
}

impl ByTune {
    pub fn letra_visivel(&self) -> bool {
        self.pagina == Pagina::Letra && !self.mini && !self.escondida
    }

    pub fn alternar_letra(&mut self, cx: &mut Context<Self>) {
        if self.pagina == Pagina::Letra {
            self.voltar(cx);
        } else {
            self.ir(Pagina::Letra, cx);
        }
    }

    /// Com a página aberta, garante a letra da música de agora e a linha certa. Fechada, não busca nada.
    pub fn conferir_letra(&mut self, cx: &mut Context<Self>) {
        if !self.letra_visivel() {
            return;
        }
        let Some(musica) = self.atual.clone() else { return };
        if self.painel.de == musica.uri {
            self.acompanhar_letra(cx);
            return;
        }
        if musica.titulo == SEM_NOME {
            // O nome chega um instante depois da música; até lá, não mostra a letra da anterior.
            self.painel.letra = Letra::Buscando;
            return;
        }
        self.painel.de = musica.uri.clone();
        self.painel.rolagem = ScrollHandle::new();
        self.painel.mexeu = None;
        self.painel.busca = None;
        let guardada = self.painel.guardadas.iter().find(|(uri, _)| *uri == musica.uri).map(|(_, l)| l.clone());
        if self.demo.is_some() {
            self.mostrar_letra(da_demo(musica.segundos), cx);
        } else if let Some(letra) = guardada {
            self.mostrar_letra(letra, cx);
        } else if musica.artista.is_empty() || musica.uri.starts_with("spotify:episode:") {
            self.mostrar_letra(Letra::NaoAchei, cx);
        } else {
            self.mostrar_letra(Letra::Buscando, cx);
            self.buscar_letra(musica, cx);
        }
    }

    pub fn tentar_letra(&mut self, cx: &mut Context<Self>) {
        self.painel.de = SharedString::default();
        self.conferir_letra(cx);
    }

    fn buscar_letra(&mut self, musica: Musica, cx: &mut Context<Self>) {
        self.painel.busca = Some(cx.spawn(async move |este, cx| {
            cx.background_executor().timer(ESPERA_BUSCA).await;
            let uri = musica.uri.clone();
            let achada = cx
                .background_executor()
                .spawn(async move {
                    let artista = musica.autor.as_ref().map_or(&musica.artista, |(_, nome)| nome);
                    procurar(&musica.titulo, artista, &musica.album, musica.segundos)
                })
                .await;
            let _ = este.update(cx, |este, cx| {
                let letra = match achada {
                    Ok(letra) => {
                        este.painel.guardadas.push_front((uri.clone(), letra.clone()));
                        este.painel.guardadas.truncate(GUARDADAS);
                        letra
                    }
                    Err(erro) if erro.to_string() == "limite" => {
                        Letra::Falhou("O serviço de letras pediu uma pausa. Tente de novo daqui a pouco.")
                    }
                    Err(erro) => {
                        eprintln!("letra não carregou: {erro}");
                        Letra::Falhou("Não consegui falar com o serviço de letras.")
                    }
                };
                if este.painel.de == uri {
                    este.mostrar_letra(letra, cx);
                }
            });
        }));
    }

    fn mostrar_letra(&mut self, letra: Letra, cx: &mut Context<Self>) {
        self.painel.letra = letra;
        self.painel.linha = None;
        self.painel.animacao = None;
        self.acompanhar_letra(cx);
        cx.notify();
    }

    /// Acende a linha de agora e leva ela para o meio da página.
    pub fn acompanhar_letra(&mut self, cx: &mut Context<Self>) {
        if !self.letra_visivel() {
            return;
        }
        let Letra::NoTempo(linhas) = &self.painel.letra else { return };
        let linha = linha_em(linhas, self.segundos + ADIANTO);
        if linha == self.painel.linha {
            return;
        }
        // A primeira vez vai direto; depois, desliza.
        let direto = self.painel.linha.is_none();
        self.painel.linha = linha;
        cx.notify();
        if self.painel.mexeu.is_some_and(|m| m.elapsed() < ESPERA_ROLAGEM) {
            return;
        }
        self.painel.mexeu = None;
        self.centralizar_letra(linha.unwrap_or(0), direto, cx);
    }

    fn centralizar_letra(&mut self, linha: usize, direto: bool, cx: &mut Context<Self>) {
        let rolagem = self.painel.rolagem.clone();
        self.painel.animacao = Some(cx.spawn(async move |este, cx| {
            let mut partida: Option<Pixels> = None;
            let mut quadro = 0;
            // Recém-aberta, a página leva um ou dois quadros para ter medida.
            let mut tentativas = 0;
            while quadro < QUADROS && tentativas < 60 {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let area = rolagem.bounds();
                let Some(item) = rolagem.bounds_for_item(linha).filter(|_| area.size.height > px(0.)) else {
                    tentativas += 1;
                    continue;
                };
                let alvo = (area.center().y - item.center().y).clamp(-rolagem.max_offset().y.abs(), px(0.));
                let partida = *partida.get_or_insert_with(|| rolagem.offset().y);
                quadro = if direto { QUADROS } else { quadro + 1 };
                let parte = 1. - (1. - quadro as f32 / QUADROS as f32).powi(3);
                rolagem.set_offset(point(px(0.), partida + (alvo - partida) * parte));
                if este.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        }));
    }

    /// Você rolou com o mouse: a letra para de andar sozinha por um instante.
    pub fn rolou_letra(&mut self) {
        self.painel.mexeu = Some(Instant::now());
        self.painel.animacao = None;
    }

    /// Clicar numa linha leva a música até ela.
    pub fn tocar_da_linha(&mut self, linha: usize, cx: &mut Context<Self>) {
        let Letra::NoTempo(linhas) = &self.painel.letra else { return };
        let Some(inicio) = linhas.get(linha).map(|l| l.inicio) else { return };
        self.painel.mexeu = None;
        self.ir_para_segundo(inicio, cx);
    }

    /// Quanto falta para a próxima linha; sem letra na tela, `None`.
    pub fn falta_para_a_linha(&self) -> Option<Duration> {
        let Letra::NoTempo(linhas) = &self.painel.letra else { return None };
        if !self.letra_visivel() {
            return None;
        }
        let agora = self.segundos + ADIANTO;
        let proxima = linhas.get(linha_em(linhas, agora).map_or(0, |n| n + 1))?;
        Some(Duration::from_secs_f32((proxima.inicio - agora).max(0.)))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_tempos_repetidos_vazios_e_ignora_informacao() {
        let linhas = ler_lrc("[ar:Alguém]\n[00:10.50] dois\n[00:01.00][01:02.25] um\n[00:20.00]\n[00:21.00] \nsem tempo\n[xx:yy] nada");
        let resumo: Vec<(f32, &str)> = linhas.iter().map(|l| (l.inicio, l.texto.as_ref())).collect();
        assert_eq!(resumo, [(1., "um"), (10.5, "dois"), (20., ""), (62.25, "um")]);
    }

    #[test]
    fn tempo_estranho_nao_quebra() {
        assert_eq!(ler_tempo("03:07"), Some(187.));
        assert_eq!(ler_tempo("00:05:50"), Some(5.5));
        for ruim in ["", "a:b", "1:NaN", "1:inf", "1:75", "-1:10", "1:-3"] {
            assert_eq!(ler_tempo(ruim), None, "{ruim}");
        }
    }

    #[test]
    fn acha_a_linha_de_agora() {
        let linhas = ler_lrc("[00:05.00] a\n[00:10.00] b");
        assert_eq!(linha_em(&linhas, 0.), None);
        assert_eq!(linha_em(&linhas, 5.), Some(0));
        assert_eq!(linha_em(&linhas, 9.9), Some(0));
        assert_eq!(linha_em(&linhas, 500.), Some(1));
        assert_eq!(linha_em(&[], 5.), None);
    }

    #[test]
    fn limpa_so_o_que_e_da_edicao() {
        assert_eq!(titulo_limpo("Sol - Remastered 2011"), "Sol");
        assert_eq!(titulo_limpo("Sol (feat. Lua) - Ao Vivo"), "Sol - Ao Vivo");
        assert_eq!(titulo_limpo("Sol (Ao Vivo)"), "Sol (Ao Vivo)");
        assert_eq!(titulo_limpo("(feat. Lua)"), "(feat. Lua)");
        assert_eq!(titulo_limpo("Ação [Deluxe]"), "Ação");
    }

    fn achada(duracao: f64, tempo: bool) -> Achada {
        Achada {
            duration: Some(duracao),
            plain_lyrics: Some("parada".into()),
            synced_lyrics: tempo.then(|| format!("[00:01.00] {duracao}")),
            ..Default::default()
        }
    }

    #[test]
    fn tempos_so_valem_com_a_mesma_duracao() {
        let com = |l: Option<Letra>| match l {
            Some(Letra::NoTempo(l)) => l[0].texto.to_string(),
            Some(Letra::Parada(_)) => "parada".into(),
            outra => format!("{outra:?}"),
        };
        assert_eq!(com(escolher(&[achada(180., true), achada(201., true), achada(200., false)], 200.)), "201");
        assert_eq!(com(escolher(&[achada(210., true)], 200.)), "parada");
        assert_eq!(com(escolher(&[achada(400., true)], 200.)), "None");
        let mut outra = achada(200., true);
        outra.synced_lyrics = Some("[00:01.00] a\n[03:30.00] b".into());
        assert_eq!(com(escolher(&[outra], 200.)), "parada", "tem linha depois do fim");
    }

    #[test]
    fn respostas_com_nulos_nao_quebram() {
        let a: Achada = serde_json::from_str(
            r#"{"id":1,"duration":null,"instrumental":true,"plainLyrics":null,"syncedLyrics":null,"novo":[1]}"#,
        )
        .unwrap();
        assert!(a.instrumental && a.no_tempo(200.).is_none() && a.parada().is_none());
        assert_eq!(escolher(&[a], 200.), None);
    }

    /// Usa a internet: `cargo test --release letra -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn busca_de_verdade() {
        for (titulo, artista, album, segundos) in [
            ("Bohemian Rhapsody - Remastered 2011", "Queen", "A Night At The Opera (2011 Remaster)", 354.3),
            ("Blinding Lights", "The Weeknd", "After Hours", 200.),
            ("Garota de Ipanema", "Tom Jobim", "Chill Brazil - CD 2", 279.),
            ("Evidências", "Chitãozinho & Xororó", "Cowboy Do Asfalto", 279.),
            ("zzqx não existe", "ninguém mesmo", "x", 100.),
        ] {
            let inicio = Instant::now();
            let resumo = match procurar(titulo, artista, album, segundos).unwrap() {
                Letra::NoTempo(l) => format!("{} linhas no tempo, de {:.1} a {:.1} s", l.len(), l[0].inicio, l[l.len() - 1].inicio),
                Letra::Parada(l) => format!("parada, {} linhas", l.len()),
                outra => format!("{outra:?}"),
            };
            println!("{titulo}: {resumo} ({} ms)", inicio.elapsed().as_millis());
        }
    }
}
