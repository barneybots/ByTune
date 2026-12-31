//! Tudo o que aparece na janela.
//!
//! Regra das capas: nunca cortar, desfocar nem pôr nada por cima.
//! A cor da capa pode tingir o vidro.

use std::{ops::Range, time::Duration};

use gpui::{
    Animation, AnimationExt, AnyElement, Background, Context, CursorStyle, Div, ElementInputHandler, FontWeight,
    Hsla, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Render, SharedString,
    Stateful, Svg, Window, WindowControlArea, canvas, div, ease_out_quint, hsla, img, linear_color_stop,
    linear_gradient, prelude::*, px, rgb, svg, uniform_list, UniformListScrollHandle, ClipboardItem,
};

use crate::{
    biblioteca::{Aba, Acesso, Colecao, PAINEL, RETORNO},
    caixas::{dica, quadro},
    dados::{milhar, tempo},
    estado::{
        ALBUNS_NO_INICIO, Barra, ByTune, Caixa, PLAYLISTS_NO_INICIO, Pagina, Repetir, Vidro, album_demo,
    },
    instalar::{PAGINA_DA_CHAVE, PAGINA_DO_SOLOIST},
    musica::Musica,
    soloist::Conexao,
    som::{FAIXAS, LIMITE, PRONTOS, Som},
};

pub const TITULO: &str = "Space Grotesk";
const TEXTO: &str = "Segoe UI Variable Text";

pub fn branco(alfa: f32) -> Hsla {
    hsla(0., 0., 1., alfa)
}

pub fn preto(alfa: f32) -> Hsla {
    hsla(250. / 360., 0.18, 0.055, alfa)
}

fn cor(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub fn icone(nome: &str, tamanho: f32, tinta: Hsla) -> Svg {
    svg()
        .path(SharedString::from(format!("icones/{nome}.svg")))
        .size(px(tamanho))
        .flex_none()
        .text_color(tinta)
}

/// Altura do logo do Spotify. As regras deles pedem 70 px de largura no logo inteiro, 21 px no ícone,
/// metade da altura livre em volta e nenhuma mudança de cor, nem com o mouse em cima.
const ALTURA_LOGO: f32 = 24.;

/// Abaixo disso a lateral some.
const LARGURA_LATERAL: f32 = 780.;

/// Abaixo disso a fila some.
const LARGURA_FILA: f32 = 1080.;

/// Painel de vidro: preto translúcido, fio claro na borda e um reflexo leve no topo.
fn painel(escuro: f32) -> Div {
    div()
        .rounded(px(18.))
        .border_1()
        .border_color(branco(0.09))
        .bg(vidro(escuro))
        .overflow_hidden()
}

fn vidro(escuro: f32) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(preto((escuro + 0.02).min(1.)).blend(branco(0.045)), 0.),
        linear_color_stop(preto((escuro + 0.08).min(1.)), 1.),
    )
}

fn botao(id: &'static str, nome: &str, tamanho: f32, tinta: Hsla) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(tamanho + 16.))
        .rounded_full()
        .cursor_pointer()
        .hover(|s| s.bg(branco(0.1)))
        .active(|s| s.bg(branco(0.16)))
        .child(icone(nome, tamanho, tinta))
}

/// Botão de ligar e desligar. O fundo aceso garante a leitura mesmo quando a capa não tem cor.
fn chave(id: &'static str, nome: &str, tamanho: f32, tinta: Hsla, ligado: bool) -> Stateful<Div> {
    botao(id, nome, tamanho, tinta).when(ligado, |d| d.bg(branco(0.12)))
}

fn botao_tocar(id: impl Into<gpui::ElementId>, tocando: bool, tamanho: f32) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(tamanho))
        .rounded_full()
        .bg(branco(0.96))
        .cursor_pointer()
        .hover(|s| s.bg(branco(1.)))
        .active(|s| s.bg(branco(0.8)))
        .child(icone(
            if tocando { "pausar" } else { "tocar" },
            tamanho * 0.42,
            preto(1.),
        ))
}

/// Pílula de escolher uma aba.
pub fn pilula(id: &'static str, rotulo: &'static str, acesa: bool) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(12.))
        .h(px(26.))
        .flex()
        .flex_none()
        .items_center()
        .rounded_full()
        .cursor_pointer()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .bg(branco(if acesa { 0.94 } else { 0.08 }))
        .text_color(if acesa { preto(1.) } else { branco(0.72) })
        .when(!acesa, |d| d.hover(|s| s.bg(branco(0.14))))
        .child(rotulo)
}

pub fn titulo(texto: impl Into<SharedString>, tamanho: f32) -> Div {
    div()
        .font_family(TITULO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(tamanho))
        .line_height(px(tamanho * 1.15))
        .text_color(branco(0.96))
        .child(texto.into())
}

/// Duas linhas (nome e detalhe) que cortam com reticências em vez de empurrar o resto.
pub fn duas_linhas(a: impl Into<SharedString>, b: impl Into<SharedString>, tinta: Hsla) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(1.))
        .child(
            div()
                .truncate()
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tinta)
                .child(a.into()),
        )
        .child(
            div()
                .truncate()
                .text_size(px(12.))
                .text_color(branco(0.55))
                .child(b.into()),
        )
}

impl ByTune {
    /// Capa de verdade ou, enquanto ela não chega, um quadro vazio do mesmo tamanho.
    fn capa(&self, musica: Option<&Musica>, lado: f32) -> AnyElement {
        self.capa_de(
            musica.and_then(|m| if lado <= 80. { m.capa_pequena.as_ref() } else { m.capa_grande.as_ref() }),
            lado,
        )
    }

