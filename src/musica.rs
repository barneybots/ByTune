//! O que a interface mostra de uma música, venha ela do Soloist ou da demonstração.

use gpui::SharedString;

use crate::{
    dados::{ALBUNS, FAIXAS},
    soloist::Entidade,
};

/// Enquanto o Soloist não manda o nome.
pub const SEM_NOME: &str = "Sem nome ainda";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Musica {
    pub uri: SharedString,
    pub titulo: SharedString,
    pub artista: SharedString,
    /// Endereço e nome do primeiro artista, para abrir a página dele.
    pub autor: Option<(SharedString, SharedString)>,
    pub album: SharedString,
    pub segundos: f32,
    pub capa_pequena: Option<SharedString>,
    pub capa_grande: Option<SharedString>,
}

impl Musica {
    /// `None` quando o Soloist diz que não há nada carregado.
    pub fn do_soloist(e: Entidade) -> Option<Self> {
        if e.uri.is_empty() {
            return None;
        }
        let d = e.decorations;
        let capa = |ordem: [&str; 4]| {
            ordem
                .iter()
                .find_map(|t| d.visual_identity.cover.iter().find(|c| c.size == *t && !c.url.is_empty()))
                .map(|c| SharedString::from(c.url.clone()))
        };
        let artistas: Vec<&str> = d
            .creators
            .iter()
            .map(|c| c.entity.decorations.identity.name.as_str())
            .filter(|n| !n.is_empty())
            .collect();
        let autor = d
            .creators
            .first()
            .filter(|c| c.entity.uri.starts_with("spotify:artist:"))
            .map(|c| (c.entity.uri.clone().into(), c.entity.decorations.identity.name.clone().into()));
        let titulo = if d.identity.name.is_empty() { SEM_NOME.into() } else { d.identity.name.clone() };
        Some(Self {
            titulo: titulo.into(),
            artista: artistas.join(", ").into(),
            autor,
            album: d
                .parent
                .as_ref()
                .map(|p| p.entity.decorations.identity.name.clone())
                .unwrap_or_default()
                .into(),
            segundos: (d.playback.duration_ms / 1000.) as f32,
            capa_pequena: capa(["small", "default", "large", "xlarge"]),
            capa_grande: capa(["default", "large", "xlarge", "small"]),
            uri: e.uri.into(),
        })
    }

    /// Página da música no site do Spotify.
    pub fn link(&self) -> Option<String> {
        let (tipo, id) = self.uri.strip_prefix("spotify:")?.split_once(':')?;
        let limpo = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric());
        (limpo(tipo) && limpo(id)).then(|| format!("https://open.spotify.com/{tipo}/{id}"))
    }

    pub fn da_demo(faixa: usize) -> Self {
        let f = &FAIXAS[faixa];
        let album = &ALBUNS[f.album];
        let capa = Some(SharedString::from(format!("demo:{}", f.album)));
        Self {
            uri: format!("demo:{faixa}").into(),
            titulo: f.titulo.into(),
            artista: album.artista.into(),
            autor: None,
            album: album.titulo.into(),
            segundos: f.segundos as f32,
            capa_pequena: capa.clone(),
            capa_grande: capa,
        }
    }
}

/// De onde a música está saindo: playlist, álbum, artista.
#[derive(Clone, Debug, PartialEq)]
pub struct Origem {
    pub uri: SharedString,
    pub tipo: &'static str,
    pub nome: SharedString,
}

impl Origem {
    pub fn do_soloist(e: &Entidade) -> Option<Self> {
        let nome = &e.decorations.identity.name;
        if nome.is_empty() {
            return None;
        }
        let tipo = match e.entity_type.as_str() {
            "playlist" => "Da playlist",
            "album" => "Do álbum",
            "artist" => "Do artista",
            "show" => "Do podcast",
            _ => "De",
        };
        Some(Self { uri: e.uri.clone().into(), tipo, nome: nome.clone().into() })
    }
}

pub fn nome_da_qualidade(tier: &str) -> Option<&'static str> {
    Some(match tier {
        "low" => "Qualidade baixa",
        "normal" => "Qualidade normal",
        "high" => "Qualidade alta",
        "very_high" => "Qualidade muito alta",
        "lossless" => "Sem perdas",
        _ => return None,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn entidade(json: &str) -> Entidade {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn junta_artistas_e_escolhe_capas() {
        let m = Musica::do_soloist(entidade(
            r#"{"uri":"spotify:track:a","decorations":{"identity":{"name":"loser club"},
            "creators":[{"entity":{"decorations":{"identity":{"name":"wifiskeleton"}}}},
                        {"entity":{"decorations":{"identity":{"name":"aeter"}}}}],
            "visual_identity":{"cover":[{"url":"https://p","size":"small"},{"url":"https://g","size":"large"}]},
            "playback":{"duration_ms":81000}}}"#,
        ))
        .unwrap();
        assert_eq!(m.artista, "wifiskeleton, aeter");
        assert_eq!(m.capa_pequena.as_deref().unwrap(), "https://p");
        assert_eq!(m.capa_grande.as_deref().unwrap(), "https://g");
        assert_eq!(m.segundos, 81.);
        assert_eq!(m.link().unwrap(), "https://open.spotify.com/track/a");
    }

    #[test]
    fn sem_uri_e_nada_e_sem_nome_nao_quebra() {
        assert!(Musica::do_soloist(entidade("{}")).is_none());
        let m = Musica::do_soloist(entidade(r#"{"uri":"spotify:track:a"}"#)).unwrap();
        assert_eq!(m.titulo, "Sem nome ainda");
        assert!(m.capa_grande.is_none());
    }
}
