//! Playlists, álbuns, curtidas e busca. As listas são lidas aos poucos, só o que aparece na tela,
//! porque o Spotify limita o uso e a memória também conta.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::{Context, SharedString, Task};
use serde_json::{Value, json};

use crate::{
    conta::{
        self, AlbumApi, ArtistaApi, Autor, Conta, Entrada, Falha, FaixaApi, Folha, Imagem, ItemLista, PlaylistApi,
    },
    dados,
    estado::{ByTune, Caixa, Pagina},
    musica::Musica,
    soloist::Conexao,
};

pub const PAINEL: &str = "https://developer.spotify.com/dashboard";
pub const RETORNO: &str = "http://127.0.0.1:8000/callback";

const ESPERA_DIGITACAO: Duration = Duration::from_millis(450);
const MAXIMO_BUSCA: usize = 100;
/// Quantas músicas vão para a fila ao tocar de um lugar que o Spotify não trata como lista.
const MAXIMO_FILA: usize = 150;
/// Quantas entram na fila quando o bloco acaba.
const BLOCO: usize = 50;
const MAXIMO_GRADE: usize = 50;
const LINHAS_INICIAIS: Range<usize> = 0..20;

#[derive(Clone, Debug, PartialEq)]
pub enum Acesso {
    SemConta,
    Entrando,
    Pronto,
    Erro(SharedString),
}

/// Playlist ou álbum.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Colecao {
    pub uri: SharedString,
    pub nome: SharedString,
    pub descricao: SharedString,
    pub capa_pequena: Option<SharedString>,
    pub capa_media: Option<SharedString>,
    /// Só nas playlists: nome interno do dono, se outros podem mexer e quantas músicas tem.
    pub dono: SharedString,
    pub de_varios: bool,
    pub quantas: usize,
}

impl Colecao {
    /// Atualiza a contagem depois de pôr uma música, sem ler a lista toda de novo.
    fn mais_uma(&mut self) {
        self.quantas += 1;
        let contagem = contar(self.quantas);
        self.descricao = match self.descricao.rsplit_once(" · ") {
            Some((dono, _)) => format!("{dono} · {contagem}").into(),
            None => contagem.into(),
        };
    }
}

fn contar(musicas: usize) -> String {
    if musicas == 1 { "1 música".into() } else { format!("{} músicas", dados::milhar(musicas)) }
}

/// Música que você quer pôr numa playlist.
#[derive(Clone)]
pub struct Escolha {
    pub musica: Musica,
    /// Playlist para onde ela está indo agora.
    pub enviando: Option<SharedString>,
    pub falta_liberar: bool,
    pub recado: Option<SharedString>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Eu {
    #[default]
    NaoSei,
    Lendo,
    Sou(SharedString),
}

/// O que a busca e a página de artista mostram.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Aba {
    #[default]
    Musicas,
    Artistas,
    Albuns,
    Playlists,
}

/// Artistas, álbuns ou playlists achados, em cartões.
#[derive(Default)]
pub struct Grade {
    pub itens: Vec<Colecao>,
    pub iniciada: bool,
    pub pedindo: bool,
    /// O Spotify tem mais para mandar.
    pub tem_mais: bool,
    pub erro: Option<SharedString>,
    lidas: usize,
}

/// Curtidas e busca vão para a fila em blocos. Quando um bloco acaba, o próximo entra sozinho.
struct Continuacao {
    fonte: Fonte,
    proximo: usize,
    total: usize,
    /// O que este bloco mandou tocar. Se a música de agora não é daqui, você já mudou de assunto.
    enviadas: HashSet<String>,
}

/// Músicas de uma página. `None` é a linha que ainda não foi lida.
#[derive(Default)]
pub struct Lista {
    pub itens: Vec<Option<Musica>>,
    pub iniciada: bool,
    pub pedindo: bool,
    pub erro: Option<SharedString>,
    /// Falta uma permissão que o login antigo não pediu.
    pub falta_liberar: bool,
}

impl Lista {
    fn pronta(itens: Vec<Musica>) -> Self {
        Self { itens: itens.into_iter().map(Some).collect(), iniciada: true, ..Self::default() }
    }

    fn encaixar(&mut self, inicio: usize, total: usize, musicas: Vec<Musica>) {
        self.iniciada = true;
        self.itens.resize(total, None);
        for (vaga, musica) in self.itens.iter_mut().skip(inicio).zip(musicas) {
            *vaga = Some(musica);
        }
    }
}

#[derive(Clone, PartialEq)]
enum Fonte {
    Playlist(String),
    Album(Box<Colecao>),
    Curtidas,
    Busca(String),
    MaisOuvidas,
    Recentes,
}

impl Fonte {
    fn folha(&self) -> usize {
        match self {
            Fonte::Playlist(_) => conta::FOLHA_PLAYLIST,
            Fonte::Album(_) => conta::FOLHA_ALBUM,
            Fonte::Curtidas | Fonte::MaisOuvidas | Fonte::Recentes => conta::FOLHA_CURTIDAS,
            Fonte::Busca(_) => conta::FOLHA_BUSCA,
        }
    }

    /// Lê uma folha. Devolve o total da lista e exatamente uma música por linha da folha.
    fn ler(&self, conta: &Conta, inicio: usize) -> Result<(usize, Vec<Musica>), Falha> {
        let dos_itens = |itens: Vec<Option<ItemLista>>| {
            itens
                .into_iter()
                .map(|i| i.and_then(|i| i.item.or(i.track)).map_or_else(indisponivel, |f| da_faixa(f, None)))
                .collect::<Vec<_>>()
        };
        let solta = |x: Option<FaixaApi>| x.map_or_else(indisponivel, |x| da_faixa(x, None));
        let (total, mut musicas) = match self {
            Fonte::Playlist(id) => {
                let f = conta.da_playlist(id, inicio)?;
                (f.total, dos_itens(f.items))
            }
            Fonte::Curtidas => {
                let f = conta.curtidas(inicio)?;
                (f.total, dos_itens(f.items))
            }
            Fonte::Album(album) => {
                let f = conta.do_album(id_de(&album.uri), inicio)?;
                let ler = |x: Option<FaixaApi>| x.map_or_else(indisponivel, |x| da_faixa(x, Some(album)));
                (f.total, f.items.into_iter().map(ler).collect())
            }
            Fonte::Busca(texto) => {
                let f = conta.buscar(texto, "track", inicio)?.tracks.unwrap_or_default();
                (f.total.min(MAXIMO_BUSCA), f.items.into_iter().map(solta).collect())
            }
            Fonte::MaisOuvidas => {
                let f = conta.mais_ouvidas(inicio)?;
                (f.total, f.items.into_iter().map(solta).collect())
            }
            Fonte::Recentes => {
                let f = conta.recentes()?;
                (f.total, dos_itens(f.items))
            }
        };
        // Se vier menos do que o prometido, completa: senão a linha vazia seria pedida para sempre.
        let esperadas = self.folha().min(total.saturating_sub(inicio));
        musicas.resize_with(esperadas, indisponivel);
        Ok((total, musicas))
    }
}

