#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod biblioteca;
mod busca;
mod caixas;
mod capas;
mod conta;
mod dados;
mod dormir;
mod estado;
mod instalar;
mod letra;
mod musica;
mod recursos;
mod saida;
mod sistema;
mod soloist;
mod som;
mod tela_letra;
mod telas;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};

fn main() {
    let demo = std::env::args().any(|a| a == "--demo");
    if !demo && !sistema::sou_o_unico() {
        return;
    }
    let pasta = (!demo).then(soloist::Pasta::achar);
    let ajustes = estado::Ajustes::ler(pasta.as_ref());
    gpui_platform::application()
        .with_assets(recursos::Recursos)
        .run(move |cx: &mut App| {
            if let Err(erro) = cx.text_system().add_fonts(recursos::fontes()) {
                eprintln!("não carreguei as fontes: {erro}");
            }
            let area = Bounds::centered(None, size(px(1240.), px(800.)), cx);
            let janela = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(area)),
                    window_background: ajustes.vidro.fundo(),
                    window_min_size: Some(size(px(340.), px(120.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("ByTune".into()),
                        appears_transparent: true,
                        traffic_light_position: None,
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    cx.new(|cx| estado::ByTune::novo(demo, pasta, ajustes, window, cx))
                },
            );
            cx.spawn(async move |cx| {
                if let Err(erro) = janela.await {
                    eprintln!("não abri a janela: {erro}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}
