//! Tudo o que aparece na janela.
//!
//! Regra das capas: nunca cortar, desfocar nem pôr nada por cima.
//! A cor da capa pode tingir o vidro.

use std::rc::Rc;

use gpui::{
    AnyElement, Background, BoxShadow, Context, CursorStyle, Div, ElementInputHandler, FontWeight,
    Hsla, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Render, SharedString,
    Stateful, Svg, Window, WindowControlArea, canvas, div, hsla, img, linear_color_stop,
    linear_gradient, point, prelude::*, px, rgb, svg, uniform_list,
};

use crate::{
    dados::{ALBUNS, FAIXAS, PLAYLISTS, milhar, tempo},
    estado::{Barra, ByTune, Pagina, Repetir, Vidro, album_demo},
    musica::Musica,
    soloist::Conexao,
};

const TITULO: &str = "Space Grotesk";
const TEXTO: &str = "Segoe UI Variable Text";

fn branco(alfa: f32) -> Hsla {
    hsla(0., 0., 1., alfa)
}

fn preto(alfa: f32) -> Hsla {
    hsla(250. / 360., 0.18, 0.055, alfa)
}

fn cor(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn icone(nome: &str, tamanho: f32, tinta: Hsla) -> Svg {
    svg()
        .path(SharedString::from(format!("icones/{nome}.svg")))
        .size(px(tamanho))
        .flex_none()
        .text_color(tinta)
}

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

fn titulo(texto: impl Into<SharedString>, tamanho: f32) -> Div {
    div()
        .font_family(TITULO)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(tamanho))
        .line_height(px(tamanho * 1.15))
        .text_color(branco(0.96))
        .child(texto.into())
}