pub struct Biblioteca {
    pub acesso: Acesso,
    pub playlists: Vec<Colecao>,
    pub albuns: Vec<Colecao>,
    pub carregando: bool,
    pub listas: HashMap<Pagina, Lista>,
    pub curtidas: HashMap<SharedString, bool>,
    pub visiveis: Range<usize>,
    pub visiveis_menu: Range<usize>,
    /// De onde você mandou tocar, para acender o botão certo em Curtidas e Busca.
    pub tocada: Option<Pagina>,
    /// Aba aberta em cada página que tem abas.
    pub abas: HashMap<Pagina, Aba>,
    pub grades: HashMap<(Pagina, Aba), Grade>,
    /// Artistas, álbuns e playlists abertos pela busca, que não estão na sua biblioteca.
    avulsas: HashMap<SharedString, Colecao>,
    continuacao: Option<Continuacao>,
    continuando: bool,
    conta: Option<Arc<Conta>>,
    cancelar: Option<Arc<AtomicBool>>,
    conferindo: HashSet<SharedString>,
    busca_feita: String,
    espera_busca: Option<Task<()>>,
    pub escolha: Option<Escolha>,
    pub visiveis_escolha: Range<usize>,
    pub eu: Eu,
    /// Playlist e música que entraram desde que o app abriu.
    postas: HashSet<(SharedString, SharedString)>,
    /// O login foi refeito agora, já com todas as permissões.
    liberou: bool,
    /// A lista das Curtidas ficou velha e precisa ser lida de novo na próxima visita.
    curtidas_mudaram: bool,
    /// Muda ao desconectar, para respostas antigas não voltarem para a tela.
    geracao: u32,
}

impl Default for Biblioteca {
    fn default() -> Self {
        Self {
            acesso: Acesso::SemConta,
            playlists: Vec::new(),
            albuns: Vec::new(),
            carregando: false,
            listas: HashMap::new(),
            curtidas: HashMap::new(),
            visiveis: LINHAS_INICIAIS,
            visiveis_menu: LINHAS_INICIAIS,
            tocada: None,
            abas: HashMap::new(),
            grades: HashMap::new(),
            avulsas: HashMap::new(),
            continuacao: None,
            continuando: false,
            conta: None,
            cancelar: None,
            conferindo: HashSet::new(),
            busca_feita: String::new(),
            espera_busca: None,
            escolha: None,
            visiveis_escolha: LINHAS_INICIAIS,
            eu: Eu::NaoSei,
            postas: HashSet::new(),
            liberou: false,
            curtidas_mudaram: false,
            geracao: 0,
        }
    }
}

impl Biblioteca {
    pub fn da_demo() -> Self {
        let colecao = |tipo: &str, n: usize, capa: usize, nome: &'static str, descricao: String| Colecao {
            uri: format!("demo:{tipo}:{n}").into(),
            nome: nome.into(),
            descricao: descricao.into(),
            capa_pequena: Some(format!("demo:{capa}").into()),
            capa_media: Some(format!("demo:{capa}").into()),
            dono: "demo".into(),
            ..Colecao::default()
        };
        let lista = |faixas: Vec<usize>| Lista::pronta(faixas.into_iter().map(Musica::da_demo).collect());
        let mut listas = HashMap::new();
        let mut playlists = Vec::new();
        for (n, p) in dados::PLAYLISTS.iter().enumerate() {
            let c = colecao("playlist", n, p.capa, p.nome, p.descricao.to_owned());
            listas.insert(Pagina::Playlist(c.uri.clone()), lista(p.faixas.to_vec()));
            playlists.push(c);
        }
        let mut albuns = Vec::new();
        for (n, a) in dados::ALBUNS.iter().enumerate() {
            let c = colecao("album", n, n, a.titulo, format!("{} · {}", a.artista, a.ano));
            listas.insert(Pagina::Album(c.uri.clone()), lista(dados::faixas_do_album(n)));
            albuns.push(c);
        }
        listas.insert(Pagina::Curtidas, lista((0..dados::TOTAL_CURTIDAS).map(dados::curtida).collect()));
        let curtidas = (0..dados::FAIXAS.len()).map(|f| (Musica::da_demo(f).uri, f % 3 == 0)).collect();
        let eu = Eu::Sou("demo".into());
        Self { acesso: Acesso::Pronto, playlists, albuns, listas, curtidas, eu, ..Self::default() }
    }

    pub fn colecao(&self, pagina: &Pagina) -> Option<&Colecao> {
        let (salvas, uri): (&[Colecao], _) = match pagina {
            Pagina::Playlist(uri) => (&self.playlists, uri),
            Pagina::Album(uri) => (&self.albuns, uri),
            Pagina::Artista(uri) => (&[], uri),
            _ => return None,
        };
        salvas.iter().find(|c| c.uri == *uri).or_else(|| self.avulsas.get(uri))
    }

    /// As playlists em que você pode mexer: as suas e as abertas a vários.
    pub fn minhas_playlists(&self) -> impl Iterator<Item = &Colecao> {
        self.playlists.iter().filter(|p| p.de_varios || matches!(&self.eu, Eu::Sou(eu) if *eu == p.dono && !eu.is_empty()))
    }

    pub fn aba(&self, pagina: &Pagina) -> Aba {
        self.abas.get(pagina).copied().unwrap_or_default()
    }
}

// ---- Tradução dos dados da API ----

fn id_de(uri: &str) -> &str {
    uri.rsplit(':').next().unwrap_or_default()
}

/// Menor imagem que cobre `lado`, com a medida no fim do endereço para reduzir ao abrir.
fn escolher_capa(imagens: &[Imagem], lado: u32) -> Option<SharedString> {
    let boas = || imagens.iter().filter(|i| i.url.starts_with("https://"));
    let escolhida = boas()
        .filter(|i| i.width.is_some_and(|l| l >= lado))
        .min_by_key(|i| i.width)
        .or_else(|| boas().max_by_key(|i| i.width.unwrap_or(0)))?;
    Some(format!("{}#{lado}", escolhida.url).into())
}

fn nomes(autores: &[Autor]) -> String {
    let lista: Vec<&str> = autores.iter().map(|a| a.name.as_str()).filter(|n| !n.is_empty()).collect();
    lista.join(", ")
}

fn indisponivel() -> Musica {
    Musica { titulo: "Indisponível".into(), ..Musica::default() }
}

fn da_faixa(f: FaixaApi, album: Option<&Colecao>) -> Musica {
    if f.name.is_empty() && f.uri.is_empty() {
        return indisponivel();
    }
    let da_api = f.album.unwrap_or_default();
    Musica {
        titulo: if f.name.is_empty() { "Sem nome".into() } else { f.name.into() },
        artista: nomes(&f.artists).into(),
        autor: f
            .artists
            .first()
            .filter(|a| a.uri.starts_with("spotify:artist:"))
            .map(|a| (a.uri.clone().into(), a.name.clone().into())),
        album: album.map_or_else(|| da_api.name.into(), |a| a.nome.clone()),
        segundos: (f.duration_ms / 1000.) as f32,
        capa_pequena: album.map_or_else(|| escolher_capa(&da_api.images, 64), |a| a.capa_pequena.clone()),
        capa_grande: escolher_capa(&da_api.images, 300),
        uri: f.uri.into(),
    }
}

fn da_playlist(p: PlaylistApi) -> Colecao {
    let total = p.items.or(p.tracks).map_or(0, |t| t.total);
    let musicas = contar(total);
    let dono = p.owner.unwrap_or_default();
    Colecao {
        descricao: if dono.display_name.is_empty() {
            musicas.into()
        } else {
            format!("{} · {musicas}", dono.display_name).into()
        },
        dono: dono.id.into(),
        de_varios: p.collaborative,
        quantas: total,
        capa_pequena: escolher_capa(&p.images, 88),
        capa_media: escolher_capa(&p.images, 160),
        nome: if p.name.is_empty() { "Sem nome".into() } else { p.name.into() },
        uri: p.uri.into(),
    }
}

fn do_album(a: AlbumApi) -> Colecao {
    let ano = a.release_date.get(..4).unwrap_or_default();
    let artistas = nomes(&a.artists);
    Colecao {
        descricao: if ano.is_empty() { artistas.into() } else { format!("{artistas} · {ano}").into() },
        capa_pequena: escolher_capa(&a.images, 88),
        capa_media: escolher_capa(&a.images, 160),
        nome: a.name.into(),
        uri: a.uri.into(),
        ..Colecao::default()
    }
}

