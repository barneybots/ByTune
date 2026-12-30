//! Capas reais: baixa, decodifica, tira a cor de destaque e solta da memória quando saem da tela.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, OnceLock},
    time::Duration,
};

use anyhow::{Result, ensure};
use gpui::{Hsla, RenderImage, SharedString, hsla};
use image::{Frame, RgbaImage};

const MAXIMO_BYTES: u64 = 4 * 1024 * 1024;
const JUNTAS: usize = 4;

pub struct Capa {
    pub imagem: Arc<RenderImage>,
    pub cor: Hsla,
}

#[derive(Default)]
pub struct Capas {
    prontas: HashMap<SharedString, Capa>,
    falhas: HashSet<SharedString>,
    baixando: HashSet<SharedString>,
    espera: VecDeque<SharedString>,
}

impl Capas {
    pub fn pegar(&self, url: &str) -> Option<&Capa> {
        self.prontas.get(url)
    }

    /// Passa a guardar só as capas de `precisa`, em ordem de prioridade. Devolve as que saíram,
    /// para liberar da placa de vídeo.
    pub fn manter(&mut self, precisa: Vec<SharedString>) -> Vec<Arc<RenderImage>> {
        let conjunto: HashSet<&SharedString> = precisa.iter().collect();
        self.falhas.retain(|url| conjunto.contains(url));
        let sobrando: Vec<SharedString> =
            self.prontas.keys().filter(|url| !conjunto.contains(url)).cloned().collect();
        let soltas = sobrando
            .iter()
            .filter_map(|url| self.prontas.remove(url))
            .map(|capa| capa.imagem)
            .collect();
        let mut vistas = HashSet::new();
        self.espera = precisa
            .into_iter()
            .filter(|url| {
                !self.prontas.contains_key(url)
                    && !self.falhas.contains(url)
                    && !self.baixando.contains(url)
                    && vistas.insert(url.clone())
            })
            .collect();
        soltas
    }

    /// Próxima capa a baixar, respeitando o limite de downloads ao mesmo tempo.
    pub fn proxima(&mut self) -> Option<SharedString> {
        if self.baixando.len() >= JUNTAS {
            return None;
        }
        let url = self.espera.pop_front()?;
        self.baixando.insert(url.clone());
        Some(url)
    }

    pub fn chegou(&mut self, url: SharedString, capa: Result<Capa>) {
        self.baixando.remove(&url);
        match capa {
            Ok(capa) => {
                self.prontas.insert(url, capa);
            }
            Err(erro) => {
                eprintln!("capa não carregou: {erro}");
                self.falhas.insert(url);
            }
        }
    }
}

/// Usa o TLS do próprio Windows, sem embutir outro no executável.
pub fn tls() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build()
}

/// O endereço pode terminar em `#160`: a capa é reduzida para caber nesse lado antes de ir para
/// a memória. Capa de playlist costuma vir com 640 px mesmo quando a tela mostra 42.
pub fn baixar(url: &str) -> Result<Capa> {
    let (url, lado) = match url.split_once('#') {
        Some((url, lado)) => (url, lado.parse().ok()),
        None => (url, None),
    };
    ensure!(url.starts_with("https://"), "endereço de capa inesperado");
    static AGENTE: OnceLock<ureq::Agent> = OnceLock::new();
    let agente = AGENTE.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .tls_config(tls())
            .build()
            .into()
    });
    let bytes = agente.get(url).call()?.body_mut().with_config().limit(MAXIMO_BYTES).read_to_vec()?;
    abrir(&bytes, lado)
}

fn abrir(bytes: &[u8], lado: Option<u32>) -> Result<Capa> {
    let mut imagem = image::load_from_memory(bytes)?;
    if let Some(lado) = lado.filter(|&l| l > 0 && imagem.width().max(imagem.height()) > l) {
        // Mantém a proporção: a capa nunca é cortada.
        imagem = imagem.resize(lado, lado, image::imageops::FilterType::Triangle);
    }
    let mut pixels = imagem.into_rgba8();
    let cor = destaque(&pixels);
    // A GPUI espera azul e vermelho trocados.
    for p in pixels.pixels_mut() {
        p.0.swap(0, 2);
    }
    Ok(Capa { imagem: Arc::new(RenderImage::new(vec![Frame::new(pixels)])), cor })
}

