//! Timer para dormir: pausa a música depois de um tempo ou quando a de agora acabar.

use std::time::{Duration, Instant};

use gpui::{Context, Task};

use crate::estado::{ByTune, Caixa};

pub const MINUTOS: [(&str, &str, u64); 5] =
    [("t-15", "15 min", 15), ("t-30", "30 min", 30), ("t-45", "45 min", 45), ("t-60", "1 hora", 60), ("t-90", "1h30", 90)];

/// Pausa um pouco antes do fim, para a próxima música não chegar a soar.
const SOBRA: f32 = 0.6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Quando {
    Em { minutos: u64, hora: Instant },
    NoFimDaMusica,
}

#[derive(Default)]
pub struct Dormir {
    pub quando: Option<Quando>,
    contagem: Option<Task<()>>,
}

impl Dormir {
    pub fn falta(&self) -> Option<Duration> {
        match self.quando? {
            Quando::Em { hora, .. } => Some(hora.saturating_duration_since(Instant::now())),
            Quando::NoFimDaMusica => None,
        }
    }
}

fn chegou_ao_fim(segundos: f32, duracao: f32) -> bool {
    duracao > SOBRA && segundos >= duracao - SOBRA
}

impl ByTune {
    pub fn dormir_em(&mut self, minutos: u64, cx: &mut Context<Self>) {
        self.dormir.quando = Some(Quando::Em { minutos, hora: Instant::now() + Duration::from_secs(minutos * 60) });
        self.dormir.contagem = Some(cx.spawn(async move |este, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if !matches!(este.update(cx, |este, cx| este.passou_um_segundo(cx)), Ok(true)) {
                    return;
                }
            }
        }));
        cx.notify();
    }

    pub fn dormir_no_fim(&mut self, cx: &mut Context<Self>) {
        if self.atual.is_none() {
            self.avisar("Toque uma música primeiro.", cx);
            return;
        }
        self.dormir = Dormir { quando: Some(Quando::NoFimDaMusica), contagem: None };
        cx.notify();
    }

    pub fn cancelar_dormir(&mut self, cx: &mut Context<Self>) {
        self.dormir = Dormir::default();
        cx.notify();
    }

    /// Devolve se a contagem continua.
    fn passou_um_segundo(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(falta) = self.dormir.falta() else { return false };
        // Trocando o equalizador, a música ainda vai voltar; espera ela voltar para pausar.
        if !falta.is_zero() || self.trocando_som {
            if self.caixa == Some(Caixa::Dormir) && !self.escondida {
                cx.notify();
            }
            return true;
        }
        self.adormecer(cx);
        false
    }

    /// Chamada enquanto a música anda, para o "no fim desta música".
    pub fn conferir_dormir(&mut self, segundos: f32, cx: &mut Context<Self>) {
        if self.dormir.quando == Some(Quando::NoFimDaMusica) && chegou_ao_fim(segundos, self.duracao()) {
            self.adormecer(cx);
        }
    }

    fn adormecer(&mut self, cx: &mut Context<Self>) {
        self.dormir.quando = None;
        if self.tocando {
            self.tocar(false, cx);
            self.avisar("O timer acabou e a música foi pausada.", cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fim_da_musica_so_perto_do_fim() {
        assert!(!chegou_ao_fim(0., 200.));
        assert!(!chegou_ao_fim(199.3, 200.));
        assert!(chegou_ao_fim(199.5, 200.));
        // Sem a duração ainda, não pode pausar logo no começo.
        assert!(!chegou_ao_fim(0., 0.));
    }

    #[test]
    fn falta_para_em_zero() {
        let ja = Dormir { quando: Some(Quando::Em { minutos: 1, hora: Instant::now() }), contagem: None };
        assert_eq!(ja.falta(), Some(Duration::ZERO));
        assert_eq!(Dormir::default().falta(), None);
    }
}
