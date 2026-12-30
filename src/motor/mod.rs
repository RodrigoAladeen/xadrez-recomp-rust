//! Motores de xadrez: o Stockfish local (UCI) e o motor próprio. O resto do programa só conhece o trait `Motor`.
pub mod busca;
pub mod interno;
pub mod stockfish;
pub mod uci;

use crate::regras::Posicao;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub type Cancel = Arc<AtomicBool>;
pub fn novo_cancel() -> Cancel {
    Arc::new(AtomicBool::new(false))
}
pub fn cancelado(c: &Cancel) -> bool {
    c.load(Ordering::Relaxed)
}

/// Pontuação de mate: `±(MATE - meios-lances)`.
pub const MATE: i32 = 100_000;
pub fn eh_mate(cp: i32) -> bool {
    cp.abs() > MATE - 100
}
pub fn lances_ate_mate(cp: i32) -> i32 {
    (MATE - cp.abs() + 1) / 2
}

/// O computador sempre leva de 2 a 3 segundos para jogar.
pub const TEMPO_MIN_MS: u64 = 2000;
pub const TEMPO_MAX_MS: u64 = 3000;
pub fn sortear_alvo_ms() -> u64 {
    TEMPO_MIN_MS + busca::Rng::novo().abaixo((TEMPO_MAX_MS - TEMPO_MIN_MS + 1) as usize) as u64
}

#[derive(Clone, Debug)]
pub struct ResultadoBusca {
    /// Melhor lance em UCI (None se não há lances).
    pub melhor: Option<String>,
    /// Centipeões do ponto de vista das brancas; mate = ±(MATE - meios-lances).
    pub pontos_brancas: i32,
}

/// Níveis do computador, calibrados por medição no motor próprio (precisão ~61, 70, 82, 92 e 99%).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nivel {
    Iniciante,
    Facil,
    Medio,
    Dificil,
    Maximo,
}

impl Nivel {
    pub const TODOS: [Nivel; 5] = [Nivel::Iniciante, Nivel::Facil, Nivel::Medio, Nivel::Dificil, Nivel::Maximo];
    pub fn rotulo(self) -> &'static str {
        match self {
            Nivel::Iniciante => "Iniciante",
            Nivel::Facil => "Fácil",
            Nivel::Medio => "Médio",
            Nivel::Dificil => "Difícil",
            Nivel::Maximo => "Máximo",
        }
    }
    pub fn profundidade(self) -> i32 {
        match self {
            Nivel::Iniciante => 1,
            Nivel::Facil => 2,
            Nivel::Medio => 3,
            Nivel::Dificil => 4,
            Nivel::Maximo => 8,
        }
    }
    /// Percentual de lances totalmente aleatórios.
    pub fn chance_aleatoria(self) -> u32 {
        match self {
            Nivel::Iniciante => 20,
            Nivel::Facil => 10,
            _ => 0,
        }
    }
    /// false = busca de profundidade fixa, sem ver capturas depois do horizonte.
    pub fn visao_tatica(self) -> bool {
        !matches!(self, Nivel::Iniciante | Nivel::Facil)
    }
    /// Desvio-padrão (centipeões) do erro simulado na nota de cada lance.
    pub fn ruido_cp(self) -> i32 {
        match self {
            Nivel::Iniciante => 250,
            Nivel::Facil => 200,
            Nivel::Medio => 90,
            Nivel::Dificil => 35,
            Nivel::Maximo => 0,
        }
    }
    /// Opção "Skill Level" do Stockfish (não calibrada por medição).
    pub fn skill_stockfish(self) -> i32 {
        match self {
            Nivel::Iniciante => 0,
            Nivel::Facil => 3,
            Nivel::Medio => 8,
            Nivel::Dificil => 14,
            Nivel::Maximo => 20,
        }
    }
}

/// Analisa posições (um por thread); o Stockfish usa um processo próprio por analista.
pub trait Analista: Send {
    fn analisar(&mut self, pos: &Posicao, tempo_ms: u64, prof: i32, cancel: &Cancel) -> ResultadoBusca;
}

pub trait Motor: Send + Sync {
    fn nome(&self) -> String;
    /// Aviso sobre falhas recentes (ex.: Stockfish caiu e o motor próprio assumiu).
    fn aviso(&self) -> Option<String> {
        None
    }
    /// Quantas posições podem ser analisadas ao mesmo tempo.
    fn paralelismo(&self) -> usize;
    /// Análise ao vivo da posição (cerca de 1,2 s).
    fn analisar_ao_vivo(&self, pos: &Posicao, cancel: &Cancel) -> ResultadoBusca;
    /// Escolhe o lance do computador: `(lance UCI, avaliação das brancas da posição antes do lance)`.
    /// Não espera o tempo-alvo (quem chama completa os 2 a 3 s). `None` se cancelado.
    fn escolher_jogada(&self, pos: &Posicao, historico_uci: &str, nivel: Nivel, alvo_ms: u64, cancel: &Cancel) -> Option<(String, i32)>;
    fn criar_analista(&self) -> Box<dyn Analista>;
}