/// Duas linhas (nome e detalhe) que cortam com reticências em vez de empurrar o resto.
fn duas_linhas(a: impl Into<SharedString>, b: impl Into<SharedString>, tinta: Hsla) -> Div {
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
        let url = musica.and_then(|m| if lado <= 80. { m.capa_pequena.as_ref() } else { m.capa_grande.as_ref() });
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
            .when(self.demo.is_some(), |d| {
                d.child(self.campo_busca((largura * 0.32).clamp(180., 400.), cx))
            })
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
                    .child(
                        botao("ajustes", "ajustes", 16., branco(0.75)).mr(px(6.)).on_click(
                            cx.listener(|este, _, _, cx| {
                                este.ver_ajustes = !este.ver_ajustes;
                                cx.notify();
                            }),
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
                    "enter" => {
                        let achadas = este.faixas_da_pagina();
                        este.tocar_lista(achadas, 0, cx);
                    }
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
            .on_click(cx.listener(move |este, _, _, cx| este.ir(pagina, cx)))
    }

    fn lateral(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let aba = |id: &'static str, rotulo: &'static str, albuns: bool, cx: &mut Context<Self>| {
            let acesa = self.ver_albuns == albuns;
            div()
                .id(id)
                .px(px(12.))
                .h(px(26.))
                .flex()
                .items_center()
                .rounded_full()
                .cursor_pointer()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .bg(branco(if acesa { 0.94 } else { 0.08 }))
                .text_color(if acesa { preto(1.) } else { branco(0.72) })
                .when(!acesa, |d| d.hover(|s| s.bg(branco(0.14))))
                .child(rotulo)
                .on_click(cx.listener(move |este, _, _, cx| {
                    este.ver_albuns = albuns;
                    cx.notify();
                }))
        };
        let itens: Vec<(usize, &str, &str, Pagina)> = if self.ver_albuns {
            ALBUNS
                .iter()
                .enumerate()
                .map(|(i, a)| (i, a.titulo, a.artista, Pagina::Album(i)))
                .collect()
        } else {
            PLAYLISTS
                .iter()
                .enumerate()
                .map(|(i, p)| (p.capa, p.nome, p.descricao, Pagina::Playlist(i)))
                .collect()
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
            .child(
                div()
                    .id("biblioteca")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(10.))
                    .pb(px(10.))
                    .children(itens.into_iter().enumerate().map(|(i, (capa, a, b, pagina))| {
                        let aberto = self.pagina == pagina;
                        div()
                            .id(("item", i))
                            .flex()
                            .items_center()
                            .gap(px(11.))
                            .p(px(6.))
                            .rounded(px(11.))
                            .cursor_pointer()
                            .when(aberto, |d| d.bg(branco(0.1)))
                            .hover(|s| s.bg(branco(0.08)))
                            .child(self.capa_album(capa, 42.))
                            .child(duas_linhas(a.to_owned(), b.to_owned(), branco(0.92)))
                            .on_click(cx.listener(move |este, _, _, cx| este.ir(pagina, cx)))
                    })),
            )
    }

    fn nome_e_artista(&self) -> (SharedString, SharedString) {
        match &self.atual {
            Some(m) => (m.titulo.clone(), m.artista.clone()),
            None => ("Nada tocando".into(), "ByTune".into()),
        }
    }

    fn lateral_ao_vivo(&self) -> impl IntoElement {
        painel(self.escuro)
            .flex()
            .flex_col()
            .flex_none()
            .w(px(252.))
            .child(
                div().flex_none().px(px(18.)).pt(px(18.)).pb(px(10.)).child(titulo("Tocadas antes", 16.)),
            )
            .child(
                div()
                    .id("anteriores")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(10.))
                    .children(self.anteriores.iter().map(|m| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(11.))
                            .p(px(6.))
                            .child(self.capa(Some(m), 38.))
                            .child(duas_linhas(m.titulo.clone(), m.artista.clone(), branco(0.78)))
                    }))
                    .when(self.anteriores.is_empty(), |d| {
                        d.child(
                            div()
                                .px(px(8.))
                                .text_size(px(12.5))
                                .text_color(branco(0.55))
                                .child("O que você ouvir aparece aqui."),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .mx(px(18.))
                    .py(px(14.))
                    .border_t_1()
                    .border_color(branco(0.08))
                    .text_size(px(12.))
                    .text_color(branco(0.5))
                    .child("Playlists, curtidas e busca entram na próxima etapa."),
            )
    }

    fn botao_texto(&self, id: &'static str, texto: &'static str) -> Stateful<Div> {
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
            .hover(|s| s.bg(branco(0.1)))
            .child(texto)
    }

    /// Tela do modo real: a música de agora ou o que falta para o som funcionar.
    fn ao_vivo(&self, cx: &mut Context<Self>) -> AnyElement {
        let parear = "Abra o Spotify neste PC ou no celular (na mesma rede), toque uma música e escolha “ByTune” na lista de aparelhos.";
        match (&self.conexao, &self.atual) {
            (Conexao::Ligando, _) => {
                self.recado("Ligando o som…", "Leva alguns segundos.".into(), None).into_any_element()
            }
            (Conexao::SemConta, _) => {
                self.recado("Falta conectar a sua conta", parear.into(), None).into_any_element()
            }
            (Conexao::Erro(motivo), _) => {
                let tentar = self
                    .botao_texto("v-tentar", "Tentar de novo")
                    .on_click(cx.listener(|este, _, _, cx| este.ligar(cx)));
                self.recado("O som não ligou", motivo.clone().into(), Some(tentar)).into_any_element()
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
        acao: Option<Stateful<Div>>,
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

    fn tocando_agora(&self, m: &Musica, cx: &mut Context<Self>) -> impl IntoElement {
        let tinta = self.destaque();
        let situacao = match (self.ativo, self.tocando) {
            (false, true) => "Tocando em outro aparelho",
            (false, false) => "De onde você parou",
            (true, true) => "Tocando agora",
            (true, false) => "Pausada",
        };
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
                    .child(div().mt(px(20.)).text_size(px(13.)).text_color(tinta).child(situacao))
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
                            .truncate()
                            .text_size(px(14.5))
                            .text_color(branco(0.75))
                            .child(detalhe),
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
                            .gap(px(8.))
                            .mt(px(16.))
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
        if self.demo.is_none() {
            return self.ao_vivo(cx);
        }
        match self.pagina {
            Pagina::Inicio => self.inicio(cx).into_any_element(),
            _ => self.pagina_lista(cx).into_any_element(),
        }
    }

    fn inicio(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let faixa_atual = self.demo.as_ref().map_or(0, |d| d.fila[d.posicao]);
        let atual = &FAIXAS[faixa_atual];
        let album_atual = atual.album;
        let tinta = self.destaque();
        div()
            .id("inicio")
            .track_scroll(&self.rolagem)
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(26.))
                    .p(px(26.))
                    .rounded_t(px(17.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(tinta.opacity(0.24), 0.),
                        linear_color_stop(tinta.opacity(0.), 1.),
                    ))
                    .child(self.capa_album(album_atual, 172.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(13.)).text_color(tinta).child(
                                if self.tocando { "Tocando agora" } else { "Pausada" },
                            ))
                            .child(titulo(atual.titulo, 42.).font_weight(FontWeight::BOLD).mt(px(4.)))
                            .child(
                                div()
                                    .mt(px(6.))
                                    .text_size(px(14.))
                                    .text_color(branco(0.7))
                                    .child(format!(
                                        "{} · {}",
                                        ALBUNS[album_atual].artista, ALBUNS[album_atual].titulo
                                    )),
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
                                    .child(self.coracao("h-curtir", faixa_atual, 19., cx))
                                    .child(
                                        div()
                                            .id("h-album")
                                            .px(px(14.))
                                            .h(px(34.))
                                            .flex()
                                            .items_center()
                                            .rounded_full()
                                            .border_1()
                                            .border_color(branco(0.16))
                                            .text_size(px(13.))
                                            .text_color(branco(0.86))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(branco(0.1)))
                                            .child("Ver álbum")
                                            .on_click(cx.listener(move |este, _, _, cx| {
                                                este.ir(Pagina::Album(album_atual), cx)
                                            })),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(px(26.))
                    .pb(px(26.))
                    .gap(px(14.))
                    .child(titulo("Suas playlists", 19.))
                    .child(
                        div().grid().grid_cols(2).gap(px(10.)).children(
                            PLAYLISTS.iter().enumerate().take(6).map(|(i, p)| {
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
                                    .child(self.capa_album(p.capa, 52.))
                                    .child(duas_linhas(p.nome, p.descricao, branco(0.95)))
                                    .child(self.tocar_colecao(("t-atalho", i), p.faixas.to_vec(), cx))
                                    .on_click(cx.listener(move |este, _, _, cx| {
                                        este.ir(Pagina::Playlist(i), cx)
                                    }))
                            }),
                        ),
                    )
                    .child(titulo("Álbuns salvos", 19.).mt(px(14.)))
                    .child(div().flex().flex_wrap().gap(px(6.)).mx(px(-9.)).children(
                        ALBUNS.iter().enumerate().map(|(i, a)| {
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
                                .child(self.capa_album(i, 132.))
                                .child(
                                    div()
                                        .flex()
                                        .child(duas_linhas(a.titulo, a.artista, branco(0.95))),
                                )
                                .on_click(
                                    cx.listener(move |este, _, _, cx| este.ir(Pagina::Album(i), cx)),
                                )
                        }),
                    )),
            )
    }

    /// Botão que toca uma coleção inteira sem abrir a página dela.
    fn tocar_colecao(
        &self,
        id: (&'static str, usize),
        faixas: Vec<usize>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ativa = self.fila_demo_e(&faixas);
        botao_tocar(id, ativa && self.tocando, 34.).on_click(cx.listener(move |este, _, _, cx| {
            cx.stop_propagation();
            if ativa {
                este.tocar(!este.tocando, cx);
            } else {
                este.tocar_lista(faixas.clone(), 0, cx);
            }
        }))
    }

    fn coracao(
        &self,
        id: impl Into<gpui::ElementId>,
        faixa: usize,
        tamanho: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let curtida = self.curtida_demo(faixa);
        div()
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
                este.curtir(faixa, cx);
            }))
    }

    fn pagina_lista(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let faixas = Rc::new(self.faixas_da_pagina());
        let total: u32 = faixas.iter().map(|&f| FAIXAS[f].segundos).sum();
        let resumo = format!(
            "{} {} · {}",
            milhar(faixas.len()),
            if faixas.len() == 1 { "música" } else { "músicas" },
            if total >= 3600 {
                format!("{} h {} min", total / 3600, total % 3600 / 60)
            } else {
                format!("{} min", total.div_ceil(60))
            }
        );
        let (capa, nome, detalhe): (Option<usize>, SharedString, String) = match self.pagina {
            Pagina::Playlist(p) => {
                let p = &PLAYLISTS[p];
                (Some(p.capa), p.nome.into(), format!("{} · {resumo}", p.descricao))
            }
            Pagina::Album(a) => {
                let album = &ALBUNS[a];
                (Some(a), album.titulo.into(), format!("{} · {} · {resumo}", album.artista, album.ano))
            }
            Pagina::Curtidas => (None, "Curtidas".into(), resumo),
            Pagina::Busca if self.busca.trim().is_empty() => (
                None,
                "Buscar".into(),
                "Digite no campo do topo. Pode ser sem acento.".to_owned(),
            ),
            _ if faixas.is_empty() => (
                None,
                format!("Nada para “{}”", self.busca.trim()).into(),
                "Confira a escrita ou tente só o nome do artista.".to_owned(),
            ),
            _ => (None, format!("“{}”", self.busca.trim()).into(), resumo),
        };
        let tinta = capa.map_or(branco(1.), |c| cor(ALBUNS[c].cor));
        let quantas = faixas.len();
        let da_lista = faixas.clone();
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
                        linear_color_stop(tinta.opacity(if capa.is_some() { 0.24 } else { 0.05 }), 0.),
                        linear_color_stop(tinta.opacity(0.), 1.),
                    ))
                    .when_some(capa, |d, c| d.child(self.capa_album(c, 132.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(7.))
                            .child(titulo(nome, 36.).font_weight(FontWeight::BOLD))
                            .child(
                                div().text_size(px(13.5)).text_color(branco(0.62)).child(detalhe),
                            ),
                    )
                    .when(quantas > 0, |d| {
                        d.child(
                            chave("p-aleatorio", "aleatorio", 18., self.tinta_ativa(self.aleatorio), self.aleatorio)
                                .on_click(cx.listener(|este, _, _, cx| este.alternar_aleatorio(cx))),
                        )
                        .child({
                            let ativa = self.fila_demo_e(&faixas);
                            let faixas = faixas.clone();
                            botao_tocar("p-tocar", ativa && self.tocando, 48.).on_click(cx.listener(
                                move |este, _, _, cx| {
                                    if ativa {
                                        este.tocar(!este.tocando, cx);
                                    } else {
                                        este.tocar_lista(faixas.to_vec(), 0, cx);
                                    }
                                },
                            ))
                        })
                    }),
            )
            .when(quantas > 0, |d| {
                d.child(
                    uniform_list(
                        "faixas",
                        quantas,
                        cx.processor(move |este, visiveis: std::ops::Range<usize>, _, cx| {
                            visiveis
                                .map(|linha| este.linha(linha, &da_lista, cx))
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(&self.lista)
                    .flex_1()
                    .min_h_0()
                    .px(px(14.))
                    .pb(px(12.)),
                )
            })
    }

    fn linha(&self, linha: usize, faixas: &Rc<Vec<usize>>, cx: &mut Context<Self>) -> AnyElement {
        let f = faixas[linha];
        let faixa = &FAIXAS[f];
        let album = &ALBUNS[faixa.album];
        let atual = self.demo.as_ref().is_some_and(|d| d.posicao == linha) && self.fila_demo_e(faixas);
        let tinta = if atual { self.destaque() } else { branco(0.94) };
        let faixas = faixas.clone();
        div()
            .id(("linha", linha))
            .group("linha")
            .w_full()
            .flex()
            .items_center()
            .gap(px(14.))
            .h(px(54.))
            .px(px(12.))
            .rounded(px(11.))
            .cursor_pointer()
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
                    .child(
                        div()
                            .group_hover("linha", |s| s.opacity(0.))
                            .child(if atual {
                                icone("marca", 15., tinta).into_any_element()
                            } else {
                                (linha + 1).to_string().into_any_element()
                            }),
                    )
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
            .child(self.capa_album(faixa.album, 38.))
            .child(duas_linhas(faixa.titulo, album.artista, tinta))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(branco(0.5))
                    .child(album.titulo),
            )
            .child(self.coracao(("l-curtir", linha), f, 15., cx))
            .child(
                div()
                    .flex_none()
                    .w(px(40.))
                    .flex()
                    .justify_end()
                    .text_size(px(12.5))
                    .text_color(branco(0.5))
                    .child(tempo(faixa.segundos)),
            )
            .on_click(cx.listener(move |este, _, _, cx| {
                if atual {
                    este.tocar(!este.tocando, cx);
                } else {
                    este.tocar_lista(faixas.to_vec(), linha, cx);
                }
            }))
            .into_any_element()
    }

    fn painel_fila(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let aviso = if self.demo.is_some() && self.aleatorio {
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
                    .child(titulo("A seguir", 16.))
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
                    .children(self.seguintes.iter().enumerate().map(|(i, m)| {
                        div()
                            .id(("fila", i))
                            .flex()
                            .items_center()
                            .gap(px(11.))
                            .p(px(6.))
                            .rounded(px(11.))
                            .cursor_pointer()
                            .hover(|s| s.bg(branco(0.08)))
                            .child(self.capa(Some(m), 38.))
                            .child(duas_linhas(m.titulo.clone(), m.artista.clone(), branco(0.9)))
                            .on_click(cx.listener(move |este, _, _, cx| este.pular_para(i, cx)))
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
                    .when(self.arrasto != Some(qual), |d| d.opacity(0.))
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

    fn player(&self, estreito: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let (nome, artista) = self.nome_e_artista();
        let faixa_demo = self.demo.as_ref().map(|d| d.fila[d.posicao]);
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
                    .gap(px(13.))
                    .child(self.capa(self.atual.as_ref(), 58.))
                    .child(
                        duas_linhas(nome, artista, branco(0.96))
                            .flex_none()
                            .max_w(px(if faixa_demo.is_some() { 170. } else { 210. })),
                    )
                    .when_some(faixa_demo, |d, f| d.child(self.coracao("c-curtir", f, 16., cx))),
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
                    .child(div().occlude().child(self.controles(true, cx)))
                    .child(div().flex().occlude().child(self.barra(Barra::Progresso, cx))),
            )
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
        div()
            .id("caixa-ajustes")
            .absolute()
            .top(px(48.))
            .right(px(14.))
            .w(px(290.))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(9.))
            .rounded(px(18.))
            .border_1()
            .border_color(branco(0.12))
            .bg(preto(1.))
            .shadow(vec![BoxShadow {
                color: hsla(0., 0., 0., 0.5),
                offset: point(px(0.), px(18.)),
                blur_radius: px(48.),
                spread_radius: px(0.),
                inset: false,
            }])
            .occlude()
            .child(titulo("Aparência", 16.))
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
    }
}

impl Render for ByTune {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let largura = f32::from(window.viewport_size().width);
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
            .on_mouse_move(cx.listener(|este, e: &MouseMoveEvent, _, cx| {
                let Some(barra) = este.arrasto else { return };
                if e.pressed_button == Some(MouseButton::Left) {
                    este.mover_barra(barra, e.position, cx);
                } else {
                    este.soltar_barra(cx);
                }
            }))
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
                    "k" if ctrl && este.demo.is_some() => {
                        window.focus(&este.foco_busca, cx);
                        este.ir(Pagina::Busca, cx);
                    }
                    "m" if ctrl => este.alternar_mini(window, cx),
                    _ => {}
                }
            }));

        if self.mini {
            return raiz.child(self.modo_mini(cx));
        }
        let estreito = largura < 1080.;
        raiz.child(self.barra_titulo(largura, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(10.))
                    .px(px(12.))
                    .when(largura >= 780., |d| {
                        if self.demo.is_some() {
                            d.child(self.lateral(cx))
                        } else {
                            d.child(self.lateral_ao_vivo())
                        }
                    })
                    .child(
                        painel(self.escuro)
                            .flex_1()
                            .min_w_0()
                            .child(self.conteudo(cx)),
                    )
                    .when(self.ver_fila && !estreito, |d| d.child(self.painel_fila(cx))),
            )
            .child(div().flex_none().p(px(12.)).pt(px(10.)).child(self.player(estreito, cx)))
            .when(self.ver_ajustes, |d| {
                // Cobre a janela inteira: clicar em qualquer lugar fora da caixa fecha.
                d.child(
                    div().id("fora").absolute().inset_0().occlude().on_click(cx.listener(
                        |este, _, _, cx| {
                            este.ver_ajustes = false;
                            cx.notify();
                        },
                    )),
                )
                .child(self.ajustes(cx))
            })
    }
}
