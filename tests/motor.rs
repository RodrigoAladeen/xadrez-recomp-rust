//! Testes do motor próprio, da conversão de notas do Stockfish e da análise de partidas.
use std::sync::Arc;
use std::time::{Duration, Instant};
use xadrez::analise::*;
use xadrez::motor::interno::{self, MotorInterno};
use xadrez::motor::stockfish::para_pontos_brancas;
use xadrez::motor::uci::{interpretar_info, Resposta};
use xadrez::motor::*;
use xadrez::regras::*;

#[test]
fn acha_mate_em_1() {
    let p = Posicao::de_fen("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1");
    let r = interno::analisar_posicao(&p, 6, 500, &novo_cancel());
    assert_eq!(r.melhor.as_deref(), Some("a1a8"));
    assert!(eh_mate(r.pontos_brancas) && r.pontos_brancas > 0);
}

#[test]
fn leitura_das_linhas_info_do_stockfish() {
    let mut r = Resposta::default();
    interpretar_info("info depth 9 seldepth 12 multipv 1 score cp 999 lowerbound nodes 100 pv e2e4", &mut r); // aproximada: ignora
    assert!(!r.tem_pontuacao);
    interpretar_info("info depth 9 multipv 2 score cp -777 pv a2a3", &mut r); // 2ª variante: ignora
    assert!(!r.tem_pontuacao);
    interpretar_info("info string NNUE evaluation using nn.nnue", &mut r);
    assert!(!r.tem_pontuacao);
    interpretar_info("info depth 18 seldepth 25 multipv 1 score cp 31 nodes 123456 nps 900000 pv e2e4 e7e5", &mut r);
    assert!(r.tem_pontuacao && !r.mate && r.valor == 31 && r.profundidade == 18);
    interpretar_info("info depth 20 multipv 1 score mate -3 pv a1a2", &mut r);
    assert!(r.mate && r.valor == -3);
}

#[test]
fn conversao_de_mate_do_stockfish() {
    let mut r = Resposta::default();
    r.tem_pontuacao = true;
    r.mate = true;
    r.valor = 3; // quem joga dá mate em 3
    assert_eq!(lances_ate_mate(para_pontos_brancas(&r, true)), 3);
    assert!(para_pontos_brancas(&r, false) < 0); // se quem joga são as pretas, é ruim para as brancas
    r.valor = -2; // quem joga leva mate em 2
    assert_eq!(lances_ate_mate(para_pontos_brancas(&r, true)), 2);
    assert!(para_pontos_brancas(&r, true) < 0);
}

#[test]
fn niveis_formam_uma_escala() {
    let ruidos: Vec<i32> = Nivel::TODOS.iter().map(|n| n.ruido_cp()).collect();
    assert!(ruidos.windows(2).all(|w| w[0] >= w[1]));
    assert_eq!(Nivel::Maximo.ruido_cp(), 0);
    assert!(!Nivel::Facil.visao_tatica() && Nivel::Medio.visao_tatica());
}

#[test]
fn analise_do_mate_do_pastor() {
    let g = xadrez::pgn::analisar("1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7#").unwrap();
    let a = Analisador::novo(&g.lances).unwrap();
    let motor: Arc<dyn Motor> = Arc::new(MotorInterno);
    a.iniciar(motor, NivelAnalise::Rapida);
    let limite = Instant::now() + Duration::from_secs(90);
    while a.concluidas() < a.total() + 1 && Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(a.concluidas(), a.total() + 1);
    assert_eq!(a.classificar(5), Some(Classificacao::Gafe)); // 3...Cf6?? permite o mate
    assert!(a.explicar(5).unwrap().contains("xeque-mate"));
    assert_eq!(a.classificar(6), Some(Classificacao::Melhor)); // 4.Dxf7#
    assert!(a.explicar(6).unwrap().starts_with("Xeque-mate"));
}
