//! Equalizador de seis faixas. Quem mexe no som é o Soloist: o ByTune só escreve os ganhos nas
//! preferências dele, que são lidas uma vez, quando ele abre. Isso não está na documentação do
//! Spotify e pode parar de funcionar numa versão nova; nesse caso o som segue normal, sem o efeito.

use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

/// Ganho máximo de cada faixa, em dB, para mais e para menos.
pub const LIMITE: f32 = 12.;

/// Nome da faixa nas preferências do Soloist e na tela.
pub const FAIXAS: [(&str, &str); 6] = [
    ("low_shelf", "60"),
    ("low_peak", "150"),
    ("low_mid_peak", "400"),
    ("high_mid_peak", "1k"),
    ("high_peak", "2,4k"),
    ("high_shelf", "15k"),
];

pub const PRONTOS: [(&str, &str, [f32; 6]); 5] = [
    ("q-normal", "Normal", [0.; 6]),
    ("q-grave", "Grave", [6., 4., 0., 0., 0., 0.]),
    ("q-forte", "Grave forte", [10., 7., 0., 0., 0., 0.]),
    ("q-voz", "Voz", [-2., 0., 2., 4., 3., 0.]),
    ("q-agudo", "Agudo", [0., 0., 0., 1., 4., 6.]),
];

const PREFIXO: &str = "audio.equalizer";

/// Deixa músicas gravadas altas e baixas com o mesmo volume. É do próprio Soloist, e o padrão dele é o
/// nível normal.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Nivel {
    Desligado,
    Baixo,
    #[default]
    Normal,
    Alto,
}

pub const NIVEIS: [(&str, &str, Nivel); 4] = [
    ("n-desligado", "Desligado", Nivel::Desligado),
    ("n-baixo", "Baixo", Nivel::Baixo),
    ("n-normal", "Normal", Nivel::Normal),
    ("n-alto", "Alto", Nivel::Alto),
];

