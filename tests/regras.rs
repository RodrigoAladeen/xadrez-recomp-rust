//! Testes das regras e do leitor de PGN (rode primeiro: `cargo test --release`).
use xadrez::regras::*;

fn perft(p: &Posicao, d: u32) -> u64 {
    if d == 0 {
        return 1;
    }
    p.legais(false).iter().map(|&m| perft(&p.fazer(m), d - 1)).sum()
}

#[test]
fn perft_posicao_inicial() {
    assert_eq!(perft(&Posicao::inicial(), 3), 8_902);
    assert_eq!(perft(&Posicao::inicial(), 4), 197_281);
}

#[test]
fn perft_posicoes_de_referencia() {
    assert_eq!(perft(&Posicao::de_fen("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1"), 3), 97_862); // roque, en passant
    assert_eq!(perft(&Posicao::de_fen("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1"), 4), 43_238);
    assert_eq!(perft(&Posicao::de_fen("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1"), 3), 9_467);
    assert_eq!(perft(&Posicao::de_fen("rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8"), 3), 62_379); // promoções
}

#[test]
fn fen_ida_e_volta() {
    let p = Posicao::inicial();
    assert_eq!(p.para_fen(), "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
    let q = Posicao::de_fen(&p.fazer(p.uci_para_lance("e2e4").unwrap()).para_fen());
    assert_eq!(q.chave(), p.fazer(p.uci_para_lance("e2e4").unwrap()).chave());
}

#[test]
fn partida_real_do_lichess() {
    let g = xadrez::pgn::analisar(include_str!("../assets/exemplo-partida.pgn")).expect("PGN válido");
    assert_eq!(g.lances.len(), 125);
    assert_eq!(g.resultado, "1-0");
    assert_eq!(g.brancas(), "Anonymous");
    let mut p = Partida::nova();
    for u in &g.lances {
        let m = p.atual.uci_para_lance(u).expect("lance legal");
        p.jogar(m);
    }
    assert_eq!(p.fim, Fim::XequeMate);
    assert_eq!(p.san.last().unwrap(), "Dg7#");
    assert_eq!(p.san[112], "e8=D"); // promoção sem captura (não deve sair "exe8=D")
}

#[test]
fn pgn_formatos_variados() {
    let g = xadrez::pgn::analisar("1.e4 {comentário [%clk 0:03:00]} e5 $1 (1... c5 2.Nf3) 2.Nf3! Nc6?! 3.Bb5 a6 4.0-0 *").unwrap();
    assert_eq!(g.lances.len(), 7);
    assert_eq!(g.lances[6], "e1g1");
    let g = xadrez::pgn::analisar("1. e4 e5 2. Cf3 Cc6 3. Bc4 Bc5 4. O-O Cf6 1/2-1/2").unwrap(); // português
    assert_eq!(g.lances.len(), 8);
    let g = xadrez::pgn::analisar("1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Nxe5 6. Nxe5").unwrap(); // lance ilegal no meio
    assert_eq!(g.lances.len(), 9);
    assert!(g.aviso.unwrap().contains("lance 5, pretas"));
    assert!(xadrez::pgn::analisar("[FEN \"8/8/8/8/8/8/8/K6k w - - 0 1\"]\n\n1. Kb2").is_err());
    assert!(xadrez::pgn::analisar("1. e5").is_err());
}

#[test]
fn avaliacao_de_trocas() {
    let see_de = |fen: &str, uci: &str| {
        let p = Posicao::de_fen(fen);
        see(&p, p.uci_para_lance(uci).unwrap())
    };
    assert_eq!(see_de("4k3/8/2p5/3p4/4P3/8/8/4K3 w - - 0 1", "e4d5"), 0); // peão x peão protegido
    assert_eq!(see_de("4k3/8/2p5/3p4/8/8/8/3RK3 w - - 0 1", "d1d5"), -400); // torre x peão protegido por peão
    assert_eq!(see_de("4k3/8/8/3p4/8/8/8/3QK3 w - - 0 1", "d1d5"), 100); // dama x peão solto
}
