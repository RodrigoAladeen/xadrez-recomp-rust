# Xadrez em Rust (egui) — motor próprio e Stockfish

Port do projeto Java: jogo contra o computador ou em dois jogadores, 5 níveis, setas com o botão direito, destaque do último lance,
xeque/mate em vermelho, painel de material, e **análise de partidas em PGN** (classificação dos lances, explicações em português,
gráfico, navegação e "jogar a partir daqui").

> **Este código ainda não foi compilado.** Foi escrito sem acesso a um compilador Rust. A lógica é a do Java (que foi testada), mas
> espere alguns erros de compilação na primeira vez. Rode `cargo test --release` primeiro e me envie os erros de `cargo check`.

## Executáveis

| Comando | O que é |
|---|---|
| `cargo run --release --bin xadrez` | só com o **motor próprio** (não usa programa externo) |
| `cargo run --release --bin xadrez-stockfish` | com o **Stockfish local**; se não achar, usa o motor próprio e avisa |

## Como compilar

1. Instale o Rust (inclui o `cargo`): https://rustup.rs. No Windows o instalador pede as "Build Tools do Visual Studio" (C++); aceite.
2. Linux: instale as bibliotecas de janela/OpenGL, por exemplo no Ubuntu/Debian:
   `sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev libx11-dev libxcb1-dev libgl1-mesa-dev`
3. Na pasta do projeto, **com internet** (o `cargo` baixa a biblioteca `eframe`/`egui` na primeira vez):
   ```
   cargo check                       # confere se compila (me mande os erros, se houver)
   cargo test --release              # valida regras, PGN, conversões do Stockfish e a análise
   cargo build --release             # gera os executáveis em target/release/
   ```
4. Sempre use `--release`: sem isso o motor fica muito lento.

## Stockfish

Procurado, nesta ordem: variável `STOCKFISH_PATH`, caminho salvo pelo botão **Motor...**, arquivos `stockfish*` na pasta do executável,
na pasta atual (e na subpasta `stockfish`) e o comando `stockfish` no PATH. No Windows precisa ser `.exe`; no Linux/Mac, com permissão de execução.
Nível do computador = opção `Skill Level` do Stockfish (0, 3, 8, 14, 20). Em qualquer nível o computador leva de 2 a 3 segundos.

## Como usar

- Clique esquerdo: seleciona/move a peça (bolinhas = destinos, anéis = capturas) e apaga as setas. Botão direito + arrastar: seta; clique direito numa casa: círculo.
- `F11` tela cheia, `Esc` sai, `C` limpa as setas. Na análise: `←` `→` `Home` `End`.
- **Analisar partida (PGN)...**: cole o PGN ou informe o caminho do arquivo (`assets/exemplo-partida.pgn` é um exemplo), escolha Rápida/Normal/Profunda.
  Marcas: `!!` brilhante, `!` melhor, `?!` imprecisão, `?` erro, `??` gafe.

## Estrutura (espelha os pacotes Java)

```
src/regras/    Posicao (lances, FEN, notação), Partida, Material e SEE
src/motor/     trait Motor; busca e MotorInterno; ProcessoUci e MotorStockfish (UCI)
src/abertura.rs  nomes de abertura e livro      src/pgn.rs  leitor de PGN
src/analise/   classificação, explicações e análise paralela de partidas
src/ui/        tabuleiro, peças, janela principal e tela de análise (egui)
src/bin/       os dois executáveis            tests/  regras, PGN, motor e análise
```
Versão do egui fixada em `eframe = "=0.27.2"` (a API do egui muda entre versões).

## Diferenças em relação ao Java

- Escolha de arquivos por caminho digitado (sem janela de seleção, para não depender de outra biblioteca).
- Peças desenhadas com polígonos simples (sem gradiente); o cavalo é a peça mais rústica.
- O brilho do último lance é uma sobreposição dourada em camadas (o egui não tem gradiente radial).
