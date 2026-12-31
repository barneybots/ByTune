//! Estado do app. No modo normal quem manda é o Soloist: os botões enviam comandos e a tela segue
//! o que ele responde. Com `--demo`, o player é de mentira e usa os dados de `dados.rs`.

use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures::{StreamExt, channel::mpsc};
use gpui::{
    Bounds, ClipboardItem, Context, FocusHandle, Hsla, Image, Pixels, Point, ScrollHandle, SharedString, Size,
    Task, UniformListScrollHandle, Window, WindowBackgroundAppearance, hsla, px, rgb, size,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    biblioteca::Biblioteca,
    capas::{self, Capas},
    dados,
    dormir::Dormir,
    instalar,
    letra::Painel,
    musica::{Musica, Origem, nome_da_qualidade},
    recursos,
    saida::{self, Saida},
    sistema::{self, Acao, Midia},
    soloist::{self, Conexao, Evento, Mensagem, NaFila, Partida, Pasta, Posicao},
    som::{LIMITE, Nivel, Som},
};

pub const PLAYLISTS_NO_INICIO: usize = 6;
pub const ALBUNS_NO_INICIO: usize = 12;
const PASSO: Duration = Duration::from_millis(250);
/// Quantas músicas da fila o app pede e mostra.
const TAMANHO_FILA: usize = 40;
const TAMANHO_ANTERIORES: usize = 15;
/// Mudar o equalizador reabre o Soloist; esta espera junta vários toques numa vez só.
const ESPERA_SOM: Duration = Duration::from_millis(900);
/// O Soloist precisa de um instante depois de virar o aparelho escolhido para aceitar o resto.
const ESPERA_ATIVAR: Duration = Duration::from_millis(1000);

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Pagina {
    Inicio,
    Agora,
    Busca,
    Curtidas,
    /// Endereço da playlist no Spotify.
    Playlist(SharedString),
    Album(SharedString),
    Artista(SharedString),
    MaisOuvidas,
    Recentes,
    Letra,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Vidro {
    Desfocado,
    Mica,
    Solido,
}

impl Vidro {
    pub fn fundo(self) -> WindowBackgroundAppearance {
        match self {
            Vidro::Desfocado => WindowBackgroundAppearance::Blurred,
            Vidro::Mica => WindowBackgroundAppearance::MicaAltBackdrop,
            Vidro::Solido => WindowBackgroundAppearance::Opaque,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repetir {
    Nao,
    Tudo,
    Uma,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Barra {
    Progresso,
    Volume,
    Grave,
    /// Uma das seis faixas do equalizador, em pé.
    Faixa(usize),
}

/// Caixa aberta por cima da janela. Só uma por vez.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Caixa {
    Ajustes,
    Som,
    Dormir,
    /// Escolher em qual playlist a música entra.
    Playlists,
}

impl Barra {
    fn do_som(self) -> bool {
        matches!(self, Barra::Grave | Barra::Faixa(_))
    }
}

/// Onde a música estava quando o Soloist foi reaberto para trocar o som.
struct Retomar {
    uri: SharedString,
    segundos: f32,
    tocando: bool,
    quando: Instant,
}

/// O que fica salvo entre uma abertura e outra.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    pub vidro: Vidro,
    pub escuro: f32,
    pub volume: f32,
    /// Fechar a janela deixa a música tocando, com o ícone perto do relógio.
    pub bandeja: bool,
    pub som: Som,
    pub nivel: Nivel,
    /// `None` segue a saída padrão do Windows.
    pub saida: Option<Saida>,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            vidro: Vidro::Desfocado,
            escuro: 0.5,
            volume: 0.4,
            bandeja: false,
            som: Som::default(),
            nivel: Nivel::default(),
            saida: None,
        }
    }
}

impl Ajustes {
    pub fn ler(pasta: Option<&Pasta>) -> Self {
        let mut lidos: Self = pasta
            .and_then(|p| std::fs::read(p.ajustes()).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        lidos.volume = lidos.volume.clamp(0., 1.);
        lidos.escuro = lidos.escuro.clamp(0., 1.);
        lidos.som = lidos.som.dentro_do_limite();
        lidos
    }
}

/// Fila da demonstração.
pub struct Demo {
    fila: Vec<Musica>,
    posicao: usize,
    sorteio: u32,
}

pub struct ByTune {
    pub demo: Option<Demo>,
    pub biblioteca: Biblioteca,
    pub conexao: Conexao,
    pub atual: Option<Musica>,
    pub seguintes: Vec<Musica>,
    pub anteriores: Vec<Musica>,
    pub origem: Option<Origem>,
    pub qualidade: Option<&'static str>,
    /// O ByTune é o aparelho escolhido no Spotify, e não o celular, por exemplo.
    pub ativo: bool,
    pub pagina: Pagina,
    pub historico: Vec<Pagina>,
    /// Conta as trocas de página, para a nova aparecer suave.
    pub trocas: usize,
    pub tocando: bool,
    pub segundos: f32,
    pub volume: f32,
    pub mudo: bool,
    pub aleatorio: bool,
    pub repetir: Repetir,
    pub ver_fila: bool,
    pub ver_anteriores: bool,
    pub aviso: Option<SharedString>,
    pub caixa: Option<Caixa>,
    pub painel: Painel,
    pub dormir: Dormir,
    pub som: Som,
    pub nivel: Nivel,
    pub saida: Option<Saida>,
    /// As saídas ligadas, lidas ao abrir a caixa do som.
    pub saidas: Vec<Saida>,
    /// A escolhida não estava ligada quando o Soloist abriu.
    pub sem_saida: bool,
    /// Com o que o Soloist foi aberto.
    aberto_com: Partida,
    /// Você escolheu de novo uma saída que faltava: reabre mesmo sem mudança.
    insistir: bool,
    /// O Soloist está reabrindo só para trocar o som; a tela segue mostrando a música.
    pub trocando_som: bool,
    retomar: Option<Retomar>,
    espera_som: Option<Task<()>>,
    pub ver_albuns: bool,
    pub mini: bool,
    pub vidro: Vidro,
    pub escuro: f32,
    pub bandeja: bool,
    /// Guardada na bandeja: nada é desenhado e só as capas da música ficam na memória.
    pub escondida: bool,
    pub busca: String,
    pub marcado_desde: Option<usize>,
    pub foco_busca: FocusHandle,
    pub foco: FocusHandle,
    pub area_progresso: Rc<Cell<Bounds<Pixels>>>,
    pub area_volume: Rc<Cell<Bounds<Pixels>>>,
    pub area_grave: Rc<Cell<Bounds<Pixels>>>,
    pub areas_faixas: [Rc<Cell<Bounds<Pixels>>>; 6],
    pub arrasto: Option<Barra>,
    pub lista: UniformListScrollHandle,
    pub lista_menu: UniformListScrollHandle,
    pub rolagem: ScrollHandle,
    pub capas_demo: Vec<Arc<Image>>,
    pub miniaturas_demo: Vec<Arc<Image>>,
    pub capas: Capas,
    /// Quanto já baixou do Soloist, de 0 a 100.
    pub baixando: Option<u8>,
    /// Mostra os passos da chave mesmo com uma já guardada.
    pub trocando_chave: bool,
    /// Dias até o Soloist vencer.
    pub dias: Option<i64>,
    pasta: Option<Pasta>,
    midia: Option<Midia>,
    janela: Option<isize>,
    acoes: Option<Task<()>>,
    comandos: Option<mpsc::UnboundedSender<String>>,
    pedi_fila: bool,
    /// Segundo da música no instante marcado; a posição atual é calculada a partir daqui.
    marco: (Instant, f32),
    ultimo_volume: Instant,
    tamanho_normal: Size<Pixels>,
    relogio: Option<Task<()>>,
    ligacao: Option<Task<()>>,
    fim_do_aviso: Option<Task<()>>,
}

impl ByTune {
    pub fn novo(
        demo: bool,
        pasta: Option<Pasta>,
        ajustes: Ajustes,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let foco = cx.focus_handle();
        window.focus(&foco, cx);
        let mut este = Self {
            demo: demo.then(|| Demo {
                fila: dados::PLAYLISTS[0].faixas.iter().map(|&f| Musica::da_demo(f)).collect(),
                posicao: 0,
                sorteio: 0x9e37_79b9,
            }),
            biblioteca: if demo { Biblioteca::da_demo() } else { Biblioteca::default() },
            conexao: if demo { Conexao::Pronto } else { Conexao::Ligando },
            atual: None,
            seguintes: Vec::new(),
            anteriores: Vec::new(),
            origem: None,
            qualidade: None,
            ativo: demo,
            pagina: Pagina::Inicio,
            historico: Vec::new(),
            trocas: 0,
            tocando: false,
            segundos: 0.,
            volume: ajustes.volume,
            mudo: false,
            aleatorio: false,
            repetir: Repetir::Nao,
            ver_fila: true,
            ver_anteriores: false,
            aviso: None,
            caixa: None,
            painel: Painel::default(),
            dormir: Dormir::default(),
            som: ajustes.som,
            nivel: ajustes.nivel,
            saida: ajustes.saida,
            saidas: Vec::new(),
            sem_saida: false,
            aberto_com: Partida::default(),
            insistir: false,
            trocando_som: false,
            retomar: None,
            espera_som: None,
            ver_albuns: false,
            mini: false,
            vidro: ajustes.vidro,
            escuro: ajustes.escuro,
            bandeja: ajustes.bandeja,
            escondida: false,
            busca: String::new(),
            marcado_desde: None,
            foco_busca: cx.focus_handle(),
            foco,
            area_progresso: Rc::default(),
            area_volume: Rc::default(),
            area_grave: Rc::default(),
            areas_faixas: Default::default(),
            arrasto: None,
            lista: UniformListScrollHandle::new(),
            lista_menu: UniformListScrollHandle::new(),
            rolagem: ScrollHandle::new(),
            capas_demo: if demo { recursos::capas() } else { Vec::new() },
            miniaturas_demo: if demo { recursos::miniaturas() } else { Vec::new() },
            capas: Capas::default(),
            baixando: None,
            trocando_chave: false,
            dias: None,
            pasta,
            midia: None,
            janela: sistema::janela(window),
            acoes: None,
            comandos: None,
            pedi_fila: false,
            marco: (Instant::now(), 0.),
            ultimo_volume: Instant::now(),
            tamanho_normal: size(px(1240.), px(800.)),
            relogio: None,
            ligacao: None,
            fim_do_aviso: None,
        };
        if demo {
            este.espelhar_demo();
        } else {
            este.ligar_ao_windows(cx);
            este.ligar(cx);
            este.iniciar_biblioteca(cx);
        }
        let entidade = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            entidade
                .update(cx, |este, cx| {
                    este.salvar_ajustes();
                    if este.bandeja && este.demo.is_none() {
                        este.esconder(cx);
                        return false;
                    }
                    sistema::fechar_bandeja();
                    true
                })
                .unwrap_or(true)
        });
        este
    }

    // ---- Windows ----

    fn ligar_ao_windows(&mut self, cx: &mut Context<Self>) {
        let (envia, mut acoes) = mpsc::unbounded();
        if let Some(janela) = self.janela {
            match Midia::nova(janela, envia.clone()) {
                Ok(midia) => self.midia = Some(midia),
                Err(erro) => eprintln!("sem teclas de mídia: {erro}"),
            }
        }
        sistema::ouvir_outra_abertura(envia.clone());
        sistema::abrir_bandeja(envia);
        self.acoes = Some(cx.spawn(async move |este, cx| {
            while let Some(acao) = acoes.next().await {
                if este.update(cx, |este, cx| este.atender(acao, cx)).is_err() {
                    break;
                }
            }
        }));
    }

    fn atender(&mut self, acao: Acao, cx: &mut Context<Self>) {
        match acao {
            Acao::TocarPausar => self.tocar(!self.tocando, cx),
            Acao::Tocar => self.tocar(true, cx),
            Acao::Pausar => self.tocar(false, cx),
            Acao::Proxima => self.proxima(cx),
            Acao::Anterior => self.anterior(cx),
            Acao::Mostrar => {
                if let Some(janela) = self.janela {
                    sistema::mostrar(janela);
                }
                self.escondida = false;
                self.atualizar_capas(cx);
                self.conferir_letra(cx);
                cx.notify();
            }
            Acao::Sair => {
                self.salvar_ajustes();
                sistema::fechar_bandeja();
                cx.quit();
            }
        }
    }

    fn esconder(&mut self, cx: &mut Context<Self>) {
        let Some(janela) = self.janela else { return };
        self.escondida = true;
        self.caixa = None;
        sistema::esconder(janela);
        self.atualizar_capas(cx);
    }

    pub fn mudar_bandeja(&mut self, bandeja: bool, cx: &mut Context<Self>) {
        self.bandeja = bandeja;
        self.salvar_ajustes();
        cx.notify();
    }

    /// Leva a música de agora para o cartão de mídia e para o ícone perto do relógio.
    fn contar_ao_windows(&mut self) {
        let Some(midia) = &mut self.midia else { return };
        // Quando toca no celular, as teclas do PC não são nossas.
        midia.atualizar(self.atual.as_ref().filter(|_| self.ativo), self.tocando);
        sistema::dica_da_bandeja(match &self.atual {
            Some(m) if self.tocando => format!("{} · {}", m.titulo, m.artista),
            _ => "ByTune".into(),
        });
    }

    pub fn salvar_ajustes(&self) {
        let Some(pasta) = &self.pasta else { return };
        let ajustes = Ajustes {
            vidro: self.vidro,
            escuro: self.escuro,
            volume: self.volume,
            bandeja: self.bandeja,
            som: self.som,
            nivel: self.nivel,
            saida: self.saida.clone(),
        };
        if let Some(pai) = pasta.ajustes().parent() {
            let _ = std::fs::create_dir_all(pai);
        }
        let gravado = serde_json::to_vec_pretty(&ajustes)
            .map_err(std::io::Error::from)
            .and_then(|bytes| std::fs::write(pasta.ajustes(), bytes));
        if let Err(erro) = gravado {
            eprintln!("não salvei os ajustes: {erro}");
        }
    }

    // ---- Soloist ----

    /// Abre o Soloist e passa a seguir o que ele diz. Serve também para tentar de novo.
    pub fn ligar(&mut self, cx: &mut Context<Self>) {
        let Some(pasta) = self.pasta.clone() else { return };
        let falta = if !pasta.programa().is_file() {
            Some(Conexao::SemPrograma)
        } else if !pasta.tem_chave() {
            Some(Conexao::SemChave)
        } else {
            None
        };
        if let Some(falta) = falta {
            self.conexao = falta;
            cx.notify();
            return;
        }
        self.ver_validade(cx);
        let (envia_comando, comandos) = mpsc::unbounded();
        let (envia_evento, mut eventos) = mpsc::unbounded();
        self.comandos = Some(envia_comando);
        self.pedi_fila = false;
        self.conexao = Conexao::Ligando;
        self.aberto_com = self.partida();
        self.sem_saida = false;
        self.insistir = false;
        let motor = cx
            .background_executor()
            .spawn(soloist::manter(pasta, self.aberto_com.clone(), comandos, envia_evento));
        self.ligacao = Some(cx.spawn(async move |este, cx| {
            let _motor = motor;
            while let Some(evento) = eventos.next().await {
                if este.update(cx, |este, cx| este.receber(evento, cx)).is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn partida(&self) -> Partida {
        Partida {
            volume: (self.volume * 100.).round() as u8,
            som: self.som,
            nivel: self.nivel,
            saida: self.saida.as_ref().map(|s| s.id.clone()),
        }
    }

    pub fn mudar_nivel(&mut self, nivel: Nivel, cx: &mut Context<Self>) {
        self.nivel = nivel;
        self.agendar_som(cx);
    }

    pub fn mudar_saida(&mut self, saida: Option<Saida>, cx: &mut Context<Self>) {
        self.insistir = self.sem_saida && saida.is_some();
        self.saida = saida;
        self.agendar_som(cx);
    }

    /// Fones entram e saem, então a lista é lida toda vez que a caixa do som abre.
    fn ler_saidas(&mut self, cx: &mut Context<Self>) {
        if self.demo.is_some() {
            self.saidas = ["Alto-falantes", "Fone Bluetooth", "Monitor"]
                .map(|n| Saida { id: n.into(), nome: n.into() })
                .to_vec();
            return;
        }
        let leitura = cx.background_executor().spawn(async { saida::listar() });
        cx.spawn(async move |este, cx| {
            let lidas = leitura.await;
            let _ = este.update(cx, |este, cx| {
                match lidas {
                    Ok(lidas) => este.saidas = lidas,
                    Err(erro) => eprintln!("não li as saídas de som: {erro}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Mudou o equalizador: salva já e reabre o Soloist quando os toques pararem.
    pub fn mudar_som(&mut self, som: Som, cx: &mut Context<Self>) {
        self.som = som;
        self.agendar_som(cx);
    }

    fn agendar_som(&mut self, cx: &mut Context<Self>) {
        self.salvar_ajustes();
        cx.notify();
        if self.demo.is_some() {
            return;
        }
        self.espera_som = Some(cx.spawn(async move |este, cx| {
            cx.background_executor().timer(ESPERA_SOM).await;
            let _ = este.update(cx, |este, cx| este.aplicar_som(cx));
        }));
    }

    fn aplicar_som(&mut self, cx: &mut Context<Self>) {
        // Soltar a barra agenda de novo.
        let igual = self.partida().soa_como(&self.aberto_com) && !self.insistir;
        if igual || self.arrasto.is_some_and(Barra::do_som) {
            return;
        }
        match self.conexao {
            Conexao::Pronto => {}
            Conexao::Ligando => return self.agendar_som(cx),
            // Sem o Soloist aberto, vale quando ele abrir.
            _ => return,
        }
        self.retomar = self.atual.as_ref().filter(|_| self.ativo).map(|m| Retomar {
            uri: m.uri.clone(),
            segundos: self.segundos,
            tocando: self.tocando,
            quando: Instant::now(),
        });
        self.trocando_som = true;
        self.conexao = Conexao::Ligando;
        self.mudar_tocando(false, cx);
        // Fechar o canal encerra o Soloist. O novo só abre depois que o antigo saiu de vez, senão o
        // app encontraria a porta do antigo e continuaria nele.
        self.comandos = None;
        let antiga = self.ligacao.take();
        self.ligacao = Some(cx.spawn(async move |este, cx| {
            if let Some(antiga) = antiga {
                antiga.await;
            }
            let _ = este.update(cx, |este, cx| este.ligar(cx));
        }));
    }

    /// Depois de reaberto, o Soloist lembra da música e da fila, mas espera parado.
    fn retomar_musica(&mut self, cx: &mut Context<Self>) {
        if self.conexao != Conexao::Pronto || self.atual.is_none() {
            return;
        }
        let Some(antes) = self.retomar.take() else { return };
        // Se demorou demais, a música voltando sozinha seria um susto.
        if antes.quando.elapsed() > Duration::from_secs(30) {
            self.trocando_som = false;
            return;
        }
        self.ativar();
        cx.spawn(async move |este, cx| {
            cx.background_executor().timer(ESPERA_ATIVAR).await;
            let _ = este.update(cx, |este, cx| {
                if este.atual.as_ref().is_some_and(|m| m.uri == antes.uri) {
                    let ms = (antes.segundos * 1000.) as u64;
                    este.enviar(json!({ "command": "seek", "position_ms": ms }));
                    este.marcar(antes.segundos);
                }
                if antes.tocando {
                    este.enviar(json!({ "command": "play" }));
                }
                este.trocando_som = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn ver_validade(&mut self, cx: &mut Context<Self>) {
        let Some(pasta) = self.pasta.clone() else { return };
        let conta = cx.background_executor().spawn(async move {
            instalar::limpar_antiga(&pasta);
            instalar::dias_restantes(&pasta)
        });
        cx.spawn(async move |este, cx| {
            let dias = conta.await;
            let _ = este.update(cx, |este, cx| {
                este.dias = dias;
                if let Some(dias) = dias.filter(|d| (0..=instalar::AVISAR_COM).contains(d)) {
                    let quando = match dias {
                        0 => "hoje".to_owned(),
                        1 => "amanhã".to_owned(),
                        n => format!("em {n} dias"),
                    };
                    este.avisar(format!("O Soloist vence {quando}. Atualize nos ajustes, leva alguns segundos."), cx);
                }
            });
        })
        .detach();
    }

    /// Baixa o Soloist do Spotify, na primeira vez ou para trocar a versão, e liga o som de novo.
    pub fn baixar_soloist(&mut self, cx: &mut Context<Self>) {
        let Some(pasta) = self.pasta.clone().filter(|_| self.baixando.is_none()) else { return };
        self.baixando = Some(0);
        self.caixa = None;
        let (envia, mut partes) = mpsc::unbounded();
        let trabalho = cx.background_executor().spawn(async move {
            instalar::baixar(&pasta, |parte| {
                let _ = envia.unbounded_send(parte);
            })
        });
        cx.spawn(async move |este, cx| {
            while let Some(parte) = partes.next().await {
                let _ = este.update(cx, |este, cx| {
                    if este.baixando != Some(parte) {
                        este.baixando = Some(parte);
                        cx.notify();
                    }
                });
            }
            let resultado = trabalho.await;
            let _ = este.update(cx, |este, cx| {
                este.baixando = None;
                match resultado {
                    Ok(()) => {
                        // Soltar a ligação antiga encerra o Soloist antigo antes de abrir o novo.
                        este.comandos = None;
                        este.ligacao = None;
                        este.ligar(cx);
                        let falta_chave = este.conexao == Conexao::SemChave;
                        este.avisar(
                            if falta_chave { "Soloist baixado. Agora falta a chave." } else { "Soloist atualizado." },
                            cx,
                        );
                    }
                    Err(erro) => este.avisar(format!("Não atualizei o Soloist: {erro}."), cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Guarda a chave copiada e a tira da área de transferência.
    pub fn colar_chave(&mut self, cx: &mut Context<Self>) {
        let Some(pasta) = self.pasta.clone() else { return };
        if !pasta.programa().is_file() {
            self.avisar("Baixe o Soloist primeiro, no passo 1.", cx);
            return;
        }
        let copiado = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
        let chave = copiado.trim().to_owned();
        if let Some(problema) = instalar::problema_da_chave(&chave) {
            self.avisar(problema, cx);
            return;
        }
        // O Soloist só lê a chave ao abrir, então o que estiver aberto fecha antes.
        self.comandos = None;
        self.ligacao = None;
        self.trocando_chave = false;
        self.conexao = Conexao::Ligando;
        cx.notify();
        let trabalho = cx.background_executor().spawn(async move { instalar::guardar_chave(&pasta, &chave) });
        cx.spawn(async move |este, cx| {
            let resultado = trabalho.await;
            let _ = este.update(cx, |este, cx| {
                match resultado {
                    Ok(()) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                        este.avisar("Chave guardada.", cx);
                    }
                    Err(erro) => este.avisar(format!("Não guardei a chave: {erro}."), cx),
                }
                este.ligar(cx);
            });
        })
        .detach();
    }

    fn enviar(&self, comando: serde_json::Value) {
        if self.conexao != Conexao::Pronto {
            return;
        }
        let mut comando = comando;
        comando["type"] = "command".into();
        if let Some(canal) = &self.comandos {
            let _ = canal.unbounded_send(comando.to_string());
        }
    }

    fn receber(&mut self, evento: Evento, cx: &mut Context<Self>) {
        let antes = self.atual.as_ref().map(|m| m.uri.clone());
        match evento {
            Evento::Conexao(conexao) => {
                if conexao != Conexao::Pronto {
                    self.tocando = false;
                    self.relogio = None;
                }
                let ficou_pronto = conexao == Conexao::Pronto && self.conexao != Conexao::Pronto;
                self.conexao = conexao;
                let voltando = self.conexao == Conexao::Pronto && self.retomar.is_some();
                if self.conexao != Conexao::Ligando && !voltando {
                    self.trocando_som = false;
                }
                if ficou_pronto {
                    self.enviar(json!({ "command": "get_state" }));
                    self.pedir_fila();
                }
            }
            Evento::SemSaida => {
                self.sem_saida = true;
                self.avisar("A saída de som escolhida não está ligada. Usei a padrão do Windows.", cx);
            }
            Evento::Mensagem(mensagem) => self.aplicar(*mensagem, cx),
        }
        if self.atual.as_ref().map(|m| &m.uri) != antes.as_ref() {
            self.conferir_atual(cx);
        }
        self.atualizar_capas(cx);
        self.conferir_letra(cx);
        self.contar_ao_windows();
        if !self.escondida {
            cx.notify();
        }
    }

    fn aplicar(&mut self, mensagem: Mensagem, cx: &mut Context<Self>) {
        match mensagem {
            Mensagem::AuthState { is_active, .. } | Mensagem::DeviceChanged { is_active } => {
                self.ativo = is_active;
            }
            Mensagem::PlaybackState(e) => {
                self.ativo = e.is_active;
                self.trocar_musica(Musica::do_soloist(e.item));
                self.origem = Origem::do_soloist(&e.context);
                self.qualidade = nome_da_qualidade(&e.audio_quality.tier);
                self.receber_opcoes(e.options);
                self.receber_volume(e.volume);
                self.receber_posicao(e.position);
                self.receber_status(&e.status, cx);
                self.retomar_musica(cx);
            }
            Mensagem::TrackChanged { item } => {
                self.trocar_musica(Musica::do_soloist(item));
                self.marcar(0.);
            }
            Mensagem::PlaybackChanged { status } => self.receber_status(&status, cx),
            Mensagem::VolumeChanged { volume } => self.receber_volume(volume),
            Mensagem::ContextChanged { context } => self.origem = Origem::do_soloist(&context),
            Mensagem::OptionsChanged { options } => self.receber_opcoes(options),
            Mensagem::PositionSync { position } => self.receber_posicao(position),
            Mensagem::QueueChanged { previous, upcoming } => {
                // O aviso automático só traz 10; aí o app pede o resto uma vez.
                if self.pedi_fila {
                    self.pedi_fila = false;
                } else {
                    self.pedir_fila();
                }
                let acabou = !upcoming.iter().any(|q| q.source != "autoplay");
                let ler = |itens: Vec<NaFila>, limite: usize| {
                    itens.into_iter().filter_map(|q| Musica::do_soloist(q.item)).take(limite).collect()
                };
                self.seguintes = ler(upcoming, TAMANHO_FILA);
                self.anteriores = ler(previous, TAMANHO_ANTERIORES);
                self.continuar_lista(acabou, cx);
            }
            Mensagem::Error { message } => {
                self.pedi_fila = false;
                eprintln!("o Soloist recusou um comando: {message}");
            }
            Mensagem::Outra => {}
        }
    }

    /// Recado curto acima do player, que some sozinho.
    pub fn avisar(&mut self, texto: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.aviso = Some(texto.into());
        self.fim_do_aviso = Some(cx.spawn(async move |este, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = este.update(cx, |este, cx| {
                este.aviso = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn aparelho(&self) -> Option<String> {
        self.pasta.as_ref()?.aparelho()
    }

    pub fn ativar(&self) {
        self.enviar(json!({ "command": "activate" }));
    }

    pub fn tocar_uri(&self, uri: &str) {
        if !self.ativo {
            self.ativar();
        }
        self.enviar(json!({ "command": "play", "uri": uri }));
    }

    pub fn por_na_fila(&self, uri: &str) {
        self.enviar(json!({ "command": "add_to_queue", "uri": uri }));
    }

    /// Botão "+" de uma música.
    pub fn enfileirar(&mut self, uri: SharedString, titulo: SharedString, cx: &mut Context<Self>) {
        if self.conexao != Conexao::Pronto || !self.ativo {
            self.avisar("Toque alguma coisa no ByTune antes de montar a fila.", cx);
            return;
        }
        self.por_na_fila(&uri);
        self.avisar(format!("“{titulo}” entrou na fila."), cx);
    }

    fn pedir_fila(&mut self) {
        self.pedi_fila = true;
        self.enviar(json!({ "command": "get_queue", "limit": TAMANHO_FILA }));
    }

    fn trocar_musica(&mut self, nova: Option<Musica>) {
        if nova.as_ref().map(|m| &m.uri) != self.atual.as_ref().map(|m| &m.uri)
            && self.arrasto == Some(Barra::Progresso)
        {
            self.arrasto = None;
        }
        self.atual = nova;
    }

    fn receber_status(&mut self, status: &str, cx: &mut Context<Self>) {
        // "buffering" é só a música carregando; o botão não deve piscar.
        self.mudar_tocando(matches!(status, "playing" | "buffering"), cx);
    }

    fn receber_opcoes(&mut self, opcoes: soloist::Opcoes) {
        self.aleatorio = opcoes.shuffle;
        self.repetir = match opcoes.repeat.as_str() {
            "context" => Repetir::Tudo,
            "track" => Repetir::Uma,
            _ => Repetir::Nao,
        };
    }

    fn receber_volume(&mut self, volume: f32) {
        // Enquanto você arrasta, vale o seu dedo. Volume zero vindo do mudo não apaga o anterior.
        if self.arrasto == Some(Barra::Volume) || (self.mudo && volume == 0.) {
            return;
        }
        self.volume = (volume / 100.).clamp(0., 1.);
        self.mudo = false;
    }

    fn receber_posicao(&mut self, posicao: Posicao) {
        let agora = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |d| d.as_millis() as f64);
        // Um relógio acertado no meio do caminho não pode jogar a barra para longe.
        let atraso = (agora - posicao.timestamp_ms).clamp(0., 5_000.) * posicao.speed;
        self.marcar(((posicao.position_ms + atraso) / 1000.) as f32);
    }

    fn marcar(&mut self, segundos: f32) {
        self.marco = (Instant::now(), segundos);
        if self.arrasto != Some(Barra::Progresso) {
            self.segundos = segundos.clamp(0., self.duracao().max(0.));
        }
    }

    pub fn atualizar_capas(&mut self, cx: &mut Context<Self>) {
        let mut precisa: Vec<SharedString> = Vec::new();
        if let Some(m) = &self.atual {
            precisa.extend(m.capa_pequena.clone());
            precisa.extend(m.capa_grande.clone());
        }
        if self.escondida {
            for imagem in self.capas.manter(precisa) {
                cx.drop_image(imagem, None);
            }
            self.baixar_capas(cx);
            return;
        }
        // A próxima já vem grande, para a troca de música não piscar.
        precisa.extend(self.seguintes.first().and_then(|m| m.capa_grande.clone()));
        let b = &self.biblioteca;
        let colecoes = if self.ver_albuns { &b.albuns } else { &b.playlists };
        let menu = colecoes.iter().skip(b.visiveis_menu.start).take(b.visiveis_menu.len());
        precisa.extend(menu.filter_map(|c| c.capa_pequena.clone()));
        if self.pagina == Pagina::Inicio {
            precisa.extend(b.playlists.iter().take(PLAYLISTS_NO_INICIO).filter_map(|c| c.capa_pequena.clone()));
            precisa.extend(b.albuns.iter().take(ALBUNS_NO_INICIO).filter_map(|c| c.capa_media.clone()));
        }
        precisa.extend(b.colecao(&self.pagina).and_then(|c| c.capa_media.clone()));
        let aba = b.aba(&self.pagina);
        if let Some(grade) = b.grades.get(&(self.pagina.clone(), aba)) {
            precisa.extend(grade.itens.iter().filter_map(|c| c.capa_media.clone()));
        } else if let Some(lista) = b.listas.get(&self.pagina) {
            let linhas = lista.itens.iter().skip(b.visiveis.start).take(b.visiveis.len());
            precisa.extend(linhas.flatten().filter_map(|m| m.capa_pequena.clone()));
        }
        if self.caixa == Some(Caixa::Playlists) {
            let minhas = b.minhas_playlists().skip(b.visiveis_escolha.start).take(b.visiveis_escolha.len());
            precisa.extend(minhas.filter_map(|c| c.capa_pequena.clone()));
        }
        let listas = self.seguintes.iter().chain(&self.anteriores);
        precisa.extend(listas.filter_map(|m| m.capa_pequena.clone()));
        for imagem in self.capas.manter(precisa) {
            cx.drop_image(imagem, None);
        }
        self.baixar_capas(cx);
    }

    fn baixar_capas(&mut self, cx: &mut Context<Self>) {
        while let Some(url) = self.capas.proxima() {
            let endereco = url.clone();
            let download = cx.background_executor().spawn(async move { capas::baixar(&endereco) });
            cx.spawn(async move |este, cx| {
                let capa = download.await;
                let _ = este.update(cx, |este, cx| {
                    este.capas.chegou(url, capa);
                    este.baixar_capas(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    // ---- Leitura ----

    /// A música aparece com o som pronto e também na pausa curta de trocar o equalizador.
    pub fn mostra_musica(&self) -> bool {
        self.conexao == Conexao::Pronto || (self.trocando_som && self.conexao == Conexao::Ligando)
    }

    pub fn duracao(&self) -> f32 {
        self.atual.as_ref().map_or(0., |m| m.segundos)
    }

    /// Cor da capa que está tocando; branco quando não há capa.
    pub fn destaque(&self) -> Hsla {
        self.cor_da_capa(self.atual.as_ref().and_then(|m| m.capa_pequena.as_ref()))
    }

    pub fn cor_da_capa(&self, url: Option<&SharedString>) -> Hsla {
        let neutra = hsla(0., 0., 0.92, 1.);
        let Some(url) = url else { return neutra };
        if let Some(n) = album_demo(url) {
            return rgb(dados::ALBUNS[n].cor).into();
        }
        self.capas.pegar(url).map_or(neutra, |c| c.cor)
    }

    // ---- Navegação ----

    /// Abre a caixa, ou fecha se for a que já está aberta.
    pub fn alternar_caixa(&mut self, caixa: Caixa, cx: &mut Context<Self>) {
        self.caixa = (self.caixa != Some(caixa)).then_some(caixa);
        if self.caixa == Some(Caixa::Som) {
            self.ler_saidas(cx);
        }
        cx.notify();
    }

    pub fn fechar_caixa(&mut self, cx: &mut Context<Self>) {
        self.caixa = None;
        cx.notify();
    }

    pub fn ir(&mut self, pagina: Pagina, cx: &mut Context<Self>) {
        if self.pagina == pagina {
            return;
        }
        self.historico.push(self.pagina.clone());
        self.mostrar(pagina, cx);
    }

    pub fn voltar(&mut self, cx: &mut Context<Self>) {
        if let Some(anterior) = self.historico.pop() {
            self.mostrar(anterior, cx);
        }
    }

    pub fn mostrar(&mut self, pagina: Pagina, cx: &mut Context<Self>) {
        self.pagina = pagina;
        self.trocas += 1;
        self.lista = UniformListScrollHandle::new();
        self.rolagem = ScrollHandle::new();
        self.abriu_pagina();
        self.garantir_lista(cx);
        self.atualizar_capas(cx);
        self.conferir_letra(cx);
        cx.notify();
    }

    // ---- Botões ----

    pub fn tocar(&mut self, tocar: bool, cx: &mut Context<Self>) {
        if self.demo.is_none() {
            if self.conexao != Conexao::Pronto {
                return;
            }
            if tocar && !self.ativo {
                self.enviar(json!({ "command": "activate" }));
            }
            self.enviar(json!({ "command": if tocar { "play" } else { "pause" } }));
            // Sem música carregada, espera o Soloist dizer se começou mesmo.
            if self.atual.is_none() {
                return;
            }
        }
        self.mudar_tocando(tocar, cx);
        self.contar_ao_windows();
    }

    /// O relógio só existe enquanto toca, para a janela parada não ser redesenhada à toa.
    fn mudar_tocando(&mut self, tocando: bool, cx: &mut Context<Self>) {
        if self.tocando != tocando {
            self.marco = (Instant::now(), self.segundos);
        }
        self.tocando = tocando;
        if !tocando {
            self.relogio = None;
        } else if self.relogio.is_none() {
            self.relogio = Some(cx.spawn(async move |este, cx| {
                let mut passo = PASSO;
                loop {
                    cx.background_executor().timer(passo).await;
                    let andou = este.update(cx, |este, cx| {
                        este.avancar(cx);
                        este.falta_para_a_linha()
                    });
                    let Ok(falta) = andou else { break };
                    // Com a letra aberta, acorda bem na hora da próxima linha.
                    passo = falta.map_or(PASSO, |f| f.clamp(Duration::from_millis(15), PASSO));
                }
            }));
        }
        cx.notify();
    }

    fn avancar(&mut self, cx: &mut Context<Self>) {
        if self.arrasto == Some(Barra::Progresso) {
            return;
        }
        let agora = self.marco.1 + self.marco.0.elapsed().as_secs_f32();
        self.segundos = agora.min(self.duracao());
        self.conferir_dormir(agora, cx);
        if self.demo.is_some() && agora >= self.duracao() {
            self.fim_da_faixa_demo();
        }
        if self.escondida {
            return;
        }
        self.conferir_letra(cx);
        cx.notify();
    }

    pub fn proxima(&mut self, cx: &mut Context<Self>) {
        if self.demo.is_some() {
            self.andar_demo();
        } else {
            self.enviar(json!({ "command": "skip_next" }));
        }
        cx.notify();
    }

    pub fn anterior(&mut self, cx: &mut Context<Self>) {
        if let Some(demo) = &mut self.demo {
            if self.segundos <= 3. {
                demo.posicao = demo.posicao.checked_sub(1).unwrap_or(demo.fila.len() - 1);
            }
            self.marcar(0.);
            self.espelhar_demo();
        } else {
            self.enviar(json!({ "command": "skip_prev" }));
        }
        cx.notify();
    }

    /// Vai para uma música da fila. O Soloist não tem "pular para", então avança uma a uma.
    pub fn pular_para(&mut self, indice: usize, cx: &mut Context<Self>) {
        if let Some(demo) = &self.demo {
            let posicao = demo.posicao + 1 + indice;
            self.tocar_posicao(posicao, cx);
            return;
        }
        for _ in 0..=indice {
            self.enviar(json!({ "command": "skip_next" }));
        }
    }

    pub fn alternar_aleatorio(&mut self, cx: &mut Context<Self>) {
        self.aleatorio = !self.aleatorio;
        self.enviar(json!({ "command": "set_shuffle", "enabled": self.aleatorio }));
        cx.notify();
    }

    pub fn alternar_repetir(&mut self, cx: &mut Context<Self>) {
        self.repetir = match self.repetir {
            Repetir::Nao => Repetir::Tudo,
            Repetir::Tudo => Repetir::Uma,
            Repetir::Uma => Repetir::Nao,
        };
        let (uma, tudo) = (self.repetir == Repetir::Uma, self.repetir == Repetir::Tudo);
        self.enviar(json!({ "command": "set_repeat_track", "enabled": uma }));
        self.enviar(json!({ "command": "set_repeat_context", "enabled": tudo }));
        cx.notify();
    }

    pub fn mover_barra(&mut self, barra: Barra, ponto: Point<Pixels>, cx: &mut Context<Self>) {
        let area = match barra {
            Barra::Progresso => self.area_progresso.get(),
            Barra::Volume => self.area_volume.get(),
            Barra::Grave => self.area_grave.get(),
            Barra::Faixa(n) => self.areas_faixas[n].get(),
        };
        if area.size.width <= px(0.) || (barra == Barra::Progresso && self.atual.is_none()) {
            return;
        }
        let parte = ((ponto.x - area.origin.x) / area.size.width).clamp(0., 1.);
        // As faixas ficam em pé: em cima é mais.
        let altura = 1. - ((ponto.y - area.origin.y) / area.size.height.max(px(1.))).clamp(0., 1.);
        self.arrasto = Some(barra);
        match barra {
            Barra::Grave => self.som.por_grave(parte * LIMITE),
            Barra::Faixa(n) => self.som.por_faixa(n, (altura * 2. - 1.) * LIMITE),
            Barra::Progresso => self.segundos = parte * self.duracao(),
            Barra::Volume => {
                self.volume = parte;
                self.mudo = false;
                // Ouve a mudança enquanto arrasta, sem inundar o Soloist.
                if self.ultimo_volume.elapsed() > Duration::from_millis(80) {
                    self.enviar_volume();
                }
            }
        }
        cx.notify();
    }

    pub fn ir_para_segundo(&mut self, segundos: f32, cx: &mut Context<Self>) {
        self.marcar(segundos);
        self.enviar(json!({ "command": "seek", "position_ms": (segundos * 1000.) as u64 }));
        self.conferir_letra(cx);
        cx.notify();
    }

    pub fn soltar_barra(&mut self, cx: &mut Context<Self>) {
        match self.arrasto.take() {
            Some(Barra::Progresso) => {
                self.ir_para_segundo(self.segundos, cx);
            }
            Some(Barra::Volume) => self.enviar_volume(),
            Some(Barra::Grave | Barra::Faixa(_)) => self.agendar_som(cx),
            None => return,
        }
        cx.notify();
    }

    fn enviar_volume(&mut self) {
        self.ultimo_volume = Instant::now();
        let volume = if self.mudo { 0 } else { (self.volume * 100.).round() as u8 };
        self.enviar(json!({ "command": "set_volume", "volume": volume }));
    }

    pub fn mudar_volume(&mut self, quanto: f32, cx: &mut Context<Self>) {
        self.volume = (self.volume + quanto).clamp(0., 1.);
        self.mudo = false;
        self.enviar_volume();
        cx.notify();
    }

    pub fn alternar_mudo(&mut self, cx: &mut Context<Self>) {
        self.mudo = !self.mudo;
        self.enviar_volume();
        cx.notify();
    }

    pub fn mudar_vidro(&mut self, vidro: Vidro, window: &mut Window, cx: &mut Context<Self>) {
        self.vidro = vidro;
        // Mica e desfoque usam caminhos diferentes no Windows; zerar antes evita sobrar um no outro.
        window.set_background_appearance(WindowBackgroundAppearance::Opaque);
        window.set_background_appearance(vidro.fundo());
        self.salvar_ajustes();
        cx.notify();
    }

    pub fn alternar_mini(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mini = !self.mini;
        self.caixa = None;
        if self.mini {
            self.tamanho_normal = window.viewport_size();
            window.resize(size(px(380.), px(132.)));
        } else {
            window.resize(self.tamanho_normal);
        }
        self.conferir_letra(cx);
        cx.notify();
    }

    // ---- Demonstração ----

    pub fn tocar_fila_demo(&mut self, fila: Vec<Musica>, posicao: usize, cx: &mut Context<Self>) {
        let Some(demo) = &mut self.demo else { return };
        if posicao >= fila.len() {
            return;
        }
        demo.fila = fila;
        self.tocar_posicao(posicao, cx);
    }

    fn tocar_posicao(&mut self, posicao: usize, cx: &mut Context<Self>) {
        let Some(demo) = &mut self.demo else { return };
        demo.posicao = posicao.min(demo.fila.len().saturating_sub(1));
        self.espelhar_demo();
        self.marcar(0.);
        self.mudar_tocando(true, cx);
    }

    fn espelhar_demo(&mut self) {
        let Some(demo) = &self.demo else { return };
        let (antes, resto) = demo.fila.split_at(demo.posicao);
        self.atual = resto.first().cloned();
        self.seguintes = resto.iter().skip(1).take(TAMANHO_FILA).cloned().collect();
        self.anteriores =
            antes.iter().rev().take(TAMANHO_ANTERIORES).cloned().collect();
    }

    fn andar_demo(&mut self) {
        let Some(demo) = &mut self.demo else { return };
        let total = demo.fila.len();
        demo.posicao = if self.aleatorio && total > 1 {
            demo.sorteio ^= demo.sorteio << 13;
            demo.sorteio ^= demo.sorteio >> 17;
            demo.sorteio ^= demo.sorteio << 5;
            (demo.posicao + 1 + demo.sorteio as usize % (total - 1)) % total
        } else {
            (demo.posicao + 1) % total
        };
        self.espelhar_demo();
        self.marcar(0.);
    }

    fn fim_da_faixa_demo(&mut self) {
        let Some(demo) = &self.demo else { return };
        let acabou = !self.aleatorio
            && self.repetir == Repetir::Nao
            && demo.posicao + 1 == demo.fila.len();
        if self.repetir == Repetir::Uma {
            self.marcar(0.);
            return;
        }
        self.andar_demo();
        if acabou {
            self.tocando = false;
            self.relogio = None;
        }
    }
}

/// "demo:3" é a capa do álbum 3 da demonstração.
pub fn album_demo(url: &str) -> Option<usize> {
    url.strip_prefix("demo:")?.parse().ok()
}
