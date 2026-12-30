//! Dados da demonstração (`--demo`). Artistas, álbuns e músicas são inventados.

pub struct Album {
    pub titulo: &'static str,
    pub artista: &'static str,
    pub ano: u16,
    /// Cor de destaque, já clara o bastante para ler sobre o vidro escuro.
    pub cor: u32,
}

pub struct Faixa {
    pub titulo: &'static str,
    pub album: usize,
    pub segundos: u32,
}

pub struct Playlist {
    pub nome: &'static str,
    pub descricao: &'static str,
    pub capa: usize,
    pub faixas: &'static [usize],
}

const fn album(titulo: &'static str, artista: &'static str, ano: u16, cor: u32) -> Album {
    Album { titulo, artista, ano, cor }
}

const fn faixa(titulo: &'static str, album: usize, segundos: u32) -> Faixa {
    Faixa { titulo, album, segundos }
}

/// O álbum `n` usa a capa `n`.
pub const ALBUNS: [Album; 12] = [
    album("Sol de Fita", "Marina Volt", 2024, 0xff9a6b),
    album("Maré Baixa", "Cais Norte", 2025, 0x7fe3f5),
    album("Meio a Meio", "Trio Compasso", 2019, 0xf0674f),
    album("Neon Quente", "Lia Prisma", 2026, 0xc58bff),
    album("33 Rotações", "Sala Escura", 2021, 0xe4e4e8),
    album("Serra", "Bento Araucária", 2023, 0xa9dd8c),
    album("Ponto a Ponto", "Os Botões", 2022, 0xffd84d),
    album("Triângulo", "Código Rubro", 2025, 0xff7a68),
    album("Altitude", "Inverno Lento", 2020, 0xb4cbea),
    album("Flor de Maio", "Rosa Abissal", 2024, 0xf9a8b6),
    album("Pico de Sinal", "Dj Medidor", 2026, 0xd8ff5c),
    album("Eclipse Parcial", "Noite Fria", 2023, 0xa7b2ff),
];

pub const FAIXAS: [Faixa; 36] = [
    faixa("Fim de Tarde", 0, 214),
    faixa("Fita K7", 0, 187),
    faixa("Asfalto Dourado", 0, 243),
    faixa("Onda Curta", 1, 201),
    faixa("Farol", 1, 268),
    faixa("Sal na Janela", 1, 176),
    faixa("Meio a Meio", 2, 232),
    faixa("Contratempo", 2, 195),
    faixa("Vermelho e Preto", 2, 221),
    faixa("Neon Quente", 3, 209),
    faixa("Pista Vazia", 3, 254),
    faixa("Batom Violeta", 3, 183),
    faixa("Agulha", 4, 301),
    faixa("Lado B", 4, 226),
    faixa("Chiado Bom", 4, 198),
    faixa("Estrada de Terra", 5, 247),
    faixa("Neblina", 5, 219),
    faixa("Pinhão", 5, 164),
    faixa("Bolinha", 6, 152),
    faixa("Amarelo Ovo", 6, 178),
    faixa("Costura", 6, 205),
    faixa("Alerta", 7, 193),
    faixa("Vértice", 7, 237),
    faixa("Código Rubro", 7, 211),
    faixa("Ar Rarefeito", 8, 288),
    faixa("Degelo", 8, 262),
    faixa("Cume", 8, 319),
    faixa("Pétala", 9, 189),
    faixa("Flor de Maio", 9, 224),
    faixa("Jardim Submerso", 9, 256),
    faixa("Pico de Sinal", 10, 171),
    faixa("Grave", 10, 203),
    faixa("Sobe o Volume", 10, 196),
    faixa("Penumbra", 11, 274),
    faixa("Eclipse Parcial", 11, 241),
    faixa("Lua Minguante", 11, 230),
];

