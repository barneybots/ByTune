//! Campo de busca. O cursor fica sempre no fim; o que importa aqui é aceitar acentos e teclas
//! mortas do teclado brasileiro, que chegam pelo sistema de entrada de texto do Windows.

use std::ops::Range;

use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window};

use crate::estado::{ByTune, Pagina};

fn utf16(texto: &str) -> usize {
    texto.encode_utf16().count()
}

fn byte_de_utf16(texto: &str, alvo: usize) -> usize {
    let mut contados = 0;
    for (byte, c) in texto.char_indices() {
        if contados >= alvo {
            return byte;
        }
        contados += c.len_utf16();
    }
    texto.len()
}

impl ByTune {
    fn trocar_texto(&mut self, texto: &str, marcar: bool, cx: &mut Context<Self>) {
        // Um acento em composição é substituído pela letra pronta.
        if let Some(inicio) = self.marcado_desde.take() {
            self.busca.truncate(inicio);
        }
        let inicio = self.busca.len();
        self.busca.extend(texto.chars().filter(|c| !c.is_control()));
        if marcar && self.busca.len() > inicio {
            self.marcado_desde = Some(inicio);
        }
        self.ir(Pagina::Busca, cx);
        self.digitou_busca(cx);
        cx.notify();
    }

    pub fn colar_busca(&mut self, cx: &mut Context<Self>) {
        if let Some(texto) = cx.read_from_clipboard().and_then(|c| c.text()) {
            let linha: String = texto.lines().next().unwrap_or_default().chars().take(200).collect();
            self.trocar_texto(&linha, false, cx);
        }
    }

    pub fn apagar_letra(&mut self, tudo: bool, cx: &mut Context<Self>) {
        self.marcado_desde = None;
        if tudo {
            self.busca.clear();
        } else {
            self.busca.pop();
        }
        self.digitou_busca(cx);
        cx.notify();
    }
}

impl EntityInputHandler for ByTune {
    fn text_for_range(
        &mut self,
        faixa: Range<usize>,
        ajustada: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let inicio = byte_de_utf16(&self.busca, faixa.start);
        let fim = byte_de_utf16(&self.busca, faixa.end).max(inicio);
        *ajustada = Some(utf16(&self.busca[..inicio])..utf16(&self.busca[..fim]));
        Some(self.busca[inicio..fim].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let fim = utf16(&self.busca);
        Some(UTF16Selection { range: fim..fim, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marcado_desde
            .map(|inicio| utf16(&self.busca[..inicio])..utf16(&self.busca))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marcado_desde = None;
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        texto: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.trocar_texto(texto, false, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        texto: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.trocar_texto(texto, true, cx);
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        area: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(area)
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(utf16(&self.busca))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn converte_posicoes_com_acento_e_emoji() {
        let texto = "aé🎵b";
        assert_eq!(byte_de_utf16(texto, 0), 0);
        assert_eq!(byte_de_utf16(texto, 2), 3);
        assert_eq!(byte_de_utf16(texto, 4), 7);
        assert_eq!(byte_de_utf16(texto, 99), texto.len());
    }
}
