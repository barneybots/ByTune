//! A página da letra. De propósito ela não mostra capa nem outra coisa do Spotify junto da letra.

use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};

use crate::{
    estado::ByTune,
    letra::Letra,
    telas::{TITULO, botao_base, branco, titulo},
};

impl ByTune {
    pub fn pagina_letra(&self, cx: &mut Context<Self>) -> AnyElement {
        let corpo = match (&self.atual, &self.painel.letra) {
            (None, _) => recado("Nada tocando", "Toque uma música para ver a letra dela.", None),
            (_, Letra::Buscando) => recado("Procurando a letra…", "", None),
            (_, Letra::Instrumental) => recado("Instrumental", "Esta música não tem letra.", None),
            (_, Letra::NaoAchei) => recado("Não achei a letra", "Ninguém mandou a letra desta música ainda.", None),
            (_, Letra::Falhou(motivo)) => {
                let tentar = botao_base("l-tentar", "Tentar de novo")
                    .hover(|s| s.bg(branco(0.1)))
                    .on_click(cx.listener(|este, _, _, cx| este.tentar_letra(cx)));
                recado("A letra não veio", motivo, Some(tentar.into_any_element()))
            }
            (_, Letra::Parada(linhas)) => div()
                .id("letra-parada")
                .track_scroll(&self.painel.rolagem)
                .size_full()
                .overflow_y_scroll()
                .px(px(40.))
                .pt(px(8.))
                .pb(px(60.))
                .children(linhas.iter().map(|texto| {
                    div().min_h(px(16.)).py(px(3.)).text_size(px(18.)).line_height(px(26.)).text_color(branco(0.86)).child(texto.clone())
                }))
                .into_any_element(),
            (_, Letra::NoTempo(linhas)) => {
                let atual = self.painel.linha;
                let ultima = linhas.len().saturating_sub(1);
                div()
                    .id("letra")
                    .track_scroll(&self.painel.rolagem)
                    .size_full()
                    .overflow_y_scroll()
                    .on_scroll(cx.listener(|este, _, _, _| este.rolou_letra()))
                    .px(px(30.))
                    .children(linhas.iter().enumerate().map(|(n, linha)| {
                        let agora = atual == Some(n);
                        let passou = atual.is_some_and(|a| n < a);
                        let texto = if linha.texto.is_empty() { SharedString::from("♪") } else { linha.texto.clone() };
                        div()
                            .id(("linha", n))
                            .px(px(12.))
                            .py(px(8.))
                            // Folga para a primeira e a última linha também chegarem perto do meio.
                            .when(n == 0, |d| d.mt(px(90.)))
                            .when(n == ultima, |d| d.mb(px(260.)))
                            .rounded(px(12.))
                            .cursor_pointer()
                            .font_family(TITULO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(27.))
                            .line_height(px(35.))
                            .text_color(branco(if agora { 1. } else if passou { 0.26 } else { 0.44 }))
                            .hover(|s| s.text_color(branco(0.8)))
                            .on_click(cx.listener(move |este, _, _, cx| este.tocar_da_linha(n, cx)))
                            .child(texto)
                    }))
                    .into_any_element()
            }
        };
        let aviso = match &self.painel.letra {
            Letra::Parada(_) if self.atual.is_some() => "Sem os tempos: esta não acompanha a música · LRCLIB",
            _ => "Letras do LRCLIB",
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .px(px(42.))
                    .pt(px(20.))
                    .pb(px(12.))
                    .child(titulo("Letra", 17.))
                    .child(div().text_size(px(12.)).text_color(branco(0.45)).child(aviso)),
            )
            .child(div().flex_1().min_h_0().child(corpo))
            .into_any_element()
    }
}

fn recado(nome: &'static str, texto: &'static str, botao: Option<AnyElement>) -> AnyElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .pb(px(60.))
        .child(titulo(nome, 21.))
        .child(div().text_size(px(13.5)).text_color(branco(0.6)).child(texto))
        .children(botao)
        .into_any_element()
}