    pub fn capa_de(&self, url: Option<&SharedString>, lado: f32) -> AnyElement {
        if let Some(album) = url.and_then(|u| album_demo(u)) {
            return self.capa_album(album, lado).into_any_element();
        }
        let raio = px(if lado < 100. { 4. } else { 8. });
        match url.and_then(|u| self.capas.pegar(u)) {
            Some(capa) => img(capa.imagem.clone())
                .size(px(lado))
                .flex_none()
                .rounded(raio)
                .into_any_element(),
            None => div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(lado))
                .rounded(raio)
                .bg(branco(0.07))
                .child(icone("marca", lado * 0.36, branco(0.25)))
                .into_any_element(),
        }
    }

    fn capa_album(&self, album: usize, lado: f32) -> impl IntoElement {
        let capas = if lado <= 80. { &self.miniaturas_demo } else { &self.capas_demo };
        img(capas[album].clone())
            .size(px(lado))
            .flex_none()
            .rounded(px(if lado < 100. { 4. } else { 8. }))
    }

    fn barra_titulo(&self, largura: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let controle = |id: &'static str, nome: &str, area: WindowControlArea, fechar: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .w(px(44.))
                .h_full()
                .occlude()
                .window_control_area(area)
                .hover(move |s| s.bg(if fechar { cor(0xd8344a) } else { branco(0.1) }))
                .child(icone(nome, 14., branco(0.8)))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(46.))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .gap(px(9.))
                    .pl(px(20.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(icone("marca", 19., self.destaque()))
                    .child(titulo("ByTune", 15.))
                    .when(!self.historico.is_empty(), |d| {
                        d.child(
                            div().occlude().ml(px(8.)).child(
                                botao("voltar", "voltar", 16., branco(0.8))
                                    .on_click(cx.listener(|este, _, _, cx| este.voltar(cx))),
                            ),
                        )
                    }),
            )
            .child(self.campo_busca((largura * 0.32).clamp(180., 400.), cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .h_full()
                    .justify_end()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    // Sem a lateral, que tem o logo inteiro, o crédito vem para cá.
                    .when(largura < LARGURA_LATERAL, |d| {
                        d.children(self.credito_spotify(false).map(|logo| div().flex_none().mx(px(12.)).child(logo)))
                    })
                    .child(
                        botao("ajustes", "ajustes", 16., branco(0.75)).mr(px(6.)).on_click(
                            cx.listener(|este, _, _, cx| este.alternar_caixa(Caixa::Ajustes, cx)),
                        ),
                    )
                    .child(controle("minimizar", "minimizar", WindowControlArea::Min, false))
                    .child(controle("maximizar", "maximizar", WindowControlArea::Max, false))
                    .child(controle("fechar", "fechar", WindowControlArea::Close, true)),
            )
    }

    fn campo_busca(&self, largura: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let vazio = self.busca.is_empty();
        let este = cx.entity();
        let foco = self.foco_busca.clone();
        div()
            .id("busca")
            .track_focus(&self.foco_busca)
            .relative()
            .flex()
            .items_center()
            .gap(px(9.))
            .w(px(largura))
            .h(px(32.))
            .px(px(12.))
            .rounded_full()
            .border_1()
            .border_color(branco(0.09))
            .bg(preto(self.escuro * 0.8))
            .cursor(CursorStyle::IBeam)
            .hover(|s| s.border_color(branco(0.18)))
            .focus(|s| s.border_color(branco(0.34)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|este, _, window, cx| {
                    window.focus(&este.foco_busca, cx);
                    este.ir(Pagina::Busca, cx);
                    cx.stop_propagation();
                }),
            )
            .on_key_down(cx.listener(|este, tecla: &KeyDownEvent, window, cx| {
                match tecla.keystroke.key.as_str() {
                    "backspace" => este.apagar_letra(tecla.keystroke.modifiers.control, cx),
                    "escape" => {
                        este.apagar_letra(true, cx);
                        window.focus(&este.foco, cx);
                    }
                    "enter" => este.buscar_agora(cx),
                    "v" if tecla.keystroke.modifiers.control => este.colar_busca(cx),
                    _ => {}
                }
            }))
            .child(icone("buscar", 14., branco(0.55)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(branco(if vazio { 0.5 } else { 0.95 }))
                    .child(if vazio {
                        SharedString::from("Buscar música, artista ou álbum")
                    } else {
                        SharedString::from(format!("{}|", self.busca))
                    }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |area, _, window, cx| {
                        window.handle_input(&foco, ElementInputHandler::new(area, este), cx);
                    },
                )
                .absolute()
                .size_full(),
            )
    }

    fn item_menu(
        &self,
        id: &'static str,
        nome: &'static str,
        rotulo: &'static str,
        pagina: Pagina,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let aberto = self.pagina == pagina;
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(38.))
            .px(px(12.))
            .rounded(px(11.))
            .cursor_pointer()
            .text_size(px(13.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(branco(if aberto { 0.96 } else { 0.66 }))
            .when(aberto, |d| d.bg(branco(0.1)))
            .hover(|s| s.bg(branco(0.08)))
            .child(icone(nome, 17., branco(if aberto { 0.96 } else { 0.66 })))
            .child(rotulo)
            .on_click(cx.listener(move |este, _, _, cx| este.ir(pagina.clone(), cx)))
    }

    fn lateral(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let aba = |id: &'static str, rotulo: &'static str, albuns: bool, cx: &mut Context<Self>| {
            pilula(id, rotulo, self.ver_albuns == albuns)
                .on_click(cx.listener(move |este, _, _, cx| {
                    este.ver_albuns = albuns;
                    este.lista_menu = UniformListScrollHandle::new();
                    este.biblioteca.visiveis_menu = 0..20;
                    este.atualizar_capas(cx);
                    cx.notify();
                }))
        };
        let quantas =
            if self.ver_albuns { self.biblioteca.albuns.len() } else { self.biblioteca.playlists.len() };
        let vazia = match (&self.biblioteca.acesso, self.ver_albuns) {
            (Acesso::Pronto, _) if self.biblioteca.carregando => "Carregando…",
            (Acesso::Pronto, true) => "Nenhum álbum salvo.",
            (Acesso::Pronto, false) => "Nenhuma playlist.",
            _ => "Conecte a biblioteca no Início para ver suas playlists e álbuns.",
        };
        painel(self.escuro)
            .flex()
            .flex_col()
            .flex_none()
            .w(px(252.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .p(px(10.))
                    .child(self.item_menu("m-inicio", "inicio", "Início", Pagina::Inicio, cx))
                    .child(self.item_menu("m-busca", "buscar", "Buscar", Pagina::Busca, cx))
                    .child(self.item_menu("m-curtidas", "coracao", "Curtidas", Pagina::Curtidas, cx)),
            )
            .child(div().h(px(1.)).mx(px(16.)).bg(branco(0.08)))
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .px(px(16.))
                    .pt(px(14.))
                    .pb(px(8.))
                    .child(aba("a-playlists", "Playlists", false, cx))
                    .child(aba("a-albuns", "Álbuns", true, cx)),
            )
            .when(quantas == 0, |d| {
                d.child(
                    div()
                        .px(px(18.))
                        .pt(px(4.))
                        .text_size(px(12.5))
                        .text_color(branco(0.55))
                        .child(vazia),
                )
            })
            .child(
                uniform_list(
                    "biblioteca",
                    quantas,
                    cx.processor(|este, visiveis: Range<usize>, _, cx| {
                        este.ver_linhas(visiveis.clone(), true, cx);
                        visiveis.filter_map(|n| este.item_biblioteca(n, cx)).collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.lista_menu)
                .flex_1()
                .min_h_0()
                .px(px(10.))
                .pb(px(10.)),
            )
            .children(self.credito_spotify(true).map(|logo| {
                div()
                    .flex()
                    .flex_none()
                    .px(px(18.))
                    .py(px(14.))
                    .border_t_1()
                    .border_color(branco(0.08))
                    .child(logo)
            }))
    }

    fn item_biblioteca(&self, n: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (c, pagina) = if self.ver_albuns {
            let c = self.biblioteca.albuns.get(n)?;
            (c, Pagina::Album(c.uri.clone()))
        } else {
            let c = self.biblioteca.playlists.get(n)?;
            (c, Pagina::Playlist(c.uri.clone()))
        };
        let tinta = if self.pagina_tocando(&pagina) { self.destaque() } else { branco(0.92) };
        let item = div()
            .id(("item", n))
            .w_full()
            .flex()
            .items_center()
            .gap(px(11.))
            .p(px(6.))
            .rounded(px(11.))
            .cursor_pointer()
            .when(self.pagina == pagina, |d| d.bg(branco(0.1)))
            .hover(|s| s.bg(branco(0.08)))
            .child(self.capa_de(c.capa_pequena.as_ref(), 42.))
            .child(duas_linhas(c.nome.clone(), c.descricao.clone(), tinta))
            .on_click(cx.listener(move |este, _, _, cx| este.ir(pagina.clone(), cx)));
        Some(item.into_any_element())
    }

    fn nome_e_artista(&self) -> (SharedString, SharedString) {
        match &self.atual {
            Some(m) => (m.titulo.clone(), m.artista.clone()),
            None => ("Nada tocando".into(), "ByTune".into()),
        }
    }

    /// Crédito obrigatório: o que aparece aqui vem do Spotify. Clicar abre a música de agora lá.
    fn credito_spotify(&self, inteiro: bool) -> Option<AnyElement> {
        if self.demo.is_some() {
            return None;
        }
        let (arquivo, proporcao) =
            if inteiro { ("spotify/logo.svg", 823.46 / 225.25) } else { ("spotify/icone.svg", 236.05 / 225.25) };
        let link = self.atual.as_ref().and_then(|m| m.link());
        let logo = div()
            .id("spotify")
            .flex_none()
            .occlude()
            .cursor_pointer()
            .child(
                svg()
                    .path(arquivo)
                    .w(px(ALTURA_LOGO * proporcao))
                    .h(px(ALTURA_LOGO))
                    .flex_none()
                    .text_color(branco(1.)),
            )
            .on_click(move |_, _, cx| cx.open_url(link.as_deref().unwrap_or("https://open.spotify.com")));
        Some(logo.into_any_element())
    }

    /// O botão principal de um recado.
    pub fn botao_forte(&self, id: &'static str, texto: &'static str) -> Stateful<Div> {
        botao_base(id, texto).bg(branco(0.94)).text_color(preto(1.)).hover(|s| s.bg(branco(1.)))
    }

    /// Linha de artista e álbum; clicar abre a página do artista.
    fn linha_artista(&self, id: &'static str, m: &Musica, texto: SharedString, cx: &mut Context<Self>) -> AnyElement {
        let linha = div().id(id).max_w_full().truncate().child(texto);
        let Some((uri, nome)) = m.autor.clone().filter(|_| self.biblioteca.acesso == Acesso::Pronto) else {
            return linha.into_any_element();
        };
        linha
            .cursor_pointer()
            .hover(|s| s.text_color(branco(1.)))
            .on_click(cx.listener(move |este, _, _, cx| este.abrir_artista(uri.clone(), nome.clone(), cx)))
            .into_any_element()
    }

    pub fn botao_texto(&self, id: &'static str, texto: &'static str) -> Stateful<Div> {
        botao_base(id, texto).hover(|s| s.bg(branco(0.1)))
    }

    /// A música de agora em tamanho grande, ou o que falta para o som funcionar.
    fn agora(&self, cx: &mut Context<Self>) -> AnyElement {
        let parear = "Abra o Spotify neste PC ou no celular (na mesma rede), toque uma música e escolha “ByTune” na lista de aparelhos.";
        if let Some(parte) = self.baixando {
            return self
                .recado("Baixando o Soloist…", format!("{parte}% de uns 10 MB, direto do Spotify.").into(), None)
                .into_any_element();
        }
        let baixar = |id: &'static str, nome: &'static str| {
            self.botao_forte(id, nome).on_click(cx.listener(|este, _, _, cx| este.baixar_soloist(cx)))
        };
        // Os mesmos três passos aparecem desde o começo; o da vez fica em destaque.
        let passos = |baixado: bool| {
            let passo = |forte: bool, id: &'static str, nome: &'static str| {
                if forte { self.botao_forte(id, nome) } else { self.botao_texto(id, nome) }
            };
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .child(if baixado {
                    div()
                        .px(px(8.))
                        .text_size(px(13.))
                        .text_color(branco(0.45))
                        .child("1. Soloist baixado")
                        .into_any_element()
                } else {
                    baixar("s-baixar", "1. Baixar o Soloist").into_any_element()
                })
                .child(
                    self.botao_texto("s-pagina", "2. Gerar a chave no Spotify")
                        .on_click(|_, _, cx| cx.open_url(PAGINA_DA_CHAVE)),
                )
                .child(
                    passo(baixado, "s-colar", "3. Colar a chave")
                        .on_click(cx.listener(|este, _, _, cx| este.colar_chave(cx))),
                )
        };
        if self.trocando_chave {
            let botoes = passos(true).child(self.botao_texto("s-desistir", "Cancelar").on_click(cx.listener(
                |este, _, _, cx| {
                    este.trocando_chave = false;
                    cx.notify();
                },
            )));
            return self
                .recado(
                    "Trocar a chave do Soloist",
                    "Gere outra chave na página do Spotify, copie e clique em Colar. A de agora só sai quando a \
                     nova entrar."
                        .into(),
                    Some(botoes.into_any_element()),
                )
                .into_any_element();
        }
        match (&self.conexao, &self.atual) {
            (Conexao::SemPrograma, _) => {
                let botoes = passos(false).child(
                    self.botao_texto("s-sobre", "O que é?").on_click(|_, _, cx| cx.open_url(PAGINA_DO_SOLOIST)),
                );
                self.recado(
                    "Vamos ligar o som",
                    "Quem toca a música é o Soloist, um programa do próprio Spotify, de uns 10 MB. Ele pede uma \
                     chave sua, que você gera e cola aqui. Ao baixar, valem os termos de uso do Spotify."
                        .into(),
                    Some(botoes.into_any_element()),
                )
                .into_any_element()
            }
            (Conexao::Vencido, _) => self
                .recado(
                    "Hora de atualizar o som",
                    "Cada versão do Soloist dura 90 dias, e esta venceu. A nova vem direto do Spotify.".into(),
                    Some(baixar("s-atualizar", "Atualizar agora").into_any_element()),
                )
                .into_any_element(),
            (Conexao::SemChave, _) => self
                .recado(
                    "Falta a sua chave",
                    "Gere a chave na página do Spotify e copie. Depois volte e clique em Colar: não precisa digitar \
                     nada. Ela é só sua e fica só neste PC."
                        .into(),
                    Some(passos(true).into_any_element()),
                )
                .into_any_element(),
            (Conexao::ChaveRecusada, _) => self
                .recado("O Spotify recusou a chave", "Gere outra na página do Soloist e cole aqui.".into(), Some(passos(true).into_any_element()))
                .into_any_element(),
            (Conexao::Ligando, Some(m)) if self.mostra_musica() => self.tocando_agora(m, cx).into_any_element(),
            (Conexao::Ligando, _) => {
                self.recado("Ligando o som…", "Leva alguns segundos.".into(), None).into_any_element()
            }
            (Conexao::SemConta, _) => {
                let trocar = self.botao_texto("s-trocar", "Trocar a chave").on_click(cx.listener(|este, _, _, cx| {
                    este.trocando_chave = true;
                    cx.notify();
                }));
                self.recado("Falta conectar a sua conta", parear.into(), Some(trocar.into_any_element()))
                    .into_any_element()
            }
            (Conexao::Erro(motivo), _) => {
                let tentar = self
                    .botao_texto("v-tentar", "Tentar de novo")
                    .on_click(cx.listener(|este, _, _, cx| este.ligar(cx)));
                self.recado("O som não ligou", motivo.clone().into(), Some(tentar.into_any_element())).into_any_element()
            }
            (Conexao::Pronto, None) => {
                self.recado("Nada tocando", parear.into(), None).into_any_element()
            }
            (Conexao::Pronto, Some(m)) => self.tocando_agora(m, cx).into_any_element(),
        }
    }

    fn recado(
        &self,
        nome: &'static str,
        texto: SharedString,
        acao: Option<AnyElement>,
    ) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .p(px(26.))
            .child(icone("marca", 34., branco(0.35)))
            .child(titulo(nome, 26.).text_center())
            .child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text_size(px(14.))
                    .text_color(branco(0.65))
                    .child(texto),
            )
            .children(acao)
    }

    fn situacao(&self) -> &'static str {
        if self.trocando_som {
            return "Trocando o som…";
        }
        match (self.ativo, self.tocando) {
            (false, true) => "Tocando em outro aparelho",
            (false, false) => "De onde você parou",
            (true, true) => "Tocando agora",
            (true, false) => "Pausada",
        }
    }

    fn tocando_agora(&self, m: &Musica, cx: &mut Context<Self>) -> impl IntoElement {
        let tinta = self.destaque();
        let detalhe = if m.album.is_empty() || m.album == m.titulo {
            m.artista.clone()
        } else {
            format!("{} · {}", m.artista, m.album).into()
        };
        let extras: Vec<String> = self
            .origem
            .iter()
            .map(|o| format!("{} {}", o.tipo, o.nome))
            .chain(self.qualidade.map(str::to_owned))
            .collect();
        let link = m.link();
        div()
            .id("agora")
            .track_scroll(&self.rolagem)
            .size_full()
            .overflow_y_scroll()
            .rounded_t(px(17.))
            .bg(linear_gradient(
                180.,
                linear_color_stop(tinta.opacity(0.24), 0.),
                linear_color_stop(tinta.opacity(0.), 0.85),
            ))
            .child(
                div()
                    .min_h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .px(px(26.))
                    .py(px(22.))
                    .child(self.capa(Some(m), 300.))
                    .child(div().mt(px(20.)).text_size(px(13.)).text_color(tinta).child(self.situacao()))
                    .child(
                        titulo(m.titulo.clone(), 34.)
                            .font_weight(FontWeight::BOLD)
                            .mt(px(4.))
                            .max_w_full()
                            .text_center()
                            .line_clamp(2),
                    )
                    .child(
                        div()
                            .mt(px(8.))
                            .max_w_full()
                            .text_size(px(14.5))
                            .text_color(branco(0.75))
                            .child(self.linha_artista("v-artista", m, detalhe, cx)),
                    )
                    .child(
                        div()
                            .mt(px(4.))
                            .max_w_full()
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(branco(0.5))
                            .child(extras.join(" · ")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .mt(px(16.))
                            .children(self.coracao("v-curtir", &m.uri, 19., cx))
                            .when(!self.ativo && self.tocando, |d| {
                                d.child(
                                    self.botao_texto("v-aqui", "Ouvir aqui")
                                        .on_click(cx.listener(|este, _, _, cx| este.tocar(true, cx))),
                                )
                            })
                            .when_some(link, |d, link| {
                                d.child(
                                    self.botao_texto("v-spotify", "Abrir no Spotify")
                                        .on_click(move |_, _, cx| cx.open_url(&link)),
                                )
                            }),
                    ),
            )
    }

    fn conteudo(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.pagina {
            Pagina::Agora => self.agora(cx),
            Pagina::Letra => self.pagina_letra(cx),
            Pagina::Inicio => self.inicio(cx).into_any_element(),
            _ => self.pagina_lista(cx).into_any_element(),
        }
    }

    fn inicio(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let b = &self.biblioteca;
        let conectada = b.acesso == Acesso::Pronto;
        div()
            .id("inicio")
            .track_scroll(&self.rolagem)
            .size_full()
            .overflow_y_scroll()
            .child(self.destaque_inicio(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(px(26.))
                    .pb(px(26.))
                    .gap(px(14.))
                    .when(!conectada, |d| d.child(self.conectar(cx)))
                    .when(conectada && self.demo.is_none(), |d| {
                        d.child(
                            div()
                                .grid()
                                .grid_cols(2)
                                .gap(px(10.))
                                .mb(px(8.))
                                .child(self.cartao_escuta(
                                    0,
                                    "marca",
                                    "Mais ouvidas",
                                    "No último mês",
                                    Pagina::MaisOuvidas,
                                    cx,
                                ))
                                .child(self.cartao_escuta(
                                    1,
                                    "relogio",
                                    "Ouvidas há pouco",
                                    "As últimas 50",
                                    Pagina::Recentes,
                                    cx,
                                )),
                        )
                    })
                    .when(!b.playlists.is_empty(), |d| {
                        let cartoes = b.playlists.iter().take(PLAYLISTS_NO_INICIO).enumerate();
                        d.child(titulo("Suas playlists", 19.)).child(
                            div()
                                .grid()
                                .grid_cols(2)
                                .gap(px(10.))
                                .children(cartoes.map(|(i, c)| self.cartao_playlist(i, c, cx))),
                        )
                    })
                    .when(!b.albuns.is_empty(), |d| {
                        let cartoes = b.albuns.iter().take(ALBUNS_NO_INICIO).enumerate();
                        d.child(titulo("Álbuns salvos", 19.).mt(px(14.))).child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(6.))
                                .mx(px(-9.))
                                .children(cartoes.map(|(i, c)| self.cartao_album(i, c, cx))),
                        )
                    }),
            )
    }

    fn destaque_inicio(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tinta = self.destaque();
        let caixa = div().flex().items_center().gap(px(26.)).p(px(26.)).rounded_t(px(17.)).bg(
            linear_gradient(
                180.,
                linear_color_stop(tinta.opacity(0.24), 0.),
                linear_color_stop(tinta.opacity(0.), 1.),
            ),
        );
        let Some(m) = self.atual.as_ref().filter(|_| self.mostra_musica()) else {
            return caixa.min_h(px(200.)).child(self.agora(cx));
        };
        let detalhe: SharedString = if m.album.is_empty() {
            m.artista.clone()
        } else {
            format!("{} · {}", m.artista, m.album).into()
        };
        caixa
            .child(
                div()
                    .id("h-capa")
                    .cursor_pointer()
                    .child(self.capa(Some(m), 172.))
                    .on_click(cx.listener(|este, _, _, cx| este.ir(Pagina::Agora, cx))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(13.)).text_color(tinta).child(self.situacao()))
                    .child(
                        titulo(m.titulo.clone(), 38.)
                            .font_weight(FontWeight::BOLD)
                            .mt(px(4.))
                            .line_clamp(2),
                    )
                    .child(
                        div()
                            .mt(px(6.))
                            .flex()
                            .min_w_0()
                            .text_size(px(14.))
                            .text_color(branco(0.7))
                            .child(self.linha_artista("h-artista", m, detalhe, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .mt(px(18.))
                            .child(botao_tocar("h-tocar", self.tocando, 44.).on_click(
                                cx.listener(|este, _, _, cx| este.tocar(!este.tocando, cx)),
                            ))
                            .children(self.coracao("h-curtir", &m.uri, 19., cx))
                            .when_some(m.link(), |d, link| {
                                d.child(
                                    self.botao_texto("h-spotify", "Abrir no Spotify")
                                        .on_click(move |_, _, cx| cx.open_url(&link)),
                                )
                            }),
                    ),
            )
    }

    fn cartao_escuta(
        &self,
        i: usize,
        desenho: &'static str,
        nome: &'static str,
        detalhe: &'static str,
        pagina: Pagina,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(("escuta", i))
            .flex()
            .items_center()
            .gap(px(13.))
            .p(px(9.))
            .min_w_0()
            .rounded(px(13.))
            .bg(branco(0.055))
            .cursor_pointer()
            .hover(|s| s.bg(branco(0.11)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(52.))
                    .rounded(px(4.))
                    .bg(branco(0.07))
                    .child(icone(desenho, 22., self.destaque())),
            )
            .child(duas_linhas(nome, detalhe, branco(0.95)))
            .on_click(cx.listener(move |este, _, _, cx| este.ir(pagina.clone(), cx)))
            .into_any_element()
    }

    fn cartao_playlist(&self, i: usize, c: &Colecao, cx: &mut Context<Self>) -> AnyElement {
        let pagina = Pagina::Playlist(c.uri.clone());
        div()
            .id(("atalho", i))
            .flex()
            .items_center()
            .gap(px(13.))
            .p(px(9.))
            .pr(px(13.))
            .min_w_0()
            .rounded(px(13.))
            .bg(branco(0.055))
            .cursor_pointer()
            .hover(|s| s.bg(branco(0.11)))
            .child(self.capa_de(c.capa_pequena.as_ref(), 52.))
            .child(duas_linhas(c.nome.clone(), c.descricao.clone(), branco(0.95)))
            .child(self.tocar_colecao(("t-atalho", i), pagina.clone(), 34., cx))
            .on_click(cx.listener(move |este, _, _, cx| este.ir(pagina.clone(), cx)))
            .into_any_element()
    }

    fn cartao_album(&self, i: usize, c: &Colecao, cx: &mut Context<Self>) -> AnyElement {
        let aberta = c.clone();
        div()
            .id(("album", i))
            .flex()
            .flex_col()
            .w(px(150.))
            .p(px(9.))
            .gap(px(10.))
            .rounded(px(14.))
            .cursor_pointer()
            .hover(|s| s.bg(branco(0.08)))
            .child(self.capa_de(c.capa_media.as_ref(), 132.))
            .child(div().flex().child(duas_linhas(c.nome.clone(), c.descricao.clone(), branco(0.95))))
            .on_click(cx.listener(move |este, _, _, cx| este.abrir_colecao(aberta.clone(), cx)))
            .into_any_element()
    }

    /// Passos para ligar as playlists, curtidas e busca.
    fn conectar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let texto = |t: SharedString| {
            div().text_size(px(13.5)).line_height(px(20.)).text_color(branco(0.72)).child(t)
        };
        let caixa = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(20.))
            .rounded(px(14.))
            .bg(branco(0.055));
        if self.biblioteca.acesso == Acesso::Entrando {
            return caixa
                .child(titulo("Aprove no navegador", 19.))
                .child(texto("A página do Spotify abriu no seu navegador. Depois de aceitar, volte para cá.".into()))
                .child(
                    div().flex().child(
                        self.botao_texto("k-cancelar", "Cancelar")
                            .on_click(cx.listener(|este, _, _, cx| este.desistir_login(cx))),
                    ),
                );
        }
        let erro = match &self.biblioteca.acesso {
            Acesso::Erro(motivo) => Some(motivo.clone()),
            _ => None,
        };
        caixa
            .child(titulo("Conecte a sua biblioteca", 19.))
            .when_some(erro, |d, motivo| {
                d.child(div().text_size(px(13.5)).text_color(cor(0xff9a8b)).child(motivo))
            })
            .child(texto(
                "É para ver playlists, Curtidas e busca, e não tem a ver com a chave do som. O Spotify pede um \
                 cadastro grátis de app, uma vez só. No painel, crie um app com o \
                 endereço de retorno abaixo, copie o Client ID e volte para cá."
                    .into(),
            ))
            .child(texto(RETORNO.into()).text_color(branco(0.95)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .mt(px(4.))
                    .child(
                        self.botao_texto("k-painel", "1. Abrir o painel")
                            .on_click(|_, _, cx| cx.open_url(PAINEL)),
                    )
                    .child(self.botao_texto("k-retorno", "2. Copiar o endereço").on_click(cx.listener(
                        |este, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(RETORNO.into()));
                            este.avisar("Endereço copiado.", cx);
                        },
                    )))
                    .child(
                        self.botao_forte("k-colar", "3. Colar o Client ID")
                            .on_click(cx.listener(|este, _, _, cx| este.colar_cliente(cx))),
                    ),
            )
    }

    /// Botão que toca uma playlist ou lista inteira, sem precisar abrir a página dela.
    fn tocar_colecao(
        &self,
        id: impl Into<gpui::ElementId>,
        pagina: Pagina,
        tamanho: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ativa = self.pagina_tocando(&pagina);
        botao_tocar(id, ativa && self.tocando, tamanho).on_click(cx.listener(move |este, _, _, cx| {
            cx.stop_propagation();
            if ativa {
                este.tocar(!este.tocando, cx);
            } else {
                este.tocar_pagina(pagina.clone(), None, cx);
            }
        }))
    }

    /// Só aparece quando já se sabe se a música está nas Curtidas.
    fn coracao(
        &self,
        id: impl Into<gpui::ElementId>,
        uri: &SharedString,
        tamanho: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let curtida = *self.biblioteca.curtidas.get(uri)?;
        let uri = uri.clone();
        let coracao = div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(tamanho + 14.))
            .rounded_full()
            .cursor_pointer()
            .hover(|s| s.bg(branco(0.1)))
            .child(if curtida {
                icone("coracao-cheio", tamanho, self.destaque())
            } else {
                icone("coracao", tamanho, branco(0.5))
            })
            .on_click(cx.listener(move |este, _, _, cx| {
                cx.stop_propagation();
                este.curtir(uri.clone(), cx);
            }));
        Some(coracao.into_any_element())
    }

    fn pagina_lista(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.biblioteca.acesso != Acesso::Pronto {
            return div().size_full().p(px(26.)).child(self.conectar(cx)).into_any_element();
        }
        let aba = self.biblioteca.aba(&self.pagina);
        let abas: &[(&'static str, &'static str, Aba)] = match self.pagina {
            _ if self.demo.is_some() => &[],
            Pagina::Busca if !self.busca.trim().is_empty() => &[
                ("g-musicas", "Músicas", Aba::Musicas),
                ("g-artistas", "Artistas", Aba::Artistas),
                ("g-albuns", "Álbuns", Aba::Albuns),
                ("g-playlists", "Playlists", Aba::Playlists),
            ],
            Pagina::Artista(_) => {
                &[("g-musicas", "Músicas", Aba::Musicas), ("g-albuns", "Álbuns e singles", Aba::Albuns)]
            }
            _ => &[],
        };
        let em_grade = aba != Aba::Musicas && !abas.is_empty();
        let lista = self.biblioteca.listas.get(&self.pagina).filter(|_| !em_grade);
        let falta_liberar = lista.is_some_and(|l| l.falta_liberar);
        let quantas = lista.map_or(0, |l| l.itens.len());
        let lendo = lista.is_some_and(|l| !l.iniciada && l.erro.is_none());
        let erro = lista.and_then(|l| l.erro.clone());
        let busca = self.busca.trim();
        let resumo = if lendo {
            "Carregando…".to_owned()
        } else if erro.is_some() && quantas == 0 {
            String::new()
        } else {
            let nome = if quantas == 1 { "música" } else { "músicas" };
            let inteira = lista.filter(|l| l.itens.iter().all(Option::is_some));
            let total = inteira.map_or(0, |l| l.itens.iter().flatten().map(|m| m.segundos as u32).sum());
            match total {
                0 => format!("{} {nome}", milhar(quantas)),
                t if t >= 3600 => format!("{} {nome} · {} h {} min", milhar(quantas), t / 3600, t % 3600 / 60),
                t => format!("{} {nome} · {} min", milhar(quantas), t.div_ceil(60)),
            }
        };
        let colecao = self.biblioteca.colecao(&self.pagina);
        let (nome, detalhe): (SharedString, String) = match (&self.pagina, colecao) {
            (Pagina::Album(_), Some(c)) => (c.nome.clone(), format!("{} · {resumo}", c.descricao)),
            (Pagina::Artista(_), Some(c)) => (c.nome.clone(), "Artista".to_owned()),
            (_, Some(c)) => (c.nome.clone(), if lendo { resumo } else { c.descricao.to_string() }),
            (Pagina::Curtidas, _) => ("Curtidas".into(), resumo),
            (Pagina::MaisOuvidas, _) => ("Mais ouvidas no último mês".into(), resumo),
            (Pagina::Recentes, _) => ("Ouvidas há pouco".into(), resumo),
            (Pagina::Busca, _) if em_grade => (format!("“{busca}”").into(), "Resultados no Spotify".to_owned()),
            (Pagina::Busca, _) if busca.is_empty() => {
                ("Buscar".into(), "Digite no campo do topo: música, artista ou álbum.".to_owned())
            }
            (Pagina::Busca, _) if lista.is_some_and(|l| l.iniciada) && quantas == 0 => (
                format!("Nada para “{busca}”").into(),
                "Confira a escrita ou tente só o nome do artista.".to_owned(),
            ),
            (Pagina::Busca, _) => (format!("“{busca}”").into(), resumo),
            _ => ("Esta página não existe mais".into(), String::new()),
        };
        let capa = colecao.and_then(|c| c.capa_media.clone());
        let tinta = colecao.map_or(branco(1.), |c| self.cor_da_capa(c.capa_media.as_ref()));
        // Uma playlist que o Spotify não deixa ler ainda pode ser tocada inteira.
        let da_para_tocar =
            quantas > 0 || matches!(self.pagina, Pagina::Playlist(_) | Pagina::Artista(_)) && colecao.is_some();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_end()
                    .gap(px(22.))
                    .px(px(26.))
                    .pt(px(26.))
                    .pb(px(18.))
                    .rounded_t(px(17.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(tinta.opacity(if colecao.is_some() { 0.24 } else { 0.05 }), 0.),
                        linear_color_stop(tinta.opacity(0.), 1.),
                    ))
                    .when(colecao.is_some(), |d| d.child(self.capa_de(capa.as_ref(), 132.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(7.))
                            .child(titulo(nome, 34.).font_weight(FontWeight::BOLD).line_clamp(2))
                            .child(
                                div().text_size(px(13.5)).text_color(branco(0.62)).child(detalhe),
                            ),
                    )
                    .when(da_para_tocar, |d| {
                        d.child(
                            chave("p-aleatorio", "aleatorio", 18., self.tinta_ativa(self.aleatorio), self.aleatorio)
                                .on_click(cx.listener(|este, _, _, cx| este.alternar_aleatorio(cx))),
                        )
                        .child(self.tocar_colecao("p-tocar", self.pagina.clone(), 48., cx))
                    }),
            )
            .when(!abas.is_empty(), |d| {
                d.child(div().flex().flex_none().gap(px(6.)).px(px(26.)).pb(px(12.)).children(abas.iter().map(
                    |&(id, nome, qual)| {
                        pilula(id, nome, aba == qual)
                            .on_click(cx.listener(move |este, _, _, cx| este.mudar_aba(qual, cx)))
                    },
                )))
            })
            .when(em_grade, |d| d.child(self.grade(aba, cx)))
            .when_some(erro, |d, erro| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(12.))
                        .px(px(26.))
                        .child(div().max_w(px(460.)).text_size(px(13.5)).text_color(branco(0.72)).child(erro))
                        .child(if falta_liberar {
                            self.botao_forte("p-liberar", "Liberar no Spotify")
                                .on_click(cx.listener(|este, _, _, cx| este.liberar(cx)))
                        } else {
                            self.botao_texto("p-tentar", "Tentar de novo")
                                .on_click(cx.listener(|este, _, _, cx| este.tentar_lista(cx)))
                        }),
                )
            })
            .when(quantas > 0, |d| {
                d.child(
                    uniform_list(
                        "faixas",
                        quantas,
                        cx.processor(|este, visiveis: Range<usize>, _, cx| {
                            este.ver_linhas(visiveis.clone(), false, cx);
                            visiveis.map(|linha| este.linha(linha, cx)).collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(&self.lista)
                    .flex_1()
                    .min_h_0()
                    .px(px(14.))
                    .pb(px(12.)),
                )
            })
            .into_any_element()
    }

    /// Artistas, álbuns ou playlists em cartões.
    fn grade(&self, aba: Aba, cx: &mut Context<Self>) -> AnyElement {
        let recado = |t: SharedString| div().px(px(26.)).text_size(px(13.5)).text_color(branco(0.62)).child(t);
        let Some(g) = self.biblioteca.grades.get(&(self.pagina.clone(), aba)) else {
            return recado("Carregando…".into()).into_any_element();
        };
        if g.itens.is_empty() {
            let texto = match &g.erro {
                Some(erro) => erro.clone(),
                None if g.pedindo => "Carregando…".into(),
                None => "Nada por aqui.".into(),
            };
            return div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.))
                .child(recado(texto))
                .when(g.erro.is_some(), |d| {
                    d.child(
                        self.botao_texto("g-tentar", "Tentar de novo")
                            .ml(px(26.))
                            .on_click(cx.listener(|este, _, _, cx| este.garantir_grade(true, cx))),
                    )
                })
                .into_any_element();
        }
        div()
            .id("grade")
            .track_scroll(&self.rolagem)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .px(px(17.))
                    .children(g.itens.iter().enumerate().map(|(i, c)| self.cartao_album(i, c, cx))),
            )
            .children(g.erro.clone().map(|e| recado(e).pt(px(10.))))
            .child(div().flex().px(px(26.)).py(px(16.)).when(g.tem_mais || g.erro.is_some(), |d| {
                let nome = if g.pedindo { "Carregando…" } else { "Ver mais" };
                d.child(
                    self.botao_texto("g-mais", nome)
                        .on_click(cx.listener(|este, _, _, cx| este.garantir_grade(true, cx))),
                )
            }))
            .into_any_element()
    }

    /// Só músicas do Spotify entram em playlists; arquivos do PC não.
    fn da_para_guardar(&self, m: &Musica) -> bool {
        self.biblioteca.acesso == Acesso::Pronto && (self.demo.is_some() || m.uri.starts_with("spotify:track:"))
    }

    fn linha(&self, linha: usize, cx: &mut Context<Self>) -> AnyElement {
        let base = div()
            .id(("linha", linha))
            .group("linha")
            .w_full()
            .flex()
            .items_center()
            .gap(px(14.))
            .h(px(54.))
            .px(px(12.))
            .rounded(px(11.));
        let numero = (linha + 1).to_string();
        let lista = self.biblioteca.listas.get(&self.pagina);
        let Some(m) = lista.and_then(|l| l.itens.get(linha)?.as_ref()) else {
            // Linha que ainda está sendo lida.
            return base
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .justify_center()
                        .w(px(34.))
                        .text_size(px(12.5))
                        .text_color(branco(0.25))
                        .child(numero),
                )
                .child(div().flex_none().size(px(38.)).rounded(px(4.)).bg(branco(0.05)))
                .child(div().w(px(180.)).h(px(10.)).rounded_full().bg(branco(0.05)))
                .into_any_element();
        };
        let atual = !m.uri.is_empty() && self.atual.as_ref().is_some_and(|a| a.uri == m.uri);
        let tinta = if atual { self.destaque() } else { branco(0.94) };
        base.cursor_pointer()
            .when(atual, |d| d.bg(branco(0.075)))
            .hover(|s| s.bg(branco(0.07)))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(34.))
                    .h(px(20.))
                    .text_size(px(12.5))
                    .text_color(branco(0.45))
                    .child(div().group_hover("linha", |s| s.opacity(0.)).child(if atual {
                        icone("marca", 15., tinta).into_any_element()
                    } else {
                        numero.into_any_element()
                    }))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .opacity(0.)
                            .group_hover("linha", |s| s.opacity(1.))
                            .child(icone(
                                if atual && self.tocando { "pausar" } else { "tocar" },
                                13.,
                                branco(0.95),
                            )),
                    ),
            )
            .child(self.capa(Some(m), 38.))
            .child(duas_linhas(m.titulo.clone(), m.artista.clone(), tinta))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(branco(0.5))
                    .child(m.album.clone()),
            )
            .when(self.da_para_guardar(m), |d| {
                let musica = m.clone();
                d.child(
                    div()
                        .id(("l-guardar", linha))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(29.))
                        .mr(px(-10.))
                        .rounded_full()
                        .opacity(0.)
                        .group_hover("linha", |s| s.opacity(1.))
                        .hover(|s| s.bg(branco(0.1)))
                        .child(icone("playlist", 15., branco(0.7)))
                        .tooltip(dica("Pôr numa playlist"))
                        .on_click(cx.listener(move |este, _, _, cx| {
                            cx.stop_propagation();
                            este.escolher_playlist(musica.clone(), cx);
                        })),
                )
            })
            .when(self.demo.is_none() && m.uri.starts_with("spotify:track:"), |d| {
                let (uri, nome) = (m.uri.clone(), m.titulo.clone());
                d.child(
                    div()
                        .id(("l-fila", linha))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(29.))
                        .rounded_full()
                        .opacity(0.)
                        .group_hover("linha", |s| s.opacity(1.))
                        .hover(|s| s.bg(branco(0.1)))
                        .child(icone("mais", 15., branco(0.7)))
                        .tooltip(dica("Pôr na fila"))
                        .on_click(cx.listener(move |este, _, _, cx| {
                            cx.stop_propagation();
                            este.enfileirar(uri.clone(), nome.clone(), cx);
                        })),
                )
            })
            .child(
                // Espaço fixo: a coluna do álbum não pode andar quando o coração aparece.
                div().flex_none().size(px(29.)).children(self.coracao(("l-curtir", linha), &m.uri, 15., cx)),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(40.))
                    .flex()
                    .justify_end()
                    .text_size(px(12.5))
                    .text_color(branco(0.5))
                    .child(tempo(m.segundos as u32)),
            )
            .on_click(cx.listener(move |este, _, _, cx| {
                if atual {
                    este.tocar(!este.tocando, cx);
                } else {
                    este.tocar_pagina(este.pagina.clone(), Some(linha), cx);
                }
            }))
            .into_any_element()
    }

    fn painel_fila(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let antes = self.ver_anteriores;
        let aba = |id: &'static str, nome: &'static str, acesa: bool| {
            titulo(nome, 15.)
                .id(id)
                .cursor_pointer()
                .text_color(branco(if acesa { 0.96 } else { 0.42 }))
                .hover(|s| s.text_color(branco(0.8)))
        };
        let itens = if antes { &self.anteriores } else { &self.seguintes };
        let aviso = if antes {
            self.anteriores.is_empty().then(|| "O que você ouvir aparece aqui.".into())
        } else if self.demo.is_some() && self.aleatorio {
            Some("Aleatório ligado: a ordem real vai mudar.".into())
        } else if self.seguintes.is_empty() {
            Some(match self.atual {
                Some(_) => "Esta é a última música da fila.".into(),
                None => "A fila aparece quando algo tocar.".into(),
            })
        } else {
            self.origem.as_ref().map(|o| SharedString::from(format!("{} {}", o.tipo, o.nome)))
        };
        painel(self.escuro)
            .flex()
            .flex_col()
            .flex_none()
            .w(px(268.))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .pl(px(18.))
                    .pr(px(10.))
                    .pt(px(12.))
                    .pb(px(6.))
                    .child(
                        div()
                            .flex()
                            .gap(px(14.))
                            .child(aba("f-seguir", "A seguir", !antes).on_click(cx.listener(
                                |este, _, _, cx| {
                                    este.ver_anteriores = false;
                                    cx.notify();
                                },
                            )))
                            .child(aba("f-antes", "Tocadas", antes).on_click(cx.listener(
                                |este, _, _, cx| {
                                    este.ver_anteriores = true;
                                    cx.notify();
                                },
                            ))),
                    )
                    .child(botao("f-fechar", "fechar", 13., branco(0.6)).on_click(cx.listener(
                        |este, _, _, cx| {
                            este.ver_fila = false;
                            cx.notify();
                        },
                    ))),
            )
            .when_some(aviso, |d, aviso| {
                d.child(
                    div()
                        .px(px(18.))
                        .pb(px(8.))
                        .text_size(px(12.5))
                        .text_color(branco(0.55))
                        .truncate()
                        .child(aviso),
                )
            })
            .child(
                div()
                    .id("fila")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(10.))
                    .pb(px(10.))
                    .children(itens.iter().enumerate().map(|(i, m)| {
                        div()
                            .id(("fila", i))
                            .flex()
                            .items_center()
                            .gap(px(11.))
                            .p(px(6.))
                            .rounded(px(11.))
                            .child(self.capa(Some(m), 38.))
                            .child(duas_linhas(m.titulo.clone(), m.artista.clone(), branco(0.9)))
                            .when(!antes, |d| {
                                d.cursor_pointer()
                                    .hover(|s| s.bg(branco(0.08)))
                                    .on_click(cx.listener(move |este, _, _, cx| este.pular_para(i, cx)))
                            })
                    })),
            )
    }

    fn tinta_ativa(&self, ligado: bool) -> Hsla {
        if ligado { self.destaque() } else { branco(0.62) }
    }

    fn barra(&self, qual: Barra, cx: &mut Context<Self>) -> impl IntoElement {
        let (id, parte, area) = match qual {
            Barra::Progresso => (
                "progresso",
                if self.duracao() > 0. { self.segundos / self.duracao() } else { 0. },
                self.area_progresso.clone(),
            ),
            Barra::Volume => (
                "nivel",
                if self.mudo { 0. } else { self.volume },
                self.area_volume.clone(),
            ),
            Barra::Grave | Barra::Faixa(_) => ("grave", self.som.grave() / LIMITE, self.area_grave.clone()),
        };
        let parte = parte.clamp(0., 1.);
        let grupo = id;
        div()
            .id(id)
            .group(grupo)
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .h(px(18.))
            .items_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |este, e: &MouseDownEvent, _, cx| {
                    este.mover_barra(qual, e.position, cx)
                }),
            )
            .child(
                canvas(move |b, _, _| area.set(b), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded_full()
                    .bg(branco(0.17))
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(parte))
                            .rounded_full()
                            .bg(match qual {
                                Barra::Progresso => self.destaque(),
                                Barra::Volume => branco(0.85),
                                Barra::Grave | Barra::Faixa(_) => branco(if self.som.ligado { 0.85 } else { 0.4 }),
                            }),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(gpui::relative(parte))
                    .ml(px(-6.))
                    .size(px(12.))
                    .rounded_full()
                    .bg(branco(1.))
                    .when(self.arrasto != Some(qual) && qual != Barra::Grave, |d| d.opacity(0.))
                    .group_hover(grupo, |s| s.opacity(1.)),
            )
    }

    fn controles(&self, compacto: bool, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(if compacto { 2. } else { 8. }))
            .child(
                chave("c-aleatorio", "aleatorio", 16., self.tinta_ativa(self.aleatorio), self.aleatorio).on_click(
                    cx.listener(|este, _, _, cx| este.alternar_aleatorio(cx)),
                ),
            )
            .child(
                botao("c-anterior", "anterior", 17., branco(0.9))
                    .on_click(cx.listener(|este, _, _, cx| este.anterior(cx))),
            )
            .child(
                botao_tocar("c-tocar", self.tocando, if compacto { 34. } else { 40. })
                    .on_click(cx.listener(|este, _, _, cx| este.tocar(!este.tocando, cx))),
            )
            .child(
                botao("c-proxima", "proxima", 17., branco(0.9))
                    .on_click(cx.listener(|este, _, _, cx| este.proxima(cx))),
            )
            .child(
                chave(
                    "c-repetir",
                    if self.repetir == Repetir::Uma { "repetir1" } else { "repetir" },
                    16.,
                    self.tinta_ativa(self.repetir != Repetir::Nao),
                    self.repetir != Repetir::Nao,
                )
                .on_click(cx.listener(|este, _, _, cx| este.alternar_repetir(cx))),
            )
    }

    fn relogio_texto(&self, segundos: f32) -> impl IntoElement {
        div()
            .flex_none()
            .w(px(38.))
            .flex()
            .justify_center()
            .text_size(px(11.5))
            .text_color(branco(0.58))
            .child(tempo(segundos as u32))
    }

    fn player(&self, largura: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let (nome, artista) = self.nome_e_artista();
        let estreito = largura < LARGURA_FILA;
        // Em janela estreita os botões novos espremeriam o volume e o nome da música.
        let cabe = largura >= 900.;
        let coracao = self.atual.as_ref().and_then(|m| self.coracao("c-curtir", &m.uri, 16., cx));
        let guardar = self.atual.clone().filter(|m| cabe && self.da_para_guardar(m)).map(|m| {
            botao("c-guardar", "playlist", 16., branco(0.5))
                .tooltip(dica("Pôr numa playlist"))
                .on_click(cx.listener(move |este, _, _, cx| este.escolher_playlist(m.clone(), cx)))
        });
        painel((self.escuro + 0.1).min(1.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(16.))
            .h(px(86.))
            .px(px(14.))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .id("c-capa")
                            .flex_none()
                            .cursor_pointer()
                            .child(self.capa(self.atual.as_ref(), 58.))
                            .on_click(cx.listener(|este, _, _, cx| {
                                if este.pagina == Pagina::Agora {
                                    este.voltar(cx);
                                } else {
                                    este.ir(Pagina::Agora, cx);
                                }
                            })),
                    )
                    .child(
                        duas_linhas(nome, artista, branco(0.96))
                            .flex_initial()
                            .max_w(px(170.)),
                    )
                    .child(div().flex().flex_none().children(coracao).children(guardar)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_basis(gpui::relative(0.42))
                    .min_w_0()
                    .gap(px(3.))
                    .child(self.controles(false, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(self.relogio_texto(self.segundos))
                            .child(self.barra(Barra::Progresso, cx))
                            .child(self.relogio_texto(self.duracao())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .justify_end()
                    .gap(px(2.))
                    .when(!estreito, |d| {
                        d.child(
                            chave("c-fila", "fila", 17., self.tinta_ativa(self.ver_fila), self.ver_fila).on_click(
                                cx.listener(|este, _, _, cx| {
                                    este.ver_fila = !este.ver_fila;
                                    cx.notify();
                                }),
                            ),
                        )
                    })
                    .child({
                        let aberta = self.pagina == Pagina::Letra;
                        chave("c-letra", "letra", 17., self.tinta_ativa(aberta), aberta)
                            .on_click(cx.listener(|este, _, _, cx| este.alternar_letra(cx)))
                    })
                    .child(
                        chave("c-som", "equalizador", 17., self.tinta_ativa(self.som.age()), self.som.age()).on_click(
                            cx.listener(|este, _, _, cx| este.alternar_caixa(Caixa::Som, cx)),
                        ),
                    )
                    .when(cabe, |d| {
                        let ligado = self.dormir.quando.is_some();
                        d.child(
                            chave("c-dormir", "dormir", 17., self.tinta_ativa(ligado), ligado)
                                .tooltip(dica("Timer para dormir"))
                                .on_click(cx.listener(|este, _, _, cx| este.alternar_caixa(Caixa::Dormir, cx))),
                        )
                    })
                    .child(
                        botao(
                            "c-mudo",
                            if self.mudo || self.volume == 0. { "mudo" } else { "volume" },
                            17.,
                            branco(0.7),
                        )
                        .on_click(cx.listener(|este, _, _, cx| este.alternar_mudo(cx))),
                    )
                    .child(
                        div()
                            .flex()
                            .w(px(96.))
                            .flex_shrink_1()
                            .child(self.barra(Barra::Volume, cx)),
                    )
                    .child(
                        botao("c-mini", "mini", 17., branco(0.7))
                            .ml(px(6.))
                            .on_click(cx.listener(|este, _, window, cx| {
                                este.alternar_mini(window, cx)
                            })),
                    ),
            )
    }

    fn arrastar(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(barra) = self.arrasto else { return };
        if e.pressed_button == Some(MouseButton::Left) {
            self.mover_barra(barra, e.position, cx);
        } else {
            self.soltar_barra(cx);
        }
    }

    fn modo_mini(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (nome, artista) = self.nome_e_artista();
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(px(14.))
            .p(px(14.))
            .window_control_area(WindowControlArea::Drag)
            .child(self.capa(self.atual.as_ref(), 104.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(duas_linhas(nome, artista, branco(0.96)))
                            .child(
                                div().occlude().child(
                                    botao("n-ampliar", "ampliar", 14., branco(0.7)).on_click(
                                        cx.listener(|este, _, window, cx| {
                                            este.alternar_mini(window, cx)
                                        }),
                                    ),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().occlude().child(self.controles(true, cx)))
                            .children(self.credito_spotify(false)),
                    )
                    .child(div().flex().occlude().child(self.barra(Barra::Progresso, cx))),
            )
    }

    /// Uma faixa do equalizador, em pé, com o zero no meio.
    fn faixa(&self, n: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let ganho = self.som.ganhos[n];
        let area = self.areas_faixas[n].clone();
        let tinta = branco(if self.som.ligado { 0.85 } else { 0.4 });
        let altura = (ganho / LIMITE + 1.) / 2.;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .gap(px(5.))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(branco(if ganho == 0. { 0.42 } else { 0.85 }))
                    .child(em_db(ganho)),
            )
            .child(
                div()
                    .id(("faixa", n))
                    .relative()
                    .flex()
                    .justify_center()
                    .w_full()
                    .h(px(104.))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |este, e: &MouseDownEvent, _, cx| {
                            este.mover_barra(Barra::Faixa(n), e.position, cx)
                        }),
                    )
                    .child(canvas(move |b, _, _| area.set(b), |_, _, _, _| {}).absolute().size_full())
                    .child(div().w(px(4.)).h_full().rounded_full().bg(branco(0.14)))
                    .child(
                        div()
                            .absolute()
                            .w(px(4.))
                            .rounded_full()
                            .bg(tinta)
                            .bottom(gpui::relative(altura.min(0.5)))
                            .h(gpui::relative((altura - 0.5).abs())),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom(gpui::relative(altura))
                            .mb(px(-6.))
                            .size(px(12.))
                            .rounded_full()
                            .bg(if self.som.ligado { branco(1.) } else { cor(0x8a8792) }),
                    ),
            )
            .child(div().text_size(px(11.)).text_color(branco(0.55)).child(FAIXAS[n].1))
    }

    fn caixa_som(&self, altura: f32, cx: &mut Context<Self>) -> impl IntoElement {
        // Em janela baixa a caixa rola em vez de passar do topo.
        quadro("caixa-som", 380.)
            .absolute()
            .bottom(px(108.))
            .right(px(14.))
            .max_h(px((altura - 124.).max(160.)))
            .overflow_y_scroll()
            .child(self.equalizador(cx))
    }

    fn equalizador(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ligado = self.som.ligado;
        let recado = if self.trocando_som {
            "Trocando o som…"
        } else {
            "A cada mudança, a música para por alguns segundos e continua de onde estava."
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div().flex().items_center().justify_between().child(titulo("Equalizador", 16.)).child(
                    pilula("q-ligar", if ligado { "Ligado" } else { "Desligado" }, ligado).on_click(cx.listener(
                        |este, _, _, cx| {
                            let som = Som { ligado: !este.som.ligado, ..este.som };
                            este.mudar_som(som, cx);
                        },
                    )),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().flex_none().text_size(px(13.)).child("Grave"))
                    .child(self.barra(Barra::Grave, cx))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .justify_end()
                            .w(px(44.))
                            .text_size(px(12.))
                            .text_color(branco(0.62))
                            .child(format!("{} dB", em_db(self.som.grave()))),
                    ),
            )
            .child(div().flex().flex_wrap().gap(px(6.)).children(PRONTOS.map(|(id, nome, ganhos)| {
                pilula(id, nome, ligado && self.som.ganhos == ganhos)
                    .on_click(cx.listener(move |este, _, _, cx| este.mudar_som(Som { ligado: true, ganhos }, cx)))
            })))
            .child(div().h(px(1.)).bg(branco(0.08)))
            .child(div().flex().children((0..FAIXAS.len()).map(|n| self.faixa(n, cx).into_any_element()).collect::<Vec<_>>()))
            .child(self.resto_do_som(cx))
            .when(self.demo.is_none(), |d| {
                // Altura de duas linhas sempre, para a caixa não pular quando o recado muda.
                d.child(div().h(px(32.)).text_size(px(12.)).line_height(px(16.)).text_color(branco(0.55)).child(recado))
            })
    }

    fn ajustes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let opcao = |id: &'static str, rotulo: &'static str, acesa: bool| {
            div()
                .id(id)
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .h(px(30.))
                .rounded(px(9.))
                .cursor_pointer()
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if acesa { preto(1.) } else { branco(0.75) })
                .when(acesa, |d| d.bg(branco(0.94)))
                .when(!acesa, |d| d.hover(|s| s.bg(branco(0.1))))
                .child(rotulo)
        };
        let grupo = || div().flex().gap(px(4.)).p(px(4.)).rounded(px(12.)).bg(branco(0.07));
        let rotulo = |texto: &'static str| {
            div().text_size(px(12.5)).text_color(branco(0.62)).child(texto)
        };
        let vidros = [
            ("v-desfocado", "Desfocado", Vidro::Desfocado),
            ("v-mica", "Mica", Vidro::Mica),
            ("v-solido", "Sólido", Vidro::Solido),
        ];
        let tons = [("e-claro", "Claro", 0.3), ("e-medio", "Médio", 0.5), ("e-escuro", "Escuro", 0.72)];
        quadro("caixa-ajustes", 290.)
            .absolute()
            .top(px(48.))
            .right(px(14.))
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(titulo("Ajustes", 16.))
            .child(rotulo("Fundo da janela"))
            .child(grupo().children(vidros.map(|(id, nome, vidro)| {
                opcao(id, nome, self.vidro == vidro).on_click(
                    cx.listener(move |este, _, window, cx| este.mudar_vidro(vidro, window, cx)),
                )
            })))
            .child(rotulo("Tom do vidro").mt(px(4.)))
            .child(grupo().children(tons.map(|(id, nome, tom)| {
                opcao(id, nome, self.escuro == tom).on_click(cx.listener(move |este, _, _, cx| {
                    este.escuro = tom;
                    este.salvar_ajustes();
                    cx.notify();
                }))
            })))
            .when(self.demo.is_none(), |d| {
                d.child(rotulo("Ao fechar a janela").mt(px(4.))).child(
                    grupo()
                        .child(
                            opcao("j-encerrar", "Encerrar", !self.bandeja)
                                .on_click(cx.listener(|este, _, _, cx| este.mudar_bandeja(false, cx))),
                        )
                        .child(
                            opcao("j-bandeja", "Seguir tocando", self.bandeja)
                                .on_click(cx.listener(|este, _, _, cx| este.mudar_bandeja(true, cx))),
                        ),
                )
            })
            .when_some(self.dias, |d, dias| {
                let texto = match dias {
                    ..0 => "Som: o Soloist venceu".to_owned(),
                    0 => "Som: o Soloist vence hoje".to_owned(),
                    1 => "Som: o Soloist vence amanhã".to_owned(),
                    n => format!("Som: o Soloist vence em {n} dias"),
                };
                d.child(div().h(px(1.)).my(px(5.)).bg(branco(0.08)))
                    .child(div().text_size(px(12.5)).text_color(branco(0.62)).child(texto))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                self.botao_texto("s-renovar", "Atualizar")
                                    .on_click(cx.listener(|este, _, _, cx| este.baixar_soloist(cx))),
                            )
                            .child(self.botao_texto("s-outra", "Trocar a chave").on_click(cx.listener(
                                |este, _, _, cx| {
                                    este.caixa = None;
                                    este.trocando_chave = true;
                                    este.ir(Pagina::Inicio, cx);
                                    cx.notify();
                                },
                            ))),
                    )
            })
            .when(self.demo.is_none() && self.biblioteca.acesso == Acesso::Pronto, |d| {
                d.child(div().h(px(1.)).my(px(5.)).bg(branco(0.08)))
                    .child(rotulo("Biblioteca do Spotify"))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(self.botao_texto("b-atualizar", "Atualizar").on_click(cx.listener(
                                |este, _, _, cx| {
                                    este.caixa = None;
                                    este.atualizar_biblioteca(cx);
                                },
                            )))
                            .child(self.botao_texto("b-sair", "Desconectar").on_click(cx.listener(
                                |este, _, _, cx| {
                                    este.caixa = None;
                                    este.desconectar(cx);
                                },
                            ))),
                    )
            })
    }
}

