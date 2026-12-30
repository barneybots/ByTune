# ByTune

Player leve para o Spotify, nativo em Rust, com visual dark glass. Cerca de 127 MB de RAM tocando
música, contando a interface e o som.

Projeto pessoal, sem ligação com o Spotify. Só para Windows, e precisa de conta Premium.

## Situação

O ByTune abre o Soloist (player oficial do Spotify, precisa de Premium) e mostra a música, a capa e
a fila reais. Playlists, curtidas e busca ainda não existem: dependem da API do Spotify.

## Rodar

```powershell
cargo run --release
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

## Atalhos

| Tecla | O que faz |
|---|---|
| Espaço | Tocar ou pausar |
| Ctrl + ← / → | Música anterior ou próxima |
| Ctrl + ↑ / ↓ | Volume |
| Ctrl + K | Ir para a busca (só na demonstração) |
| Ctrl + M | Modo mini |

## Código

| Arquivo | O que tem |
|---|---|
| `src/soloist.rs` | Abre, conversa e encerra o Soloist |
| `src/estado.rs` | Estado do app e o que cada botão faz |
| `src/musica.rs` | Traduz os dados do Soloist para a tela |
| `src/capas.rs` | Baixa as capas, tira a cor e libera a memória |
| `src/dados.rs` | Dados inventados da demonstração |
| `src/telas.rs` | Tudo o que aparece na janela |
| `src/busca.rs` | Digitação no campo de busca, com acentos |
| `src/recursos.rs` | Ícones, fontes e capas embutidos |

## Regras que o visual segue

- Capa nunca é cortada, desfocada nem coberta. A cor dela pode tingir o vidro.
- Nada de verde nem do layout do Spotify. A música tem link para o Spotify; o logo
  deles, como crédito, ainda falta.

## Créditos

- [GPUI](https://github.com/zed-industries/gpui), Apache-2.0
- Space Grotesk, [SIL Open Font License](assets/fontes/OFL.txt)
- Vários ícones seguem o desenho do [Lucide](https://lucide.dev), ISC