fn do_artista(a: ArtistaApi) -> Colecao {
    Colecao {
        descricao: "Artista".into(),
        capa_pequena: escolher_capa(&a.images, 88),
        capa_media: escolher_capa(&a.images, 160),
        nome: if a.name.is_empty() { "Sem nome".into() } else { a.name.into() },
        uri: a.uri.into(),
        ..Colecao::default()
    }
}

/// Lê uma folha de cartões: quantos existem, quantos vieram e os que servem.
fn ler_grade(
    conta: &Conta,
    pagina: &Pagina,
    aba: Aba,
    busca: &str,
    inicio: usize,
) -> Result<(usize, usize, Vec<Colecao>), Falha> {
    fn traduzir<T>(f: Folha<T>, ler: fn(T) -> Colecao) -> (usize, usize, Vec<Colecao>) {
        let vieram = f.items.len();
        let itens = f.items.into_iter().flatten().map(ler).filter(|c| !c.uri.is_empty()).collect();
        (f.total, vieram, itens)
    }
    if let Pagina::Artista(uri) = pagina {
        return Ok(traduzir(conta.albuns_do_artista(id_de(uri), inicio)?, do_album));
    }
    Ok(match aba {
        Aba::Artistas => traduzir(conta.buscar(busca, "artist", inicio)?.artists.unwrap_or_default(), do_artista),
        Aba::Albuns => traduzir(conta.buscar(busca, "album", inicio)?.albums.unwrap_or_default(), do_album),
        Aba::Playlists => {
            let (total, vieram, mut itens) =
                traduzir(conta.buscar(busca, "playlist", inicio)?.playlists.unwrap_or_default(), da_playlist);
            // A busca não conta as músicas; melhor calar do que dizer zero.
            for c in &mut itens {
                if let Some(dono) = c.descricao.strip_suffix("0 músicas").map(|d| d.trim_end_matches(" · ").to_owned()) {
                    c.descricao = if dono.is_empty() { "Playlist".into() } else { dono.into() };
                }
            }
            (total, vieram, itens)
        }
        Aba::Musicas => (0, 0, Vec::new()),
    })
}

/// O que dá para mandar tocar. Músicas locais só existem no PC de quem as colocou.
fn tocavel(uri: &str) -> bool {
    uri.starts_with("spotify:track:") || uri.starts_with("spotify:episode:")
}

impl ByTune {
    // ---- Conta ----

    pub fn iniciar_biblioteca(&mut self, cx: &mut Context<Self>) {
        if let Some(conta) = Conta::salva() {
            self.usar_conta(conta, cx);
        }
    }

    fn usar_conta(&mut self, conta: Conta, cx: &mut Context<Self>) {
        self.biblioteca.listas.clear();
        self.biblioteca.conta = Some(Arc::new(conta));
        self.biblioteca.acesso = Acesso::Pronto;
        self.biblioteca.eu = Eu::NaoSei;
        if let Some(escolha) = &mut self.biblioteca.escolha {
            escolha.falta_liberar = false;
        }
        if self.caixa == Some(Caixa::Playlists) {
            self.saber_quem_sou(cx);
        }
        self.carregar_biblioteca(cx);
        self.garantir_lista(cx);
        self.conferir_atual(cx);
    }

    /// Lê o Client ID copiado e abre o login no navegador.
    pub fn colar_cliente(&mut self, cx: &mut Context<Self>) {
        let copiado = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
        let cliente = copiado.trim().to_ascii_lowercase();
        if !conta::cliente_valido(&cliente) {
            self.avisar("O que está copiado não é um Client ID. Ele tem 32 letras e números.", cx);
            return;
        }
        self.entrar(&cliente, cx);
    }

    /// Repete o login com o mesmo Client ID, para o Spotify pedir as permissões que faltam.
    pub fn liberar(&mut self, cx: &mut Context<Self>) {
        if let Some(cliente) = self.biblioteca.conta.as_ref().map(|c| c.cliente().to_owned()) {
            self.entrar(&cliente, cx);
        }
    }

    /// O login não foi até o fim. Quem já tinha acesso continua com ele.
    fn login_falhou(&mut self, motivo: Option<String>, cx: &mut Context<Self>) {
        match motivo {
            _ if self.biblioteca.conta.is_none() => {
                self.biblioteca.acesso = motivo.map_or(Acesso::SemConta, |m| Acesso::Erro(m.into()));
            }
            Some(motivo) => {
                self.biblioteca.acesso = Acesso::Pronto;
                self.avisar(motivo, cx);
            }
            None => self.biblioteca.acesso = Acesso::Pronto,
        }
        cx.notify();
    }

