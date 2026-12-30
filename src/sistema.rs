//! O que liga o ByTune ao Windows: teclas de mídia, ícone perto do relógio e uma janela só.

use std::{
    ffi::c_void,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicIsize, Ordering},
    },
};

use futures::channel::mpsc::UnboundedSender;
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Foundation::{TypedEventHandler, Uri},
    Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
    },
    Storage::Streams::RandomAccessStreamReference,
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject},
            WinRT::ISystemMediaTransportControlsInterop,
        },
        UI::{
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
                DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, HICON, IMAGE_ICON, IsIconic,
                LR_DEFAULTSIZE, LR_SHARED, LoadImageW, MF_SEPARATOR, MF_STRING, MSG, PostMessageW,
                RegisterClassW, RegisterWindowMessageW, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow,
                ShowWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
                TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
                WNDCLASSW, WS_POPUP,
            },
        },
    },
    core::{HSTRING, PCWSTR, Ref, Result, factory, w},
};

use crate::musica::Musica;

/// O que o Windows pede ao app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Acao {
    TocarPausar,
    Tocar,
    Pausar,
    Proxima,
    Anterior,
    Mostrar,
    Sair,
}

pub type Canal = UnboundedSender<Acao>;

// ---- Uma janela só ----

/// `false` se o ByTune já está aberto; nesse caso, pede para ele aparecer.
pub fn sou_o_unico() -> bool {
    // SAFETY: nomes fixos. O mutex fica aberto de propósito até o processo acabar.
    unsafe {
        let mutex = CreateMutexW(None, false, w!("Local\\ByTune.Unico"));
        if mutex.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(aviso) = CreateEventW(None, false, false, w!("Local\\ByTune.Mostrar")) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = SetEvent(aviso);
            }
            return false;
        }
    }
    true
}

/// Espera outra abertura do ByTune pedir a janela.
pub fn ouvir_outra_abertura(canal: Canal) {
    std::thread::spawn(move || {
        // SAFETY: o evento é criado aqui e só esta thread espera por ele.
        unsafe {
            let Ok(aviso) = CreateEventW(None, false, false, w!("Local\\ByTune.Mostrar")) else { return };
            while WaitForSingleObject(HANDLE(aviso.0), INFINITE).0 == 0 {
                if canal.unbounded_send(Acao::Mostrar).is_err() {
                    return;
                }
            }
        }
    });
}

// ---- Janela ----

/// Endereço da janela no Windows.
pub fn janela(window: &Window) -> Option<isize> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

fn hwnd(janela: isize) -> HWND {
    HWND(janela as *mut c_void)
}

pub fn esconder(janela: isize) {
    // SAFETY: a janela é do próprio app.
    let _ = unsafe { ShowWindow(hwnd(janela), SW_HIDE) };
}