/// Cor mais viva e presente da capa, clareada para dar leitura sobre o vidro preto.
/// Capas sem cor viram quase branco.
fn destaque(pixels: &RgbaImage) -> Hsla {
    const FATIAS: usize = 18;
    let passo = (pixels.width().max(pixels.height()) / 48).max(1) as usize;
    let mut peso = [0f32; FATIAS];
    let mut soma = [(0f32, 0f32); FATIAS];
    let mut vistos = 0f32;
    for y in (0..pixels.height()).step_by(passo) {
        for x in (0..pixels.width()).step_by(passo) {
            let [r, g, b, _] = pixels.get_pixel(x, y).0.map(|c| c as f32 / 255.);
            let (maior, menor) = (r.max(g).max(b), r.min(g).min(b));
            let croma = maior - menor;
            vistos += 1.;
            if croma < 0.08 {
                continue;
            }
            let matiz = if maior == r {
                ((g - b) / croma).rem_euclid(6.)
            } else if maior == g {
                (b - r) / croma + 2.
            } else {
                (r - g) / croma + 4.
            } / 6.;
            let fatia = ((matiz * FATIAS as f32) as usize).min(FATIAS - 1);
            let p = croma * croma;
            peso[fatia] += p;
            soma[fatia].0 += matiz * p;
            soma[fatia].1 += croma / maior * p;
        }
    }
    let melhor = (0..FATIAS).max_by(|&a, &b| peso[a].total_cmp(&peso[b])).unwrap_or(0);
    if vistos == 0. || peso[melhor] / vistos < 0.004 {
        return hsla(0., 0., 0.9, 1.);
    }
    let p = peso[melhor];
    hsla(soma[melhor].0 / p, (soma[melhor].1 / p).clamp(0.35, 0.9), 0.74, 1.)
}

#[cfg(test)]
mod testes {
    use super::*;
    use image::Rgba;

    #[test]
    fn destaque_acha_a_cor_viva_e_nao_o_fundo() {
        let mut capa = RgbaImage::from_pixel(96, 96, Rgba([20, 20, 22, 255]));
        for y in 0..40 {
            for x in 0..40 {
                capa.put_pixel(x, y, Rgba([20, 60, 230, 255]));
            }
        }
        let cor = destaque(&capa);
        assert!((0.58..0.70).contains(&cor.h), "matiz {}", cor.h);
        assert!(cor.l > 0.7);
    }

    #[test]
    fn capa_cinza_vira_quase_branco() {
        let cor = destaque(&RgbaImage::from_pixel(64, 64, Rgba([120, 121, 120, 255])));
        assert_eq!((cor.s, cor.l), (0., 0.9));
    }

    #[test]
    fn guarda_so_o_que_precisa_e_limita_downloads() {
        let url = |n: usize| SharedString::from(format!("https://x/{n}"));
        let mut capas = Capas::default();
        capas.manter((0..10).map(url).collect());
        let indo: Vec<_> = std::iter::from_fn(|| capas.proxima()).collect();
        assert_eq!(indo.len(), JUNTAS);
        capas.chegou(url(0), abrir(include_bytes!("../assets/capas/p1.jpg"), None));
        assert!(capas.pegar("https://x/0").is_some());
        assert_eq!(capas.manter(vec![url(5)]).len(), 1);
        assert!(capas.pegar("https://x/0").is_none());
    }

    #[test]
    fn reduz_sem_cortar_e_nunca_aumenta() {
        let bytes = include_bytes!("../assets/capas/c1.jpg");
        let lado = |l| abrir(bytes, l).unwrap().imagem.size(0).width.0;
        assert_eq!((lado(Some(88)), lado(Some(900)), lado(None)), (88, 320, 320));
    }

    #[test]
    fn recusa_endereco_que_nao_e_https() {
        assert!(baixar("file:///c:/segredo").is_err());
    }
}
