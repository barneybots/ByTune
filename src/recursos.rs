//! Ícones, fontes e capas embutidos no executável.

use std::{borrow::Cow, sync::Arc};

use gpui::{AssetSource, Image, ImageFormat, SharedString};

pub struct Recursos;

macro_rules! icones {
    ($($nome:literal),* $(,)?) => {
        fn icone(caminho: &str) -> Option<&'static [u8]> {
            match caminho {
                $(concat!("icones/", $nome, ".svg") =>
                    Some(include_bytes!(concat!("../assets/icones/", $nome, ".svg"))),)*
                _ => None,
            }
        }
    };
}

icones!(
    "tocar", "pausar", "proxima", "anterior", "aleatorio", "repetir", "repetir1", "coracao",
    "coracao-cheio", "inicio", "buscar", "fila", "volume", "mudo", "mini", "ampliar", "ajustes",
    "voltar", "fechar", "minimizar", "maximizar", "relogio", "marca", "mais", "equalizador", "letra",
    "dormir", "playlist", "certo",
);

impl AssetSource for Recursos {
    fn load(&self, caminho: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        // Os logos do Spotify são os arquivos oficiais, sem nenhuma mudança.
        let bytes = match caminho {
            "spotify/logo.svg" => {
                Some(include_bytes!("../assets/spotify/Full_Logo_White_RGB.svg").as_slice())
            }
            "spotify/icone.svg" => {
                Some(include_bytes!("../assets/spotify/Primary_Logo_White_RGB.svg").as_slice())
            }
            _ => icone(caminho),
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _caminho: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub fn fontes() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(include_bytes!("../assets/fontes/SpaceGrotesk-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fontes/SpaceGrotesk-SemiBold.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fontes/SpaceGrotesk-Bold.ttf")),
    ]
}

macro_rules! capas {
    ($letra:literal, $($n:literal),*) => {
        [$(include_bytes!(concat!("../assets/capas/", $letra, $n, ".jpg")) as &[u8]),*]
    };
}

fn imagens(arquivos: [&'static [u8]; 12]) -> Vec<Arc<Image>> {
    arquivos
        .into_iter()
        .map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes.to_vec())))
        .collect()
}

/// Capas de 320 px, para os tamanhos grandes.
pub fn capas() -> Vec<Arc<Image>> {
    imagens(capas!("c", 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12))
}

/// Capas de 80 px, para listas: não serrilham e gastam bem menos memória.
pub fn miniaturas() -> Vec<Arc<Image>> {
    imagens(capas!("p", 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12))
}
