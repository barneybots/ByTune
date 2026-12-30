<img src="assets/app/bytune.png" width="96" alt="">

# ByTune

Player leve para o Spotify, nativo em Rust, com visual dark glass. Cerca de 127 MB de RAM tocando
música, contando a interface e o som.

Projeto pessoal, sem ligação com o Spotify. Só para Windows, e precisa de conta Premium.

## Situação

O ByTune abre o Soloist (player oficial do Spotify) para o som e usa a API do Spotify para playlists,
álbuns salvos, Curtidas e busca.

## Rodar

```powershell
cargo run --release
```

Para pôr o ByTune no Menu Iniciar:

```powershell
powershell -ExecutionPolicy Bypass -File ferramentas\atalho.ps1
```

Com `-- --demo` no fim ele abre com dados inventados e sem som, para mexer no visual.

## Soloist

O som vem do Soloist, que é do Spotify e não pode ser redistribuído. Por isso ele e a chave **não
estão neste repositório**. Cada pessoa baixa o seu e gera a própria chave em
[developer.spotify.com/dashboard/soloist](https://developer.spotify.com/dashboard/soloist):

```powershell
.\soloist\app\soloist.exe setup-api-key --data-dir .\soloist\dados
```

Depois abra o ByTune e escolha "ByTune" na lista de aparelhos do Spotify, uma vez só. Tudo fica em
`soloist/`, fora do git:

| Caminho | O que é |
|---|---|
| `app/soloist.exe` | Baixado do site do Spotify. Cada versão vence em 90 dias |
| `dados/` | Chave e conta. Não copiar, não publicar |
| `cache/` | Músicas em cache |
| `ajustes.json` | Vidro, tom e volume do ByTune |
| `soloist.log` | Registro da última execução |

O app acha essa pasta ao lado do executável ou em qualquer pasta acima dele. Dá para apontar outra
com a variável `BYTUNE_SOLOIST`. Fechar o ByTune fecha o Soloist junto.

## Biblioteca

Playlists, Curtidas e busca precisam de um Client ID seu, grátis:

1. No [painel do Spotify](https://developer.spotify.com/dashboard), crie um app com o endereço de
   retorno `http://127.0.0.1:8000/callback`.
2. Copie o Client ID e clique em "Colar o Client ID" no Início do ByTune.
3. Aprove no navegador.

O Client secret não é usado. O acesso fica no Gerenciador de Credenciais do Windows, com o nome
`ByTune/Spotify`, e o botão Desconectar, nos ajustes, apaga ele.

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
| `src/musica.rs` | Traduz os dados do Soloist para a tela |
| `src/capas.rs` | Baixa as capas, tira a cor e libera a memória |
| `src/dados.rs` | Dados inventados da demonstração |
| `src/telas.rs` | Tudo o que aparece na janela |
| `src/busca.rs` | Digitação no campo de busca, com acentos |
| `ferramentas/icone.py` | Desenha o ícone do app |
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