impl Nivel {
    pub fn opcao(self) -> &'static str {
        match self {
            Nivel::Desligado => "off",
            Nivel::Baixo => "quiet",
            Nivel::Normal => "normal",
            Nivel::Alto => "loud",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Som {
    pub ligado: bool,
    pub ganhos: [f32; 6],
}

impl Som {
    /// Com tudo em zero o equalizador só abaixaria o volume em 3 dB, então vale como desligado.
    pub fn age(&self) -> bool {
        self.ligado && self.ganhos.iter().any(|g| *g != 0.)
    }

    /// Os dois sons são iguais para quem ouve.
    pub fn soa_como(&self, outro: &Self) -> bool {
        match (self.age(), outro.age()) {
            (false, false) => true,
            (true, true) => self.ganhos == outro.ganhos,
            _ => false,
        }
    }

    pub fn dentro_do_limite(mut self) -> Self {
        self.ganhos = self.ganhos.map(|g| g.round().clamp(-LIMITE, LIMITE));
        self
    }

    pub fn grave(&self) -> f32 {
        self.ganhos[0].max(0.)
    }

    /// O grave de verdade fica na primeira faixa; a segunda acompanha menos, para não embolar.
    pub fn por_grave(&mut self, ganho: f32) {
        let ganho = ganho.round().clamp(0., LIMITE);
        self.ganhos[0] = ganho;
        self.ganhos[1] = (ganho * 0.7).round();
        self.ligado = true;
    }

    pub fn por_faixa(&mut self, faixa: usize, ganho: f32) {
        self.ganhos[faixa] = ganho.round().clamp(-LIMITE, LIMITE);
        self.ligado = true;
    }

    /// Troca só as linhas do equalizador e mantém todas as outras.
    fn nas_preferencias(&self, atuais: &str) -> String {
        let mut texto = String::with_capacity(atuais.len() + 400);
        for linha in atuais.lines().filter(|l| !l.starts_with(PREFIXO)) {
            texto.push_str(linha);
            texto.push('\n');
        }
        if self.age() {
            for ((faixa, _), ganho) in FAIXAS.iter().zip(self.ganhos) {
                texto.push_str(&format!("{PREFIXO}.{faixa}_gain_v2={}\n", inteiro(ganho)));
            }
            texto.push_str(&format!("{PREFIXO}_v2=true\n"));
        }
        texto
    }

    /// Escreve nas preferências de cada conta que já entrou neste Soloist. Só com ele fechado.
    pub fn gravar(&self, dados: &Path) -> io::Result<()> {
        let contas = match fs::read_dir(dados.join("settings").join("Users")) {
            Ok(contas) => contas,
            // Antes do primeiro pareamento a pasta não existe.
            Err(erro) if erro.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(erro) => return Err(erro),
        };
        for conta in contas {
            let arquivo = conta?.path().join("prefs");
            let atuais = match fs::read_to_string(&arquivo) {
                Ok(texto) => texto,
                Err(erro) if erro.kind() == io::ErrorKind::NotFound => continue,
                Err(erro) => return Err(erro),
            };
            let tem_nosso = atuais.lines().any(|l| l.starts_with(PREFIXO));
            if !self.age() && !tem_nosso {
                continue;
            }
            let novas = self.nas_preferencias(&atuais);
            if novas != atuais {
                // Troca de uma vez, para uma queda de energia não deixar o arquivo pela metade.
                let provisorio = arquivo.with_extension("bytune");
                fs::write(&provisorio, novas)?;
                fs::rename(&provisorio, &arquivo)?;
            }
        }
        Ok(())
    }
}

/// O Soloist guarda o ganho como inteiro, em que 2³¹ vale 12 dB.
fn inteiro(ganho: f32) -> i32 {
    // A conversão de f64 para i32 já para no maior número, que é o que +12 dB pede.
    (f64::from(ganho) / f64::from(LIMITE) * 2_147_483_648.) as i32
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ganhos_no_formato_do_soloist() {
        assert_eq!(inteiro(0.), 0);
        assert_eq!(inteiro(6.), 1_073_741_824);
        assert_eq!(inteiro(12.), i32::MAX);
        assert_eq!(inteiro(-12.), i32::MIN);
    }

    #[test]
    fn troca_so_as_linhas_do_equalizador() {
        let antes = "audio.gapless_migrated_to_ps=true\naudio.equalizer_v2=true\naudio.equalizer.low_shelf_gain_v2=5\n";
        let ligado = Som { ligado: true, ganhos: [6., 0., 0., 0., 0., 0.] };
        let depois = ligado.nas_preferencias(antes);
        assert!(depois.starts_with("audio.gapless_migrated_to_ps=true\n"));
        assert_eq!(depois.matches("low_shelf").count(), 1);
        assert!(depois.contains("audio.equalizer.low_shelf_gain_v2=1073741824\n"));
        assert!(depois.contains("audio.equalizer_v2=true\n"));
        assert_eq!(Som::default().nas_preferencias(&depois), "audio.gapless_migrated_to_ps=true\n");
    }

    #[test]
    fn grava_e_desfaz_no_arquivo() {
        let pasta = std::env::temp_dir().join(format!("bytune-som-{}", std::process::id()));
        let conta = pasta.join("settings/Users/alguem-user");
        assert!(Som::default().gravar(&pasta).is_ok(), "sem conta ainda não é erro");
        fs::create_dir_all(&conta).unwrap();
        fs::write(conta.join("prefs"), "a=1\n").unwrap();
        let mut som = Som::default();
        som.por_grave(10.);
        som.gravar(&pasta).unwrap();
        assert!(fs::read_to_string(conta.join("prefs")).unwrap().contains("audio.equalizer_v2=true"));
        som.ligado = false;
        som.gravar(&pasta).unwrap();
        assert_eq!(fs::read_to_string(conta.join("prefs")).unwrap(), "a=1\n");
        fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn zerado_vale_como_desligado() {
        let zerado = Som { ligado: true, ganhos: [0.; 6] };
        assert!(!zerado.age() && zerado.soa_como(&Som::default()));
        let mut som = Som::default();
        som.por_grave(10.);
        assert_eq!(som.ganhos, PRONTOS[2].2);
        som.por_grave(6.);
        assert_eq!(som.ganhos, PRONTOS[1].2);
        assert!(!som.soa_como(&zerado));
    }
}