pub fn mostrar(janela: isize) {
    // SAFETY: a janela é do próprio app.
    unsafe {
        let j = hwnd(janela);
        let _ = ShowWindow(j, if IsIconic(j).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(j);
    }
}

// ---- Teclas de mídia ----

/// Cartão de mídia do Windows, que também recebe as teclas do teclado e do fone.
pub struct Midia {
    controles: SystemMediaTransportControls,
    mostrada: Option<Musica>,
    tocando: Option<bool>,
}

impl Midia {
    pub fn nova(janela: isize, canal: Canal) -> Result<Self> {
        let fabrica: ISystemMediaTransportControlsInterop =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        // SAFETY: a janela existe enquanto o app existe.
        let controles: SystemMediaTransportControls = unsafe { fabrica.GetForWindow(hwnd(janela))? };
        controles.SetIsPlayEnabled(true)?;
        controles.SetIsPauseEnabled(true)?;
        controles.SetIsNextEnabled(true)?;
        controles.SetIsPreviousEnabled(true)?;
        controles.ButtonPressed(&TypedEventHandler::new(
            move |_, pedido: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
                let acao = match pedido.ok()?.Button()? {
                    SystemMediaTransportControlsButton::Play => Acao::Tocar,
                    SystemMediaTransportControlsButton::Pause => Acao::Pausar,
                    SystemMediaTransportControlsButton::Next => Acao::Proxima,
                    SystemMediaTransportControlsButton::Previous => Acao::Anterior,
                    _ => return Ok(()),
                };
                let _ = canal.unbounded_send(acao);
                Ok(())
            },
        ))?;
        controles.SetIsEnabled(false)?;
        Ok(Self { controles, mostrada: None, tocando: None })
    }

    /// Só fala com o Windows quando algo mudou.
    pub fn atualizar(&mut self, musica: Option<&Musica>, tocando: bool) {
        if self.mostrada.as_ref() != musica {
            self.mostrada = musica.cloned();
            if let Err(erro) = self.trocar(musica) {
                eprintln!("o cartão de mídia não mudou: {erro}");
            }
        }
        if self.tocando != Some(tocando) {
            self.tocando = Some(tocando);
            let estado = if tocando { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused };
            let _ = self.controles.SetPlaybackStatus(estado);
        }
    }

    fn trocar(&self, musica: Option<&Musica>) -> Result<()> {
        self.controles.SetIsEnabled(musica.is_some())?;
        let tela = self.controles.DisplayUpdater()?;
        tela.ClearAll()?;
        if let Some(m) = musica {
            tela.SetType(MediaPlaybackType::Music)?;
            let dados = tela.MusicProperties()?;
            dados.SetTitle(&HSTRING::from(m.titulo.as_ref()))?;
            dados.SetArtist(&HSTRING::from(m.artista.as_ref()))?;
            dados.SetAlbumTitle(&HSTRING::from(m.album.as_ref()))?;
            if let Some(url) = m.capa_grande.as_ref().filter(|u| u.starts_with("https://")) {
                let limpa = url.split('#').next().unwrap_or_default();
                let capa = Uri::CreateUri(&HSTRING::from(limpa))?;
                tela.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&capa)?)?;
            }
        }
        tela.Update()
    }
}

// ---- Ícone perto do relógio ----

const AVISO_DO_ICONE: u32 = WM_APP + 1;
const NUMERO: u32 = 1;

static CANAL: Mutex<Option<Canal>> = Mutex::new(None);
static DICA: Mutex<String> = Mutex::new(String::new());
static JANELA_DO_ICONE: AtomicIsize = AtomicIsize::new(0);

fn dados_do_icone(janela: HWND) -> NOTIFYICONDATAW {
    let mut dados = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: janela,
        uID: NUMERO,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: AVISO_DO_ICONE,
        ..Default::default()
    };
    escrever_dica(&mut dados.szTip, &DICA.lock().unwrap_or_else(PoisonError::into_inner));
    dados
}

/// O Windows aceita 127 letras, e cortar no meio de um par quebraria um emoji.
fn escrever_dica(destino: &mut [u16; 128], texto: &str) {
    destino.fill(0);
    let mut fim = 0;
    let mut par = [0u16; 2];
    for letra in texto.chars() {
        let codigo = letra.encode_utf16(&mut par);
        if fim + codigo.len() > destino.len() - 1 {
            break;
        }
        destino[fim..fim + codigo.len()].copy_from_slice(codigo);
        fim += codigo.len();
    }
}

fn por_icone(janela: HWND) {
    let mut dados = dados_do_icone(janela);
    // SAFETY: o ícone 1 está embutido no executável e a estrutura vale durante a chamada.
    unsafe {
        if let Ok(modulo) = GetModuleHandleW(None)
            && let Ok(icone) =
                LoadImageW(Some(modulo.into()), PCWSTR(1 as _), IMAGE_ICON, 16, 16, LR_DEFAULTSIZE | LR_SHARED)
        {
            dados.hIcon = HICON(icone.0);
        }
        let _ = Shell_NotifyIconW(NIM_ADD, &dados);
    }
}

/// Põe o ícone. Ele vive numa thread própria, para o menu aberto não travar a janela.
pub fn abrir_bandeja(canal: Canal) {
    *CANAL.lock().unwrap_or_else(PoisonError::into_inner) = Some(canal);
    *DICA.lock().unwrap_or_else(PoisonError::into_inner) = "ByTune".into();
    std::thread::spawn(|| {
        // SAFETY: classe e janela são criadas e usadas só nesta thread.
        unsafe {
            let Ok(modulo) = GetModuleHandleW(None) else { return };
            let classe = WNDCLASSW {
                lpfnWndProc: Some(atender),
                hInstance: modulo.into(),
                lpszClassName: w!("ByTune.Bandeja"),
                ..Default::default()
            };
            RegisterClassW(&classe);
            let Ok(janela) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                classe.lpszClassName,
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(modulo.into()),
                None,
            ) else {
                return;
            };
            JANELA_DO_ICONE.store(janela.0 as isize, Ordering::Release);
            por_icone(janela);
            let mut mensagem = MSG::default();
            while GetMessageW(&mut mensagem, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&mensagem);
                DispatchMessageW(&mensagem);
            }
        }
    });
}

