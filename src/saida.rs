//! Por onde o som sai: as caixas e fones que o Windows mostra. Quem abre a saída é o Soloist; aqui só
//! sai a lista e a resposta de se a escolhida ainda está ligada.

use serde::{Deserialize, Serialize};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eRender},
        System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
            STGM_READ,
            StructuredStorage::{PropVariantClear, PropVariantToStringAlloc},
        },
    },
    core::{HSTRING, PWSTR, Result},
};

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saida {
    /// Nome interno do Windows, que o Soloist entende.
    pub id: String,
    pub nome: String,
}

/// Mantém o COM ligado nesta thread enquanto existir.
struct Com(bool);

impl Com {
    fn ligar() -> Self {
        // SAFETY: cada sucesso é desfeito uma vez, no `drop`. Se a thread já usa COM de outro jeito, a
        // chamada falha e o que está ligado serve.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: desfaz o `CoInitializeEx` desta mesma thread.
            unsafe { CoUninitialize() };
        }
    }
}

fn aparelhos() -> Result<IMMDeviceEnumerator> {
    // SAFETY: o COM está ligado em quem chama.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// Copia um texto que o Windows alocou e devolve a memória.
fn texto(bruto: PWSTR) -> String {
    // SAFETY: o ponteiro veio do Windows agora, termina em zero e só é liberado aqui.
    unsafe {
        let copia = bruto.to_string().unwrap_or_default();
        CoTaskMemFree(Some(bruto.0.cast_const().cast()));
        copia
    }
}

fn ler(aparelho: &IMMDevice) -> Result<Saida> {
    // SAFETY: o aparelho é válido, e o valor lido é liberado depois de copiado.
    unsafe {
        let id = texto(aparelho.GetId()?);
        let mut valor = aparelho.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?;
        let nome = PropVariantToStringAlloc(&valor).map(texto);
        let _ = PropVariantClear(&mut valor);
        Ok(Saida { id, nome: nome?.trim().to_owned() })
    }
}

/// As saídas ligadas agora, em ordem de nome.
pub fn listar() -> Result<Vec<Saida>> {
    let _com = Com::ligar();
    // SAFETY: os índices vão só até a quantidade que a própria lista informa.
    let mut saidas: Vec<Saida> = unsafe {
        let lista = aparelhos()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        (0..lista.GetCount()?).filter_map(|n| ler(&lista.Item(n).ok()?).ok()).collect()
    };
    saidas.sort_by_key(|s| s.nome.to_lowercase());
    Ok(saidas)
}

/// O fone pode ter sido desligado desde que você escolheu.
pub fn ligada(id: &str) -> bool {
    let _com = Com::ligar();
    // SAFETY: o texto vale durante a chamada.
    unsafe {
        aparelhos()
            .and_then(|a| a.GetDevice(&HSTRING::from(id)))
            .and_then(|a| a.GetState())
            .is_ok_and(|estado| estado == DEVICE_STATE_ACTIVE)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn saida_que_nao_existe_nao_esta_ligada() {
        for id in ["", "qualquer coisa", "{0.0.0.00000000}.{11111111-1111-1111-1111-111111111111}"] {
            assert!(!ligada(id), "{id}");
        }
    }

    #[test]
    fn o_que_a_lista_mostra_esta_ligado() {
        // Um PC sem nenhuma saída de som também passa.
        for s in listar().unwrap_or_default() {
            assert!(ligada(&s.id) && !s.nome.is_empty(), "{s:?}");
            assert!(s.id.starts_with("{0.0."), "{s:?}");
        }
    }
}
