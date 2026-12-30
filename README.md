<img src="assets/app/bytune.png" width="96" alt="">

# ByTune

Player leve para o Spotify, nativo em Rust, com visual dark glass. Cerca de 130 MB de RAM tocando
música, contando a interface e o som.

Projeto pessoal, sem ligação com o Spotify. Só para Windows, e precisa de conta Premium.

## O que faz

- Playlists, álbuns salvos, Curtidas, mais ouvidas do mês e as últimas 50.
- Busca de músicas, artistas, álbuns e playlists, com página de artista.
- Fila com botão "+", aleatório, repetir e modo mini.
- Teclas de mídia do teclado e cartão de mídia do Windows.
- Ícone perto do relógio, com a opção de seguir tocando com a janela fechada.

O som vem do Soloist, o player oficial do Spotify sem janela; os dados vêm da API do Spotify.

## Rodar

```powershell
cargo run --release
```

Na primeira vez o ByTune baixa o Soloist direto do Spotify, confere a assinatura digital e pede a sua
chave. Com `-- --demo` no fim ele abre com dados inventados e sem som, para mexer no visual.

Para gerar o instalador (precisa do [NSIS](https://nsis.sourceforge.io) 3):

```powershell
powershell -ExecutionPolicy Bypass -File ferramentas\instalador.ps1
```

Sem instalar, `ferramentas\atalho.ps1` põe a versão compilada no Menu Iniciar.

## Soloist

O Soloist é do Spotify e não pode ser redistribuído. Por isso ele **não está neste repositório nem no
instalador**, e cada pessoa gera a própria chave em
[developer.spotify.com/dashboard/soloist](https://developer.spotify.com/dashboard/soloist). Depois de
colar a chave, escolha "ByTune" na lista de aparelhos do Spotify, uma vez só.

O app usa a pasta `soloist` que estiver ao lado do executável ou acima dele. Sem nenhuma, usa
`%LOCALAPPDATA%\ByTune\soloist`. Dá para apontar outra com a variável `BYTUNE_SOLOIST`.

| Caminho | O que é |
|---|---|
| `app/soloist.exe` | Baixado do Spotify. Vence em 90 dias; o app avisa antes e atualiza pelos ajustes |
| `dados/` | Chave e conta. Não copiar, não publicar |
| `cache/` | Músicas em cache |
| `ajustes.json` | Vidro, tom, volume e o que fazer ao fechar |
| `soloist.log` | Registro da última execução |

## Biblioteca

Playlists, Curtidas e busca precisam de um Client ID seu, grátis:

1. No [painel do Spotify](https://developer.spotify.com/dashboard), crie um app com o endereço de
   retorno `http://127.0.0.1:8000/callback`.
2. Copie o Client ID e clique em "Colar o Client ID" no Início do ByTune.
3. Aprove no navegador.

O Client secret não é usado. O acesso fica no Gerenciador de Credenciais do Windows, com o nome
`ByTune/Spotify`, e o botão Desconectar, nos ajustes, apaga ele.

"Mais ouvidas" e "Ouvidas há pouco" pedem uma permissão a mais; quem conectou antes delas existirem
libera com um clique na própria página.

Limites que são do Spotify: as playlists feitas por ele não mostram as músicas para outros apps, e há uma
cota de pedidos. Por isso as listas são lidas aos poucos, conforme você rola.

## Atalhos

| Tecla | O que faz |
|---|---|
| Espaço | Tocar ou pausar |
| Ctrl + ← / → | Música anterior ou próxima |
| Ctrl + ↑ / ↓ | Volume |
| Ctrl + K | Ir para a busca |
| Ctrl + M | Modo mini |

## Código

| Arquivo | O que tem |
|---|---|
| `src/soloist.rs` | Abre, conversa e encerra o Soloist |
| `src/estado.rs` | Estado do app e o que cada botão faz |
| `src/conta.rs` | Login e pedidos à API do Spotify |
| `src/biblioteca.rs` | Playlists, álbuns, Curtidas e busca |
| `src/instalar.rs` | Baixa, confere e atualiza o Soloist |
| `src/sistema.rs` | Teclas de mídia, ícone perto do relógio e janela única |
| `src/musica.rs` | Traduz os dados do Soloist para a tela |
| `src/capas.rs` | Baixa as capas, tira a cor e libera a memória |
| `src/dados.rs` | Dados inventados da demonstração |
| `src/telas.rs` | Tudo o que aparece na janela |
| `src/busca.rs` | Digitação no campo de busca, com acentos |
| `ferramentas/` | Ícone, atalho e instalador |
| `src/recursos.rs` | Ícones, fontes e capas embutidos |

## Regras que o visual segue

- Capa nunca é cortada, desfocada nem coberta. A cor dela pode tingir o vidro.
- Nada de verde nem do layout do Spotify. A música tem link para o Spotify e o logo
  oficial deles aparece como crédito, branco e sem mudanças, em toda tela com conteúdo de lá.

## Créditos

- Músicas, capas e dados: Spotify. O nome e o logo (`assets/spotify`, do
  [site oficial](https://developer.spotify.com/documentation/design)) são marcas do Spotify AB.
  O ByTune não é feito nem aprovado pelo Spotify.
- [GPUI](https://github.com/zed-industries/gpui), Apache-2.0
- Space Grotesk, [SIL Open Font License](assets/fontes/OFL.txt)
- Vários ícones seguem o desenho do [Lucide](https://lucide.dev), ISC

## Licença

O código do ByTune é livre, na [licença MIT](LICENSE): pode usar, mudar e distribuir, mantendo o crédito.

A MIT não cobre o que é de outros: o nome e o logo do Spotify, o Soloist, a fonte Space Grotesk e os
ícones do Lucide seguem as regras dos donos, citadas acima.