impl Render for ByTune {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tamanho = window.viewport_size();
        let (largura, altura) = (f32::from(tamanho.width), f32::from(tamanho.height));
        let raiz = div()
            .id("raiz")
            .track_focus(&self.foco)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family(TEXTO)
            .text_color(branco(0.92))
            .bg(match self.vidro {
                Vidro::Solido => preto(1.),
                _ => preto(self.escuro * 0.55),
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|este, _, window, cx| window.focus(&este.foco, cx)),
            )
            .on_mouse_move(cx.listener(|este, e: &MouseMoveEvent, _, cx| este.arrastar(e, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|este, _, _, cx| este.soltar_barra(cx)),
            )
            .on_key_down(cx.listener(|este, tecla: &KeyDownEvent, window, cx| {
                if este.foco_busca.is_focused(window) {
                    return;
                }
                let ctrl = tecla.keystroke.modifiers.control;
                match tecla.keystroke.key.as_str() {
                    "space" => este.tocar(!este.tocando, cx),
                    "right" if ctrl => este.proxima(cx),
                    "left" if ctrl => este.anterior(cx),
                    "up" if ctrl => este.mudar_volume(0.05, cx),
                    "down" if ctrl => este.mudar_volume(-0.05, cx),
                    "k" if ctrl => {
                        window.focus(&este.foco_busca, cx);
                        este.ir(Pagina::Busca, cx);
                    }
                    "m" if ctrl => este.alternar_mini(window, cx),
                    "l" if ctrl => este.alternar_letra(cx),
                    "t" if ctrl => este.alternar_caixa(Caixa::Dormir, cx),
                    "escape" if este.caixa.is_some() => este.fechar_caixa(cx),
                    _ => {}
                }
            }));

        if self.mini {
            return raiz.child(self.modo_mini(cx));
        }
        let estreito = largura < LARGURA_FILA;
        raiz.child(self.barra_titulo(largura, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(10.))
                    .px(px(12.))
                    .when(largura >= LARGURA_LATERAL, |d| {
                        d.child(self.lateral(cx))
                    })
                    .child(
                        painel(self.escuro)
                            .flex_1()
                            .min_w_0()
                            .child(div().size_full().child(self.conteudo(cx)).with_animation(
                                ("pagina", self.trocas),
                                Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
                                |d, parte| d.opacity(0.25 + 0.75 * parte),
                            )),
                    )
                    .when(self.ver_fila && !estreito, |d| d.child(self.painel_fila(cx))),
            )
            .when_some(self.aviso.clone(), |d, aviso| {
                d.child(
                    div().flex().flex_none().justify_center().pt(px(10.)).child(
                        div()
                            .max_w(px(620.))
                            .px(px(18.))
                            .py(px(9.))
                            .rounded(px(18.))
                            .bg(branco(0.94))
                            .text_size(px(13.))
                            .text_color(preto(1.))
                            .child(aviso),
                    ),
                )
            })
            .child(div().flex_none().p(px(12.)).pt(px(10.)).child(self.player(largura, cx)))
            .when_some(self.caixa, |d, caixa| {
                let aberta = match caixa {
                    Caixa::Ajustes => Some(self.ajustes(cx).into_any_element()),
                    Caixa::Som => Some(self.caixa_som(altura, cx).into_any_element()),
                    Caixa::Dormir => Some(self.caixa_dormir(cx)),
                    Caixa::Playlists => self.caixa_playlists(altura, cx),
                };
                // Cobre a janela inteira: clicar em qualquer lugar fora da caixa fecha. A caixa fica dentro da
                // camada, assim arrastar uma barra funciona até fora dela.
                d.child(
                    div()
                        .id("fora")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_move(cx.listener(|este, e: &MouseMoveEvent, _, cx| este.arrastar(e, cx)))
                        .on_mouse_up(MouseButton::Left, cx.listener(|este, _, _, cx| este.soltar_barra(cx)))
                        .on_click(cx.listener(|este, _, _, cx| este.fechar_caixa(cx)))
                        .children(aberta),
                )
            })
    }
}

fn em_db(ganho: f32) -> String {
    if ganho == 0. { "0".into() } else { format!("{ganho:+.0}") }
}

/// A forma dos botões de texto. O efeito do mouse fica com quem chama, porque só pode ser definido uma vez.
pub fn botao_base(id: &'static str, texto: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(15.))
        .h(px(34.))
        .flex()
        .flex_none()
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(branco(0.16))
        .text_size(px(13.))
        .text_color(branco(0.86))
        .cursor_pointer()
        .child(texto)
}