pub const PLAYLISTS: [Playlist; 8] = [
    Playlist {
        nome: "Madrugada codando",
        descricao: "Sem letra alta, sem pressa",
        capa: 11,
        faixas: &[33, 12, 24, 4, 34, 14, 25, 9, 35, 16, 13, 3, 26, 5],
    },
    Playlist {
        nome: "Ranked sem tilt",
        descricao: "Grave e foco",
        capa: 7,
        faixas: &[23, 30, 21, 10, 31, 22, 8, 32, 9, 7, 11],
    },
    Playlist {
        nome: "Estrada",
        descricao: "Vidro aberto e volume no 80",
        capa: 0,
        faixas: &[2, 15, 0, 4, 19, 1, 16, 28, 6, 20],
    },
    Playlist {
        nome: "Edits",
        descricao: "Batida que casa com corte",
        capa: 3,
        faixas: &[9, 30, 11, 32, 22, 10, 21, 31],
    },
    Playlist {
        nome: "Domingo devagar",
        descricao: "Café, janela e nada marcado",
        capa: 9,
        faixas: &[27, 5, 17, 28, 14, 29, 0, 25, 3],
    },
    Playlist {
        nome: "Achados da madrugada",
        descricao: "O que apareceu às três da manhã",
        capa: 6,
        faixas: &[18, 7, 32, 20, 13, 23, 19, 6],
    },
    Playlist {
        nome: "Frio",
        descricao: "Para dias de moletom",
        capa: 8,
        faixas: &[24, 25, 26, 33, 35, 16, 12],
    },
    Playlist {
        nome: "Só vinil",
        descricao: "Chiado incluso",
        capa: 4,
        faixas: &[12, 13, 14, 6, 7, 8, 1],
    },
];

/// Quantas linhas a página Curtidas mostra. É alto de propósito, para testar a rolagem.
pub const TOTAL_CURTIDAS: usize = 1200;

/// Música que aparece na linha `n` das Curtidas.
pub fn curtida(n: usize) -> usize {
    (n * 7 + n / FAIXAS.len()) % FAIXAS.len()
}

pub fn faixas_do_album(album: usize) -> Vec<usize> {
    (0..FAIXAS.len()).filter(|&f| FAIXAS[f].album == album).collect()
}

/// Minúsculas e sem acento, para "mare" achar "Maré".
pub fn normalizar(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            outro => outro,
        })
        .collect()
}

pub fn buscar(texto: &str) -> Vec<usize> {
    let alvo = normalizar(texto.trim());
    if alvo.is_empty() {
        return Vec::new();
    }
    (0..FAIXAS.len())
        .filter(|&f| {
            let album = &ALBUNS[FAIXAS[f].album];
            [FAIXAS[f].titulo, album.titulo, album.artista]
                .iter()
                .any(|campo| normalizar(campo).contains(&alvo))
        })
        .collect()
}

pub fn tempo(segundos: u32) -> String {
    format!("{}:{:02}", segundos / 60, segundos % 60)
}

/// Número com ponto de milhar: 1200 vira "1.200".
pub fn milhar(n: usize) -> String {
    let digitos = n.to_string();
    let mut saida = String::new();
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i) % 3 == 0 {
            saida.push('.');
        }
        saida.push(c);
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn busca_ignora_acento_e_maiuscula() {
        assert_eq!(buscar("MARE baixa"), faixas_do_album(1));
        assert!(buscar("   ").is_empty());
        assert!(buscar("nada disso existe").is_empty());
    }

    #[test]
    fn indices_dos_dados_existem() {
        assert!(FAIXAS.iter().all(|f| f.album < ALBUNS.len()));
        for p in &PLAYLISTS {
            assert!(p.capa < ALBUNS.len() && p.faixas.iter().all(|&f| f < FAIXAS.len()));
        }
        assert!((0..TOTAL_CURTIDAS).all(|n| curtida(n) < FAIXAS.len()));
    }

    #[test]
    fn tempo_tem_dois_digitos() {
        assert_eq!(tempo(65), "1:05");
        assert_eq!(tempo(600), "10:00");
    }

    #[test]
    fn milhar_poe_ponto_no_lugar_certo() {
        assert_eq!(milhar(8), "8");
        assert_eq!(milhar(999), "999");
        assert_eq!(milhar(1200), "1.200");
        assert_eq!(milhar(1234567), "1.234.567");
    }
}
