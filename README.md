<img src="assets/app/bytune.png" width="96" alt="">

# ByTune

Player leve para o Spotify, nativo em Rust, com visual dark glass. Cerca de 130 MB de RAM tocando
música, contando a interface e o som.

Projeto pessoal, sem ligação com o Spotify. Só para Windows, e precisa de conta Premium.

## O que faz

- Playlists, álbuns salvos, Curtidas, mais ouvidas do mês e as últimas 50.
- Busca de músicas, artistas, álbuns e playlists, com página de artista.
- Fila com botão "+", aleatório, repetir e modo mini.
- Equalizador de seis faixas, com um controle só de grave e ajustes prontos.
- Letra em tempo real; clicar numa linha leva a música até ela.
- Pôr músicas nas suas playlists, pela lista ou pela música que está tocando.
- Volume igual entre as músicas e escolha da saída de som: fone, caixa ou monitor.
- Timer para dormir, por tempo ou no fim da música.
- Teclas de mídia do teclado e cartão de mídia do Windows.
- Ícone perto do relógio, com a opção de seguir tocando com a janela fechada.

O som vem do Soloist, o player oficial do Spotify sem janela; os dados vêm da API do Spotify.

## Instalar

1. Baixe o instalador em [Releases](https://github.com/barneybots/ByTune/releases/latest) e abra. Ele não
   tem assinatura digital, então o Windows pode avisar: "Mais informações", "Executar assim mesmo".
2. No Início do ByTune, clique em "1. Baixar o Soloist". É o programa do Spotify que toca o som.
3. Clique em "2. Gerar a chave no Spotify", crie a chave na página que abre e copie. De volta ao ByTune,
   clique em "3. Colar a chave". Não há campo para digitar: ele pega o que está copiado.
4. No Spotify do PC ou do celular, toque uma música e escolha "ByTune" na lista de aparelhos.
5. Para ver playlists, Curtidas e busca, siga a parte [Biblioteca](#biblioteca).

Precisa de Spotify Premium e foi testado no Windows 11 de 64 bits. A chave e o Client ID são de cada pessoa: não
use os de outra nem passe os seus. Para trocar a chave depois, abra os ajustes.

## Compilar

```powershell
cargo run --release
```

Na primeira vez o ByTune baixa o Soloist direto do Spotify, confere a assinatura digital e pede a sua
chave. Com `-- --demo` no fim ele abre com dados inventados e sem som, para mexer no visual.

Para gerar o instalador (precisa do [NSIS](https://nsis.sourceforge.io) 3 e de Python):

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
| `ajustes.json` | Vidro, tom, volume, equalizador, saída de som e o que fazer ao fechar |
| `soloist.log` | Registro da última execução |

## Equalizador

Fica no botão ao lado do volume. O efeito é do próprio Soloist, que só lê os ganhos ao abrir: por isso cada
mudança reabre ele, e a música para por alguns segundos antes de continuar de onde estava. Com o equalizador
ligado o volume geral cai 3 dB, uma folga do Spotify para o grave não distorcer.

O Spotify não documenta esse ajuste. Se uma versão nova do Soloist deixar de aceitar, a música toca normal,
sem o efeito.

Na mesma caixa ficam o volume igual e a saída de som, que também reabrem o Soloist. O volume igual já vem
ligado no nível normal, que é o padrão dele. Se a saída escolhida estiver desligada, o som vai para a padrão
do Windows e o app avisa.

## Letra

Fica no botão do microfone, no player. Vem do [LRCLIB](https://lrclib.net), que é grátis e não pede conta, e só
é buscada com a página aberta. Ele recebe título, artista, álbum e duração da música, e mais nada. Quando a
letra não tem os tempos, aparece parada.

As regras do Spotify para desenvolvedores não permitem juntar as músicas dele com letras de outro serviço. Use
sabendo disso: ele pode bloquear a chave ou o Client ID de quem usa.

## Biblioteca

Playlists, Curtidas e busca precisam de um Client ID seu, grátis:

1. No [painel do Spotify](https://developer.spotify.com/dashboard), crie um app com o endereço de
   retorno `http://127.0.0.1:8000/callback`.
2. Copie o Client ID e clique em "Colar o Client ID" no Início do ByTune.
3. Aprove no navegador.

O Client secret não é usado. O acesso fica no Gerenciador de Credenciais do Windows, com o nome
`ByTune/Spotify`, e o botão Desconectar, nos ajustes, apaga ele.

"Mais ouvidas" e "Ouvidas há pouco" pedem uma permissão a mais; quem conectou antes delas existirem
libera com um clique na própria página. Pôr músicas em playlists também pede uma permissão, na primeira vez.
Só aparecem as playlists em que você pode mexer. O app avisa quando a música já está lá, mas só sabe das que
já leu: numa playlist grande que você não abriu, ela pode entrar repetida.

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
| Ctrl + L | Letra |
| Ctrl + T | Timer para dormir |
| Esc | Fechar a caixa aberta |

## Código

| Arquivo | O que tem |
|---|---|
| `src/soloist.rs` | Abre, conversa e encerra o Soloist |
| `src/estado.rs` | Estado do app e o que cada botão faz |
| `src/conta.rs` | Login e pedidos à API do Spotify |
| `src/biblioteca.rs` | Playlists, álbuns, Curtidas e busca |
| `src/som.rs` | Equalizador, que escreve os ganhos nas preferências do Soloist, e o volume igual |
| `src/saida.rs` | Lista as saídas de som do Windows |
| `src/dormir.rs` | Timer para dormir |
| `src/caixas.rs` | As caixas do timer, das playlists e da saída de som |
| `src/letra.rs`, `src/tela_letra.rs` | Busca a letra, acompanha a música e desenha a página |
| `src/instalar.rs` | Baixa, confere e atualiza o Soloist |
| `src/sistema.rs` | Teclas de mídia, ícone perto do relógio e janela única |
| `src/musica.rs` | Traduz os dados do Soloist para a tela |
| `src/capas.rs` | Baixa as capas, tira a cor e libera a memória |
| `src/dados.rs` | Dados inventados da demonstração |
| `src/telas.rs` | Tudo o que aparece na janela |
| `src/busca.rs` | Digitação no campo de busca, com acentos |
| `ferramentas/` | Ícone, atalho, licenças e instalador |
| `src/recursos.rs` | Ícones, fontes e capas embutidos |

## Regras que o visual segue

- Capa nunca é cortada, desfocada nem coberta. A cor dela pode tingir o vidro.
- Nada de verde nem do layout do Spotify. A música tem link para o Spotify e o logo
  oficial deles aparece como crédito, branco e sem mudanças, em toda tela com conteúdo de lá.

## Créditos

- Músicas, capas e dados: Spotify. O nome e o logo (`assets/spotify`, do
  [site oficial](https://developer.spotify.com/documentation/design)) são marcas do Spotify AB.
  O ByTune não é feito nem aprovado pelo Spotify.
- Letras: [LRCLIB](https://lrclib.net)
- [GPUI](https://github.com/zed-industries/gpui), Apache-2.0
- Space Grotesk, [SIL Open Font License](assets/fontes/OFL.txt)
- Vários ícones seguem o desenho do [Lucide](https://lucide.dev), [ISC](assets/icones/LUCIDE.txt)

## Licença

O código do ByTune é livre, na [licença MIT](LICENSE): pode usar, mudar e distribuir, mantendo o crédito.

A MIT não cobre o que é de outros: o nome e o logo do Spotify, o Soloist, a fonte Space Grotesk e os
ícones do Lucide seguem as regras dos donos, citadas acima. O instalador traz as licenças de todas as
bibliotecas usadas em `licencas.txt`.