/// Texto que aparece ao parar o mouse no ícone.
pub fn dica_da_bandeja(texto: String) {
    let mut dica = DICA.lock().unwrap_or_else(PoisonError::into_inner);
    if *dica == texto {
        return;
    }
    *dica = texto;
    drop(dica);
    let janela = JANELA_DO_ICONE.load(Ordering::Acquire);
    if janela != 0 {
        let mut dados = dados_do_icone(hwnd(janela));
        dados.uFlags = NIF_TIP | NIF_SHOWTIP;
        // SAFETY: a estrutura vale durante a chamada.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &dados) };
    }
}

/// Sem isto o ícone fica ao lado do relógio, morto, até o mouse passar por cima.
pub fn fechar_bandeja() {
    let janela = JANELA_DO_ICONE.swap(0, Ordering::AcqRel);
    if janela != 0 {
        // SAFETY: a estrutura vale durante a chamada.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &dados_do_icone(hwnd(janela))) };
    }
}

fn mandar(acao: Acao) {
    if let Some(canal) = &*CANAL.lock().unwrap_or_else(PoisonError::into_inner) {
        let _ = canal.unbounded_send(acao);
    }
}

unsafe extern "system" fn atender(janela: HWND, mensagem: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: chamadas simples sobre a janela que o próprio Windows passou.
    unsafe {
        if mensagem == AVISO_DO_ICONE {
            match l.0 as u32 {
                WM_LBUTTONUP => mandar(Acao::Mostrar),
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(janela),
                _ => {}
            }
            return LRESULT(0);
        }
        // O instalador pede para fechar antes de trocar o programa.
        if mensagem == WM_CLOSE {
            mandar(Acao::Sair);
            return LRESULT(0);
        }
        // O Explorer reiniciou e esqueceu os ícones.
        if mensagem == RegisterWindowMessageW(w!("TaskbarCreated")) {
            if JANELA_DO_ICONE.load(Ordering::Acquire) != 0 {
                por_icone(janela);
            }
            return LRESULT(0);
        }
        DefWindowProcW(janela, mensagem, w, l)
    }
}

const OPCOES: [(PCWSTR, Acao); 5] = [
    (w!("Abrir o ByTune"), Acao::Mostrar),
    (w!("Tocar ou pausar"), Acao::TocarPausar),
    (w!("Próxima"), Acao::Proxima),
    (w!("Anterior"), Acao::Anterior),
    (w!("Sair"), Acao::Sair),
];

unsafe fn menu(janela: HWND) {
    // SAFETY: o menu é criado e destruído aqui.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for (n, (texto, acao)) in OPCOES.iter().enumerate() {
            if *acao == Acao::Sair {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            }
            let _ = AppendMenuW(menu, MF_STRING, n + 1, *texto);
        }
        let mut ponto = POINT::default();
        let _ = GetCursorPos(&mut ponto);
        // Sem isto o menu não fecha ao clicar fora dele.
        let _ = SetForegroundWindow(janela);
        let escolha = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            ponto.x,
            ponto.y,
            None,
            janela,
            None,
        );
        let _ = PostMessageW(Some(janela), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        if let Some((_, acao)) = (escolha.0 as usize).checked_sub(1).and_then(|n| OPCOES.get(n)) {
            mandar(*acao);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn dica_longa_e_cortada_sem_quebrar_letra() {
        let mut dica = [1u16; 128];
        escrever_dica(&mut dica, &format!("{}🎵🎵", "a".repeat(126)));
        assert_eq!((dica[125], dica[126], dica[127]), (b'a'.into(), 0, 0));
        escrever_dica(&mut dica, "Olá");
        assert_eq!(String::from_utf16_lossy(&dica[..3]), "Olá");
        assert!(dica[3..].iter().all(|&c| c == 0));
    }
}
