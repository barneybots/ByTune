//! Caixas que abrem por cima da janela: timer para dormir, escolher playlist e o que o som tem além do
//! equalizador.

use std::{ops::Range, time::Duration};

use gpui::{
    AnyElement, AnyView, App, BoxShadow, Context, Div, FontWeight, MouseButton, Render, SharedString, Stateful,
    Window, div, hsla, point, prelude::*, px, uniform_list,
};

use crate::{
    biblioteca::{Acesso, Colecao, Eu},
    dados::tempo,
    dormir::{MINUTOS, Quando},
    estado::ByTune,
    saida::Saida,
    som::NIVEIS,
    telas::{branco, duas_linhas, icone, pilula, preto, titulo},
};

const ALTURA_LINHA: f32 = 54.;
const LINHAS_DA_LISTA: f32 = 6.;

/// O quadro escuro de uma caixa. Quem chama diz o lugar dela.
pub fn quadro(id: &'static str, largura: f32) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(largura))
        .p(px(16.))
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
        // Clicar aqui dentro não pode contar como clique fora, que fecha a caixa.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Nome do botão, que aparece quando o mouse para em cima.
struct Dica(&'static str);

impl Render for Dica {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(10.))
            .py(px(5.))
            .rounded(px(9.))
            .border_1()
            .border_color(branco(0.14))
            .bg(preto(1.))
            .text_size(px(12.))
            .text_color(branco(0.9))
            .child(self.0)
    }
}

pub fn dica(texto: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| cx.new(|_| Dica(texto)).into()
}

fn recado(texto: impl Into<SharedString>) -> Div {
    div().text_size(px(12.5)).line_height(px(18.)).text_color(branco(0.62)).child(texto.into())
}

/// Tempo que falta, arredondado para cima: "0:00" só quando acabou mesmo.
fn contagem(falta: Duration) -> String {
    let segundos = falta.as_millis().div_ceil(1000) as u32;
    if segundos >= 3600 {
        format!("{}:{:02}:{:02}", segundos / 3600, segundos / 60 % 60, segundos % 60)
    } else {
        tempo(segundos)
    }
}