    fn entrar(&mut self, cliente: &str, cx: &mut Context<Self>) {
        let entrada = match Entrada::nova(cliente) {
            Ok(entrada) => entrada,
            Err(erro) => {
                self.login_falhou(Some(format!("Não abri o login: {erro}")), cx);
                return;
            }
        };
        self.cancelar_login();
        self.biblioteca.cancelar = Some(entrada.cancelar.clone());
        self.biblioteca.acesso = Acesso::Entrando;
        let marca = entrada.cancelar.clone();
        cx.open_url(&entrada.pagina);
        let espera = cx.background_executor().spawn(async move { entrada.esperar() });
        cx.spawn(async move |este, cx| {
            let resultado = espera.await;
            let _ = este.update(cx, |este, cx| {
                // Um login mais novo ou o "Cancelar" já tomaram o lugar deste.
                if marca.load(Ordering::Relaxed) {
                    return;
                }
                este.biblioteca.cancelar = None;
                match resultado {
                    Ok(conta) => {
                        este.biblioteca.liberou = true;
                        este.usar_conta(conta, cx);
                    }
                    Err(erro) => este.login_falhou(Some(format!("O login não terminou: {erro}.")), cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn cancelar_login(&mut self) {
        if let Some(cancelar) = self.biblioteca.cancelar.take() {
            cancelar.store(true, Ordering::Relaxed);
        }
    }

    pub fn desistir_login(&mut self, cx: &mut Context<Self>) {
        self.cancelar_login();
        self.login_falhou(None, cx);
    }

    pub fn desconectar(&mut self, cx: &mut Context<Self>) {
        Conta::esquecer();
        self.trocar_acesso(Acesso::SemConta, cx);
    }

    fn trocar_acesso(&mut self, acesso: Acesso, cx: &mut Context<Self>) {
        self.cancelar_login();
        let geracao = self.biblioteca.geracao.wrapping_add(1);
        self.biblioteca = Biblioteca { acesso, geracao, ..Biblioteca::default() };
        self.historico.clear();
        self.caixa = None;
        self.mostrar(Pagina::Inicio, cx);
    }

    /// Texto para mostrar. Se o acesso caiu de vez, volta para a tela de conectar.
    fn explicar(&mut self, falha: &Falha, cx: &mut Context<Self>) -> SharedString {
        let texto = SharedString::from(falha.texto());
        if *falha == Falha::Sessao {
            Conta::esquecer();
            self.trocar_acesso(Acesso::Erro(texto.clone()), cx);
        }
        texto
    }

    // ---- Leitura ----

    /// Esquece o que foi lido e lê de novo, para pegar mudanças feitas em outro aparelho.
    pub fn atualizar_biblioteca(&mut self, cx: &mut Context<Self>) {
        self.biblioteca.listas.clear();
        self.biblioteca.grades.clear();
        self.biblioteca.curtidas.clear();
        self.carregar_biblioteca(cx);
        self.garantir_lista(cx);
        self.conferir_atual(cx);
        cx.notify();
    }

    fn carregar_biblioteca(&mut self, cx: &mut Context<Self>) {
        let Some(conta) = self.biblioteca.conta.clone() else { return };
        if self.biblioteca.carregando {
            return;
        }
        self.biblioteca.carregando = true;
        let geracao = self.biblioteca.geracao;
        cx.spawn(async move |este, cx| {
            let ler = {
                let conta = conta.clone();
                cx.background_executor().spawn(async move {
                    let mut todas = Vec::new();
                    loop {
                        let f = conta.playlists(todas.len())?;
                        let vieram = f.items.len();
                        todas.extend(f.items);
                        if vieram == 0 || todas.len() >= f.total || todas.len() >= 500 {
                            return Ok::<_, Falha>(todas.into_iter().flatten().map(da_playlist).collect::<Vec<_>>());
                        }
                    }
                })
            };
            let playlists = ler.await;
            let seguir = este.update(cx, |este, cx| {
                if este.biblioteca.geracao != geracao {
                    return false;
                }
                let deu = este.receber_colecoes(playlists, false, cx);
                este.atualizar_capas(cx);
                cx.notify();
                deu
            });
            if !matches!(seguir, Ok(true)) {
                return;
            }
            let ler = cx.background_executor().spawn(async move {
                let mut todos = Vec::new();
                loop {
                    let f = conta.albuns(todos.len())?;
                    let vieram = f.items.len();
                    todos.extend(f.items);
                    if vieram == 0 || todos.len() >= f.total || todos.len() >= 300 {
                        return Ok::<_, Falha>(
                            todos.into_iter().flatten().map(|a| do_album(a.album)).collect::<Vec<_>>(),
                        );
                    }
                }
            });
            let albuns = ler.await;
            let _ = este.update(cx, |este, cx| {
                if este.biblioteca.geracao != geracao {
                    return;
                }
                este.biblioteca.carregando = false;
                este.receber_colecoes(albuns, true, cx);
                este.atualizar_capas(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn receber_colecoes(
        &mut self,
        lidas: Result<Vec<Colecao>, Falha>,
        albuns: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        match lidas {
            Ok(lidas) if albuns => self.biblioteca.albuns = lidas,
            Ok(lidas) => self.biblioteca.playlists = lidas,
            Err(falha) => {
                self.biblioteca.carregando = false;
                let texto = self.explicar(&falha, cx);
                self.avisar(texto, cx);
                return false;
            }
        }
        true
    }

    fn fonte(&self, pagina: &Pagina) -> Option<Fonte> {
        Some(match pagina {
            Pagina::Playlist(uri) => Fonte::Playlist(id_de(uri).to_owned()),
            Pagina::Album(_) => Fonte::Album(Box::new(self.biblioteca.colecao(pagina)?.clone())),
            Pagina::Curtidas => Fonte::Curtidas,
            Pagina::MaisOuvidas => Fonte::MaisOuvidas,
            Pagina::Recentes => Fonte::Recentes,
            // O Spotify deixou de listar as músicas de um artista; a busca pelo nome faz o papel.
            Pagina::Artista(_) => {
                let nome = self.biblioteca.colecao(pagina)?.nome.replace('"', "");
                Fonte::Busca(format!("artist:\"{nome}\""))
            }
            Pagina::Busca if !self.biblioteca.busca_feita.is_empty() => {
                Fonte::Busca(self.biblioteca.busca_feita.clone())
            }
            _ => return None,
        })
    }

    /// Pede a próxima folha que falta entre as linhas que estão na tela.
    pub fn garantir_lista(&mut self, cx: &mut Context<Self>) {
        let Some(conta) = self.biblioteca.conta.clone() else { return };
        let pagina = self.pagina.clone();
        if self.biblioteca.aba(&pagina) != Aba::Musicas {
            self.garantir_grade(false, cx);
            return;
        }
        let Some(fonte) = self.fonte(&pagina) else { return };
        let visiveis = self.biblioteca.visiveis.clone();
        let lista = self.biblioteca.listas.entry(pagina.clone()).or_default();
        if lista.pedindo || lista.erro.is_some() {
            return;
        }
        let inicio = if lista.iniciada {
            let fim = visiveis.end.min(lista.itens.len());
            match (visiveis.start..fim).find(|&i| lista.itens[i].is_none()) {
                Some(i) => i / fonte.folha() * fonte.folha(),
                None => return,
            }
        } else {
            0
        };
        lista.pedindo = true;
        let geracao = self.biblioteca.geracao;
        let pedida = fonte.clone();
        let leitura = cx.background_executor().spawn(async move { pedida.ler(&conta, inicio) });
        cx.spawn(async move |este, cx| {
            let lida = leitura.await;
            let _ = este.update(cx, |este, cx| {
                if este.biblioteca.geracao != geracao || este.fonte(&pagina).as_ref() != Some(&fonte) {
                    return;
                }
                este.receber_folha(pagina, inicio, lida, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn receber_folha(
        &mut self,
        pagina: Pagina,
        inicio: usize,
        lida: Result<(usize, Vec<Musica>), Falha>,
        cx: &mut Context<Self>,
    ) {
        match lida {
            Ok((total, musicas)) => {
                let uris: Vec<SharedString> =
                    musicas.iter().map(|m| m.uri.clone()).filter(|u| tocavel(u)).collect();
                match pagina {
                    Pagina::Curtidas => self.biblioteca.curtidas.extend(uris.into_iter().map(|u| (u, true))),
                    Pagina::Busca | Pagina::Artista(_) | Pagina::MaisOuvidas | Pagina::Recentes => {
                        for grupo in uris.chunks(40) {
                            self.conferir_curtidas(grupo.to_vec(), cx);
                        }
                    }
                    _ => {}
                }
                let lista = self.biblioteca.listas.entry(pagina).or_default();
                lista.pedindo = false;
                lista.encaixar(inicio, total, musicas);
            }
            Err(falha) => {
                let mut texto = self.explicar(&falha, cx);
                if matches!(falha, Falha::Negado | Falha::NaoAchou) && matches!(pagina, Pagina::Playlist(_)) {
                    texto = "O Spotify não mostra as músicas desta playlist para outros apps. \
                             Tente tocar ela inteira pelo botão acima."
                        .into();
                }
                let falta_liberar =
                    falha == Falha::Negado && matches!(pagina, Pagina::MaisOuvidas | Pagina::Recentes);
                if falta_liberar {
                    texto = "Falta você liberar esta lista no Spotify. É um clique, uma vez só.".into();
                }
                if falha != Falha::Sessao {
                    let lista = self.biblioteca.listas.entry(pagina).or_default();
                    lista.falta_liberar = falta_liberar;
                    lista.pedindo = false;
                    lista.erro = Some(texto);
                }
            }
        }
        self.garantir_lista(cx);
        self.atualizar_capas(cx);
        cx.notify();
    }

    pub fn mudar_aba(&mut self, aba: Aba, cx: &mut Context<Self>) {
        self.biblioteca.abas.insert(self.pagina.clone(), aba);
        self.voltar_ao_topo();
        self.garantir_lista(cx);
        self.atualizar_capas(cx);
        cx.notify();
    }

    /// Lê os cartões da aba aberta; com `mais`, a folha seguinte.
    pub fn garantir_grade(&mut self, mais: bool, cx: &mut Context<Self>) {
        let Some(conta) = self.biblioteca.conta.clone() else { return };
        let pagina = self.pagina.clone();
        let aba = self.biblioteca.aba(&pagina);
        let busca = self.biblioteca.busca_feita.clone();
        if pagina == Pagina::Busca && busca.is_empty() {
            return;
        }
        let chave = (pagina, aba);
        let grade = self.biblioteca.grades.entry(chave.clone()).or_default();
        if grade.pedindo || (grade.iniciada && !mais) || (grade.erro.is_some() && !mais) {
            return;
        }
        grade.pedindo = true;
        grade.erro = None;
        let inicio = grade.lidas;
        let geracao = self.biblioteca.geracao;
        let leitura = {
            let (chave, busca) = (chave.clone(), busca.clone());
            cx.background_executor().spawn(async move { ler_grade(&conta, &chave.0, chave.1, &busca, inicio) })
        };
        cx.spawn(async move |este, cx| {
            let lida = leitura.await;
            let _ = este.update(cx, |este, cx| {
                let mudou = chave.0 == Pagina::Busca && este.biblioteca.busca_feita != busca;
                if este.biblioteca.geracao != geracao || mudou {
                    return;
                }
                let lida = lida.map_err(|falha| (falha == Falha::Sessao, este.explicar(&falha, cx)));
                if matches!(lida, Err((true, _))) {
                    return;
                }
                let grade = este.biblioteca.grades.entry(chave).or_default();
                grade.pedindo = false;
                match lida {
                    Ok((total, vieram, itens)) => {
                        grade.iniciada = true;
                        grade.lidas += vieram;
                        for c in itens {
                            if !grade.itens.iter().any(|g| g.uri == c.uri) {
                                grade.itens.push(c);
                            }
                        }
                        grade.tem_mais = vieram > 0 && grade.lidas < total.min(MAXIMO_GRADE);
                    }
                    Err((_, texto)) => grade.erro = Some(texto),
                }
                este.atualizar_capas(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Abre um cartão da busca, que pode não estar na sua biblioteca.
    pub fn abrir_colecao(&mut self, colecao: Colecao, cx: &mut Context<Self>) {
        let uri = colecao.uri.clone();
        let pagina = match uri.split(':').nth(1) {
            Some("artist") => Pagina::Artista(uri.clone()),
            Some("album") => Pagina::Album(uri.clone()),
            Some("playlist") => Pagina::Playlist(uri.clone()),
            _ => return,
        };
        self.biblioteca.avulsas.insert(uri, colecao);
        self.ir(pagina, cx);
    }

    /// Página de um artista a partir do nome dele numa música. A foto vem depois.
    pub fn abrir_artista(&mut self, uri: SharedString, nome: SharedString, cx: &mut Context<Self>) {
        let conhecido = self.biblioteca.avulsas.get(&uri).cloned();
        let sem_foto = conhecido.as_ref().is_none_or(|c| c.capa_media.is_none());
        let colecao = conhecido.unwrap_or_else(|| Colecao {
            uri: uri.clone(),
            nome,
            descricao: "Artista".into(),
            ..Colecao::default()
        });
        self.abrir_colecao(colecao, cx);
        let Some(conta) = self.biblioteca.conta.clone().filter(|_| sem_foto) else { return };
        let id = id_de(&uri).to_owned();
        let leitura = cx.background_executor().spawn(async move { conta.artista(&id) });
        cx.spawn(async move |este, cx| {
            let Ok(artista) = leitura.await else { return };
            let _ = este.update(cx, |este, cx| {
                let lido = do_artista(artista);
                if let Some(c) = este.biblioteca.avulsas.get_mut(&uri) {
                    c.capa_pequena = lido.capa_pequena;
                    c.capa_media = lido.capa_media;
                }
                este.atualizar_capas(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn tentar_lista(&mut self, cx: &mut Context<Self>) {
        if let Some(lista) = self.biblioteca.listas.get_mut(&self.pagina) {
            lista.erro = None;
        }
        self.garantir_lista(cx);
    }

    /// A lista avisa quais linhas estão na tela enquanto desenha; o resto fica para depois.
    pub fn ver_linhas(&mut self, linhas: Range<usize>, menu: bool, cx: &mut Context<Self>) {
        let guardadas =
            if menu { &mut self.biblioteca.visiveis_menu } else { &mut self.biblioteca.visiveis };
        if *guardadas == linhas {
            return;
        }
        *guardadas = linhas;
        let este = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = este.update(cx, |este, cx| {
                este.garantir_lista(cx);
                este.atualizar_capas(cx);
            });
        });
    }

    pub fn voltar_ao_topo(&mut self) {
        self.biblioteca.visiveis = LINHAS_INICIAIS;
    }

    /// Só ao abrir a página: com ela aberta, a música que perdeu o coração continua na linha dela,
    /// para dar tempo de se arrepender.
    pub fn abriu_pagina(&mut self) {
        self.voltar_ao_topo();
        if self.pagina == Pagina::Curtidas && std::mem::take(&mut self.biblioteca.curtidas_mudaram) {
            self.biblioteca.listas.remove(&Pagina::Curtidas);
        }
        // O que você acabou de ouvir muda a cada visita.
        if self.pagina == Pagina::Recentes {
            self.biblioteca.listas.remove(&Pagina::Recentes);
        }
    }

    // ---- Busca ----

    /// Espera você parar de digitar, para não gastar um pedido por letra.
    pub fn digitou_busca(&mut self, cx: &mut Context<Self>) {
        if self.demo.is_some() {
            let achadas = dados::buscar(&self.busca).into_iter().map(Musica::da_demo).collect();
            self.biblioteca.listas.insert(Pagina::Busca, Lista::pronta(achadas));
            return;
        }
        self.biblioteca.espera_busca = Some(cx.spawn(async move |este, cx| {
            cx.background_executor().timer(ESPERA_DIGITACAO).await;
            let _ = este.update(cx, |este, cx| este.buscar_agora(cx));
        }));
    }

    pub fn buscar_agora(&mut self, cx: &mut Context<Self>) {
        let texto = self.busca.trim().to_owned();
        if self.demo.is_some() || texto == self.biblioteca.busca_feita {
            return;
        }
        self.biblioteca.busca_feita = texto;
        self.biblioteca.listas.remove(&Pagina::Busca);
        self.biblioteca.grades.retain(|(pagina, _), _| *pagina != Pagina::Busca);
        self.voltar_ao_topo();
        self.garantir_lista(cx);
        cx.notify();
    }

    // ---- Curtidas ----

    pub fn conferir_atual(&mut self, cx: &mut Context<Self>) {
        let uri = self.atual.as_ref().map(|m| m.uri.clone());
        self.conferir_curtidas(uri.into_iter().collect(), cx);
    }

    fn conferir_curtidas(&mut self, uris: Vec<SharedString>, cx: &mut Context<Self>) {
        let Some(conta) = self.biblioteca.conta.clone() else { return };
        let mut novas: Vec<SharedString> = uris
            .into_iter()
            .filter(|u| tocavel(u) && !self.biblioteca.curtidas.contains_key(u))
            .filter(|u| self.biblioteca.conferindo.insert(u.clone()))
            .collect();
        novas.truncate(40);
        if novas.is_empty() {
            return;
        }
        let geracao = self.biblioteca.geracao;
        let pedidas: Vec<String> = novas.iter().map(|u| u.to_string()).collect();
        let leitura = cx.background_executor().spawn(async move { conta.curtiu(&pedidas) });
        cx.spawn(async move |este, cx| {
            let lida = leitura.await;
            let _ = este.update(cx, |este, cx| {
                if este.biblioteca.geracao != geracao {
                    return;
                }
                for uri in &novas {
                    este.biblioteca.conferindo.remove(uri);
                }
                match lida {
                    Ok(respostas) => {
                        for (uri, curtida) in novas.into_iter().zip(respostas) {
                            // Se você clicou no coração nesse meio-tempo, vale o clique.
                            este.biblioteca.curtidas.entry(uri).or_insert(curtida);
                        }
                    }
                    Err(falha) => {
                        eprintln!("não conferi as curtidas: {}", falha.texto());
                        este.explicar(&falha, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn curtir(&mut self, uri: SharedString, cx: &mut Context<Self>) {
        let Some(&antes) = self.biblioteca.curtidas.get(&uri) else { return };
        self.biblioteca.curtidas.insert(uri.clone(), !antes);
        cx.notify();
        let Some(conta) = self.biblioteca.conta.clone() else { return };
        self.biblioteca.curtidas_mudaram = true;
        let geracao = self.biblioteca.geracao;
        let alvo = uri.to_string();
        let envio = cx.background_executor().spawn(async move { conta.curtir(&alvo, !antes) });
        cx.spawn(async move |este, cx| {
            let Err(falha) = envio.await else { return };
            let _ = este.update(cx, |este, cx| {
                if este.biblioteca.geracao != geracao {
                    return;
                }
                este.biblioteca.curtidas.insert(uri, antes);
                let texto = este.explicar(&falha, cx);
                este.avisar(texto, cx);
            });
        })
        .detach();
    }

    // ---- Pôr em playlists ----

    /// Abre a caixa de escolher a playlist.
    pub fn escolher_playlist(&mut self, musica: Musica, cx: &mut Context<Self>) {
        if self.biblioteca.acesso != Acesso::Pronto {
            self.avisar("Conecte a biblioteca do Spotify no Início para mexer nas suas playlists.", cx);
            return;
        }
        self.biblioteca.escolha = Some(Escolha { musica, enviando: None, falta_liberar: false, recado: None });
        self.biblioteca.visiveis_escolha = LINHAS_INICIAIS;
        self.caixa = Some(Caixa::Playlists);
        self.saber_quem_sou(cx);
        self.atualizar_capas(cx);
        cx.notify();
    }

    fn saber_quem_sou(&mut self, cx: &mut Context<Self>) {
        let Some(conta) = self.biblioteca.conta.clone().filter(|_| self.biblioteca.eu == Eu::NaoSei) else { return };
        self.biblioteca.eu = Eu::Lendo;
        let geracao = self.biblioteca.geracao;
        let leitura = cx.background_executor().spawn(async move { conta.quem_sou() });
        cx.spawn(async move |este, cx| {
            let lido = leitura.await;
            let _ = este.update(cx, |este, cx| {
                if este.biblioteca.geracao != geracao {
                    return;
                }
                match lido {
                    Ok(eu) => este.biblioteca.eu = Eu::Sou(eu.into()),
                    Err(falha) => {
                        este.biblioteca.eu = Eu::NaoSei;
                        let texto = este.explicar(&falha, cx);
                        if let Some(escolha) = &mut este.biblioteca.escolha {
                            escolha.recado = Some(texto);
                        }
                    }
                }
                este.atualizar_capas(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Quais linhas da caixa estão na tela, para baixar só as capas delas.
    pub fn ver_escolha(&mut self, linhas: Range<usize>, cx: &mut Context<Self>) {
        if self.biblioteca.visiveis_escolha == linhas {
            return;
        }
        self.biblioteca.visiveis_escolha = linhas;
        let este = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = este.update(cx, |este, cx| este.atualizar_capas(cx));
        });
    }

    /// Só sabe do que já foi lido ou posto por aqui; ler a playlist inteira gastaria muitos pedidos.
    fn ja_esta(&self, playlist: &SharedString, uri: &SharedString) -> bool {
        let b = &self.biblioteca;
        b.postas.contains(&(playlist.clone(), uri.clone()))
            || b.listas
                .get(&Pagina::Playlist(playlist.clone()))
                .is_some_and(|l| l.itens.iter().flatten().any(|m| m.uri == *uri))
    }

    pub fn por_na_playlist(&mut self, playlist: SharedString, cx: &mut Context<Self>) {
        let Some(escolha) = self.biblioteca.escolha.clone().filter(|e| e.enviando.is_none()) else { return };
        let Some(nome) = self.biblioteca.playlists.iter().find(|p| p.uri == playlist).map(|p| p.nome.clone()) else {
            return;
        };
        let uri = escolha.musica.uri.clone();
        let repetida = self.ja_esta(&playlist, &uri);
        let Some(guardada) = &mut self.biblioteca.escolha else { return };
        cx.notify();
        if repetida {
            guardada.recado = Some(format!("Esta música já está em “{nome}”.").into());
            return;
        }
        guardada.recado = None;
        guardada.enviando = Some(playlist.clone());
        let Some(conta) = self.biblioteca.conta.clone() else {
            // Na demonstração não há Spotify para avisar.
            self.entrou_na_playlist(playlist, nome, escolha.musica, cx);
            return;
        };
        let geracao = self.biblioteca.geracao;
        let alvo = id_de(&playlist).to_owned();
        let envio = cx.background_executor().spawn(async move { conta.por_na_playlist(&alvo, &uri) });
        cx.spawn(async move |este, cx| {
            let resultado = envio.await;
            let _ = este.update(cx, |este, cx| {
                if este.biblioteca.geracao != geracao {
                    return;
                }
                let falha = match resultado {
                    Ok(()) => return este.entrou_na_playlist(playlist, nome, escolha.musica, cx),
                    Err(falha) => falha,
                };
                let texto = este.explicar(&falha, cx);
                let falta_liberar = falha == Falha::Negado && !este.biblioteca.liberou;
                let recado = match falha {
                    _ if falta_liberar => None,
                    Falha::Negado => Some("O Spotify não deixou mexer nesta playlist.".into()),
                    _ => Some(texto),
                };
                // Você pode ter fechado a caixa e aberto com outra música enquanto esperava.
                let mesma = este.biblioteca.escolha.as_ref().is_some_and(|e| e.musica.uri == escolha.musica.uri);
                if let Some(e) = este.biblioteca.escolha.as_mut().filter(|_| mesma) {
                    e.enviando = None;
                    e.falta_liberar = falta_liberar;
                    e.recado = recado.clone();
                }
                if !mesma || este.caixa != Some(Caixa::Playlists) {
                    let motivo = recado.unwrap_or_else(|| "falta liberar no Spotify.".into());
                    este.avisar(format!("“{}” não entrou em “{nome}”: {motivo}", escolha.musica.titulo), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn entrou_na_playlist(&mut self, playlist: SharedString, nome: SharedString, musica: Musica, cx: &mut Context<Self>) {
        let b = &mut self.biblioteca;
        b.postas.insert((playlist.clone(), musica.uri.clone()));
        if let Some(p) = b.playlists.iter_mut().find(|p| p.uri == playlist)
            && b.conta.is_some()
        {
            p.mais_uma();
        }
        if let Some(lista) = b.listas.get_mut(&Pagina::Playlist(playlist)).filter(|l| l.iniciada) {
            lista.itens.push(Some(musica.clone()));
        }
        if b.escolha.as_ref().is_some_and(|e| e.musica.uri == musica.uri) {
            b.escolha = None;
            if self.caixa == Some(Caixa::Playlists) {
                self.caixa = None;
            }
        }
        self.avisar(format!("“{}” entrou em “{nome}”.", musica.titulo), cx);
        self.atualizar_capas(cx);
    }

    // ---- Tocar ----

    pub fn pagina_tocando(&self, pagina: &Pagina) -> bool {
        match pagina {
            Pagina::Playlist(uri) | Pagina::Album(uri) if self.demo.is_none() => {
                self.origem.as_ref().is_some_and(|o| o.uri == *uri)
            }
            _ => {
                if let Pagina::Artista(uri) = pagina
                    && self.origem.as_ref().is_some_and(|o| o.uri == *uri)
                {
                    return true;
                }
                self.biblioteca.tocada.as_ref() == Some(pagina)
                    && (self.demo.is_some() || self.origem.is_none())
            }
        }
    }

    /// Toca a página inteira ou a partir de uma linha dela.
    pub fn tocar_pagina(&mut self, pagina: Pagina, linha: Option<usize>, cx: &mut Context<Self>) {
        let itens = self.biblioteca.listas.get(&pagina).map(|l| l.itens.as_slice()).unwrap_or_default();
        if self.demo.is_some() {
            let fila: Vec<Musica> = itens.iter().flatten().cloned().collect();
            self.biblioteca.tocada = Some(pagina);
            self.tocar_fila_demo(fila, linha.unwrap_or(0), cx);
            return;
        }
        if self.conexao != Conexao::Pronto {
            self.avisar("O som ainda não ligou.", cx);
            return;
        }
        let pedido = match (&pagina, linha) {
            (Pagina::Playlist(uri) | Pagina::Album(uri), None) => {
                // Sem linha escolhida o Soloist resolve sozinho, sem gastar pedido da API.
                self.tocar_uri(uri);
                self.biblioteca.tocada = Some(pagina);
                return;
            }
            (Pagina::Playlist(uri) | Pagina::Album(uri), Some(n)) => {
                Pedido::Pronto(json!({ "context_uri": uri.as_ref(), "offset": { "position": n } }))
            }
            (Pagina::Artista(uri), None) => Pedido::Pronto(json!({ "context_uri": uri.as_ref() })),
            // No aleatório, sorteia da lista inteira em vez de só o bloco a partir da linha.
            (Pagina::Curtidas, _) if self.aleatorio && itens.len() > MAXIMO_FILA => Pedido::Sortear {
                fonte: Fonte::Curtidas,
                total: itens.len(),
                primeira: linha.and_then(|n| itens.get(n)?.as_ref()).map(|m| m.uri.to_string()),
            },
            _ => {
                let inicio = linha.unwrap_or(0);
                let trecho: Vec<Option<String>> = itens
                    .iter()
                    .skip(inicio)
                    .take(MAXIMO_FILA)
                    .map(|m| m.as_ref().map(|m| m.uri.to_string()))
                    .collect();
                let Some(fonte) = self.fonte(&pagina) else { return };
                Pedido::Completar { fonte, inicio, trecho }
            }
        };
        let Some(conta) = self.biblioteca.conta.clone() else { return };
        let aparelho = self.aparelho();
        // O Spotify desliga o aleatório ao receber uma lista solta; quem manda é o seu botão.
        let religar_aleatorio = self.aleatorio && !matches!(pedido, Pedido::Pronto(_));
        let continuacao = pedido.continuacao(itens.len());
        self.biblioteca.continuacao = None;
        self.biblioteca.tocada = Some(pagina);
        cx.spawn(async move |este, cx| {
            let preparo = {
                let conta = conta.clone();
                cx.background_executor().spawn(async move {
                    let corpo = pedido.corpo(&conta)?;
                    let resultado = conta.tocar(aparelho.as_deref(), &corpo);
                    Ok::<_, Falha>((corpo, resultado))
                })
            };
            let preparado = preparo.await;
            if let (Ok((corpo, _)), Some(mut c)) = (&preparado, continuacao) {
                c.enviadas = uris_de(corpo);
                let _ = este.update(cx, |este, _| este.biblioteca.continuacao = Some(c));
            }
            let resultado = match preparado {
                Ok((corpo, Err(Falha::NaoAchou))) => {
                    // O Spotify ainda não via o ByTune como aparelho: ativa e tenta mais uma vez.
                    let _ = este.update(cx, |este, _| este.ativar());
                    cx.background_executor().timer(Duration::from_millis(1500)).await;
                    cx.background_executor().spawn(async move { conta.tocar(None, &corpo) }).await
                }
                Ok((_, resultado)) => resultado,
                Err(falha) => Err(falha),
            };
            match resultado {
                Ok(()) if religar_aleatorio => {
                    cx.background_executor().timer(Duration::from_millis(1200)).await;
                    let _ = este.update(cx, |este, cx| {
                        if !este.aleatorio {
                            este.alternar_aleatorio(cx);
                        }
                    });
                }
                Ok(()) => {}
                Err(falha) => {
                    let _ = este.update(cx, |este, cx| {
                        let texto = este.explicar(&falha, cx);
                        este.avisar(texto, cx);
                    });
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Chamada quando a fila muda. Se o bloco das Curtidas ou da busca acabou, manda o próximo.
    pub fn continuar_lista(&mut self, acabou: bool, cx: &mut Context<Self>) {
        let (Some(c), Some(atual)) = (&self.biblioteca.continuacao, &self.atual) else { return };
        if !acabou || self.biblioteca.continuando || !self.ativo {
            return;
        }
        if self.origem.is_some() || !c.enviadas.contains(atual.uri.as_ref()) {
            self.biblioteca.continuacao = None;
            return;
        }
        let Some(conta) = self.biblioteca.conta.clone() else { return };
        let (fonte, inicio, total) = (c.fonte.clone(), c.proximo, c.total);
        let pedido = if self.aleatorio {
            Pedido::Sortear { fonte: fonte.clone(), total, primeira: None }
        } else if inicio < total {
            Pedido::Completar { fonte: fonte.clone(), inicio, trecho: vec![None; BLOCO.min(total - inicio)] }
        } else {
            self.biblioteca.continuacao = None;
            return;
        };
        self.biblioteca.continuando = true;
        let geracao = self.biblioteca.geracao;
        let leitura = cx.background_executor().spawn(async move { pedido.corpo(&conta) });
        cx.spawn(async move |este, cx| {
            let lido = leitura.await;
            let _ = este.update(cx, |este, cx| {
                if este.biblioteca.geracao != geracao {
                    return;
                }
                este.biblioteca.continuando = false;
                let ainda = este.atual.as_ref().map(|m| m.uri.to_string());
                let Some(c) = &mut este.biblioteca.continuacao else { return };
                match lido {
                    // Você pode ter trocado de música enquanto a lista era lida.
                    Ok(corpo) if ainda.is_some_and(|u| c.enviadas.contains(&u)) => {
                        let uris: Vec<String> = lista_de(&corpo).take(BLOCO).collect();
                        c.proximo = inicio + BLOCO;
                        c.enviadas = uris.iter().cloned().chain(este.atual.iter().map(|m| m.uri.to_string())).collect();
                        for uri in uris {
                            este.por_na_fila(&uri);
                        }
                    }
                    Ok(_) => este.biblioteca.continuacao = None,
                    Err(falha) => {
                        este.biblioteca.continuacao = None;
                        let texto = este.explicar(&falha, cx);
                        este.avisar(texto, cx);
                    }
                }
            });
        })
        .detach();
    }
}

fn lista_de(corpo: &Value) -> impl Iterator<Item = String> + '_ {
    corpo["uris"].as_array().into_iter().flatten().filter_map(|u| u.as_str().map(str::to_owned))
}

fn uris_de(corpo: &Value) -> HashSet<String> {
    lista_de(corpo).collect()
}

/// Embaralha sem viés (Fisher-Yates) com os números aleatórios do Windows.
fn embaralhar<T>(itens: &mut [T]) {
    for i in (1..itens.len()).rev() {
        let sorteio = getrandom::u32().unwrap_or(i as u32) as usize;
        itens.swap(i, sorteio % (i + 1));
    }
}

enum Pedido {
    /// Sorteia folhas da lista inteira e mistura as músicas delas.
    Sortear { fonte: Fonte, total: usize, primeira: Option<String> },
    Pronto(Value),
    /// Curtidas e busca não são listas para o Spotify: vai uma por uma, lendo as que faltam.
    Completar { fonte: Fonte, inicio: usize, trecho: Vec<Option<String>> },
}

impl Pedido {
    /// O que ainda sobra da lista depois deste bloco.
    fn continuacao(&self, total: usize) -> Option<Continuacao> {
        let (fonte, proximo) = match self {
            Pedido::Pronto(_) => return None,
            Pedido::Completar { fonte, inicio, trecho } => (fonte, inicio + trecho.len()),
            Pedido::Sortear { fonte, .. } => (fonte, 0),
        };
        (proximo < total).then(|| Continuacao { fonte: fonte.clone(), proximo, total, enviadas: HashSet::new() })
    }

    fn corpo(self, conta: &Conta) -> Result<Value, Falha> {
        let (fonte, inicio, mut trecho) = match self {
            Pedido::Pronto(corpo) => return Ok(corpo),
            Pedido::Sortear { fonte, total, primeira } => {
                let folha = fonte.folha();
                let mut folhas: Vec<usize> = (0..total.div_ceil(folha)).collect();
                embaralhar(&mut folhas);
                let mut uris = Vec::new();
                for n in folhas.into_iter().take(MAXIMO_FILA / folha) {
                    uris.extend(fonte.ler(conta, n * folha)?.1.into_iter().map(|m| m.uri.to_string()));
                }
                uris.retain(|u| tocavel(u) && Some(u) != primeira.as_ref());
                embaralhar(&mut uris);
                uris.splice(0..0, primeira.filter(|u| tocavel(u)));
                uris.truncate(MAXIMO_FILA);
                return if uris.is_empty() { Err(sem_musica()) } else { Ok(json!({ "uris": uris })) };
            }
            Pedido::Completar { fonte, inicio, trecho } => (fonte, inicio, trecho),
        };
        let folha = fonte.folha();
        while let Some(falta) = trecho.iter().position(Option::is_none) {
            let comeco = (inicio + falta) / folha * folha;
            let (_, musicas) = fonte.ler(conta, comeco)?;
            for (n, m) in musicas.into_iter().enumerate() {
                if let Some(vaga) = (comeco + n).checked_sub(inicio).and_then(|i| trecho.get_mut(i)) {
                    *vaga = Some(m.uri.to_string());
                }
            }
            // A lista encolheu no meio do caminho: segue com o que há.
            if trecho[falta].is_none() {
                break;
            }
        }
        let uris: Vec<String> = trecho.into_iter().flatten().filter(|u| tocavel(u)).collect();
        if uris.is_empty() {
            return Err(sem_musica());
        }
        Ok(json!({ "uris": uris }))
    }
}

fn sem_musica() -> Falha {
    Falha::Outra("não há música que dê para tocar aqui".into())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn imagem(url: &str, width: Option<u32>) -> Imagem {
        Imagem { url: url.into(), width }
    }

    #[test]
    fn escolhe_a_menor_capa_que_serve() {
        let tres = [imagem("https://g", Some(640)), imagem("https://m", Some(300)), imagem("https://p", Some(60))];
        assert_eq!(escolher_capa(&tres, 88).unwrap(), "https://m#88");
        assert_eq!(escolher_capa(&tres, 700).unwrap(), "https://g#700");
        assert_eq!(escolher_capa(&[imagem("https://x", None)], 88).unwrap(), "https://x#88");
        assert!(escolher_capa(&[imagem("file:///x", None)], 88).is_none());
        assert!(escolher_capa(&[], 88).is_none());
    }

    #[test]
    fn lista_encaixa_folhas_fora_de_ordem() {
        let mut lista = Lista::default();
        lista.encaixar(2, 5, vec![indisponivel(), indisponivel()]);
        let cheias: Vec<bool> = lista.itens.iter().map(Option::is_some).collect();
        assert_eq!(cheias, [false, false, true, true, false]);
        lista.encaixar(0, 1, vec![indisponivel()]);
        assert_eq!(lista.itens.len(), 1);
    }

    #[test]
    fn traduz_playlist_e_faixa_do_album() {
        let p: PlaylistApi = serde_json::from_str(
            r#"{"uri":"spotify:playlist:a","name":"Loser core","owner":{"display_name":"B"},"items":{"total":1200}}"#,
        )
        .unwrap();
        let mut p = da_playlist(p);
        assert_eq!(p.descricao, "B · 1.200 músicas");
        p.mais_uma();
        assert_eq!(p.descricao, "B · 1.201 músicas");
        let album = Colecao { nome: "Disco".into(), capa_pequena: Some("https://c#88".into()), ..Default::default() };
        let f: FaixaApi =
            serde_json::from_str(r#"{"uri":"spotify:track:x","name":"n","duration_ms":61000,"artists":[{"name":"a"}]}"#).unwrap();
        let m = da_faixa(f, Some(&album));
        assert_eq!((m.album.as_ref(), m.segundos), ("Disco", 61.));
        assert_eq!(m.capa_pequena, album.capa_pequena);
    }

    #[test]
    fn embaralhar_mantem_tudo_e_muda_a_ordem() {
        let mut n: Vec<usize> = (0..200).collect();
        embaralhar(&mut n);
        assert_ne!(n, (0..200).collect::<Vec<_>>());
        n.sort();
        assert_eq!(n, (0..200).collect::<Vec<_>>());
    }

    #[test]
    fn so_continua_quando_sobra_lista() {
        let bloco = |inicio, n| Pedido::Completar { fonte: Fonte::Curtidas, inicio, trecho: vec![None; n] };
        assert_eq!(bloco(4, 150).continuacao(1019).unwrap().proximo, 154);
        assert!(bloco(900, 119).continuacao(1019).is_none());
        assert!(Pedido::Pronto(json!({})).continuacao(1019).is_none());
    }

    #[test]
    fn acha_colecao_aberta_pela_busca() {
        let mut b = Biblioteca::default();
        let uri = SharedString::from("spotify:artist:a");
        assert!(b.colecao(&Pagina::Artista(uri.clone())).is_none());
        b.avulsas.insert(uri.clone(), Colecao { uri: uri.clone(), ..Default::default() });
        assert!(b.colecao(&Pagina::Artista(uri)).is_some());
    }

    #[test]
    fn so_mostra_playlists_em_que_da_para_mexer() {
        let ler = |texto: &str| da_playlist(serde_json::from_str(texto).unwrap());
        let mut b = Biblioteca {
            playlists: vec![
                ler(r#"{"uri":"spotify:playlist:minha","owner":{"id":"eu"},"collaborative":false}"#),
                ler(r#"{"uri":"spotify:playlist:alheia","owner":{"id":"outro"},"collaborative":null}"#),
                ler(r#"{"uri":"spotify:playlist:aberta","owner":{"id":"outro"},"collaborative":true}"#),
                ler(r#"{"uri":"spotify:playlist:sem-dono","owner":null}"#),
            ],
            ..Default::default()
        };
        let ids = |b: &Biblioteca| b.minhas_playlists().map(|p| id_de(&p.uri).to_owned()).collect::<Vec<_>>();
        assert_eq!(ids(&b), ["aberta"], "sem saber quem você é");
        b.eu = Eu::Sou("eu".into());
        assert_eq!(ids(&b), ["minha", "aberta"]);
    }

    #[test]
    fn musica_local_nao_vai_para_a_fila() {
        assert!(tocavel("spotify:track:1") && !tocavel("spotify:local:x") && !tocavel(""));
    }

    #[test]
    fn demo_tem_todas_as_paginas() {
        let b = Biblioteca::da_demo();
        assert!(b.playlists.iter().all(|p| b.listas.contains_key(&Pagina::Playlist(p.uri.clone()))));
        assert!(b.albuns.iter().all(|a| b.listas.contains_key(&Pagina::Album(a.uri.clone()))));
        assert_eq!(b.listas[&Pagina::Curtidas].itens.len(), dados::TOTAL_CURTIDAS);
    }
}