impl ByTune {
    pub fn caixa_dormir(&self, cx: &mut Context<Self>) -> AnyElement {
        let quando = self.dormir.quando;
        let texto = match (quando, self.dormir.falta()) {
            (Some(Quando::NoFimDaMusica), _) => "A música pausa quando esta acabar.".to_owned(),
            (_, Some(falta)) => format!("A música pausa em {}.", contagem(falta)),
            _ => "Escolha quando a música deve pausar sozinha.".to_owned(),
        };
        let minutos_acesos = match quando {
            Some(Quando::Em { minutos, .. }) => Some(minutos),
            _ => None,
        };
        quadro("caixa-dormir", 300.)
            .absolute()
            .bottom(px(108.))
            .right(px(14.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(26.))
                    .child(titulo("Timer para dormir", 16.))
                    .when(quando.is_some(), |d| {
                        d.child(
                            pilula("t-desligar", "Desligar", false)
                                .on_click(cx.listener(|este, _, _, cx| este.cancelar_dormir(cx))),
                        )
                    }),
            )
            .child(recado(texto))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .children(MINUTOS.map(|(id, nome, minutos)| {
                        pilula(id, nome, minutos_acesos == Some(minutos))
                            .on_click(cx.listener(move |este, _, _, cx| este.dormir_em(minutos, cx)))
                    }))
                    .child(
                        pilula("t-fim", "No fim desta música", quando == Some(Quando::NoFimDaMusica))
                            .on_click(cx.listener(|este, _, _, cx| este.dormir_no_fim(cx))),
                    ),
            )
            .into_any_element()
    }

    /// Volume igual e saída de som, embaixo do equalizador.
    pub fn resto_do_som(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut saidas: Vec<(SharedString, Option<Saida>, bool)> =
            vec![("Padrão do Windows".into(), None, self.saida.is_none())];
        for s in &self.saidas {
            let acesa = self.saida.as_ref().is_some_and(|e| e.id == s.id);
            saidas.push((s.nome.clone().into(), Some(s.clone()), acesa));
        }
        // A escolhida continua na lista mesmo desligada, para dar para ver o que está valendo.
        if let Some(s) = &self.saida
            && !self.saidas.iter().any(|x| x.id == s.id)
        {
            saidas.push((format!("{} (desligada)", s.nome).into(), Some(s.clone()), true));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(div().h(px(1.)).bg(branco(0.08)))
            .child(div().text_size(px(13.)).child("Volume igual entre as músicas"))
            .child(div().flex().flex_wrap().gap(px(6.)).children(NIVEIS.map(|(id, nome, nivel)| {
                pilula(id, nome, self.nivel == nivel)
                    .on_click(cx.listener(move |este, _, _, cx| este.mudar_nivel(nivel, cx)))
            })))
            .child(div().h(px(1.)).mt(px(3.)).bg(branco(0.08)))
            .child(div().text_size(px(13.)).child("Saída de som"))
            .child(div().flex().flex_col().children(saidas.into_iter().enumerate().map(|(n, (nome, saida, acesa))| {
                div()
                    .id(("saida", n))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(10.))
                    .h(px(30.))
                    .px(px(10.))
                    .rounded(px(9.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(branco(if acesa { 0.96 } else { 0.68 }))
                    .when(acesa, |d| d.bg(branco(0.09)).font_weight(FontWeight::MEDIUM))
                    .hover(|s| s.bg(branco(0.12)))
                    .child(div().flex_1().min_w_0().truncate().child(nome))
                    .when(acesa, |d| d.child(icone("certo", 14., branco(0.9))))
                    .on_click(cx.listener(move |este, _, _, cx| este.mudar_saida(saida.clone(), cx)))
            })))
            .into_any_element()
    }

    pub fn caixa_playlists(&self, altura: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let escolha = self.biblioteca.escolha.as_ref()?;
        let quantas = self.biblioteca.minhas_playlists().count();
        let lendo = self.biblioteca.eu == Eu::Lendo || (self.biblioteca.carregando && quantas == 0);
        let corpo = if self.biblioteca.acesso == Acesso::Entrando {
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.))
                .child(recado("Aceite no navegador que abriu e volte para cá."))
                .child(
                    self.botao_texto("p-desistir", "Cancelar")
                        .on_click(cx.listener(|este, _, _, cx| este.desistir_login(cx))),
                )
                .into_any_element()
        } else if escolha.falta_liberar {
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.))
                .child(recado(
                    "Falta você deixar o ByTune mexer nas suas playlists. É um clique na página do Spotify, uma vez só.",
                ))
                .child(
                    self.botao_forte("p-liberar", "Liberar no Spotify")
                        .on_click(cx.listener(|este, _, _, cx| este.liberar(cx))),
                )
                .into_any_element()
        } else if lendo {
            recado("Lendo suas playlists…").into_any_element()
        } else if quantas == 0 && self.biblioteca.eu == Eu::NaoSei {
            // O motivo aparece logo abaixo.
            div().into_any_element()
        } else if quantas == 0 {
            recado("Você não tem playlists suas. Crie uma no Spotify e clique em Atualizar, nos ajustes.")
                .into_any_element()
        } else {
            uniform_list(
                "minhas-playlists",
                quantas,
                cx.processor(|este, visiveis: Range<usize>, _, cx| {
                    este.ver_escolha(visiveis.clone(), cx);
                    let lista = este.biblioteca.minhas_playlists().skip(visiveis.start).take(visiveis.len());
                    lista.enumerate().map(|(n, c)| este.linha_escolha(visiveis.start + n, c, cx)).collect::<Vec<_>>()
                }),
            )
            // Em janela baixa cabem menos linhas; o resto aparece rolando.
            .h(px(ALTURA_LINHA * (quantas as f32).min(LINHAS_DA_LISTA)).min(px((altura - 260.).max(ALTURA_LINHA))))
            .into_any_element()
        };
        let caixa = quadro("caixa-playlists", 360.)
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(titulo("Pôr numa playlist", 16.))
            .child(
                div()
                    .flex()
                    .child(duas_linhas(escolha.musica.titulo.clone(), escolha.musica.artista.clone(), branco(0.9))),
            )
            .child(div().h(px(1.)).bg(branco(0.08)))
            .child(corpo)
            .children(escolha.recado.clone().map(recado));
        Some(
            div().size_full().flex().items_center().justify_center().pb(px(60.)).child(caixa).into_any_element(),
        )
    }

    fn linha_escolha(&self, n: usize, c: &Colecao, cx: &mut Context<Self>) -> AnyElement {
        let uri = c.uri.clone();
        let enviando = self.biblioteca.escolha.as_ref().is_some_and(|e| e.enviando.as_ref() == Some(&c.uri));
        let descricao = if enviando { "Colocando…".into() } else { c.descricao.clone() };
        div()
            .id(("escolha", n))
            .w_full()
            .h(px(ALTURA_LINHA))
            .flex()
            .items_center()
            .gap(px(11.))
            .px(px(6.))
            .rounded(px(11.))
            .cursor_pointer()
            .hover(|s| s.bg(branco(0.08)))
            .child(self.capa_de(c.capa_pequena.as_ref(), 42.))
            .child(duas_linhas(c.nome.clone(), descricao, branco(0.92)))
            .on_click(cx.listener(move |este, _, _, cx| este.por_na_playlist(uri.clone(), cx)))
            .into_any_element()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn contagem_arredonda_para_cima() {
        assert_eq!(contagem(Duration::ZERO), "0:00");
        assert_eq!(contagem(Duration::from_millis(1)), "0:01");
        assert_eq!(contagem(Duration::from_secs(15 * 60)), "15:00");
        assert_eq!(contagem(Duration::from_secs(90 * 60)), "1:30:00");
    }
}
