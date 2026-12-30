//! Motor próprio (Rust puro): serve sozinho ou de reserva quando o Stockfish não está disponível.
use super::busca::{Busca, Rng};
use super::*;
use crate::abertura;
use std::time::{Duration, Instant};

const PROF_MAXIMA: i32 = 8;
const TEMPO_NIVEL_FRACO_MS: u64 = 600;
const MARGEM_MS: u64 = 150;

/// Analisa uma posição (mate/afogamento e lance único tratados à parte). Pontuação sempre das brancas.
pub fn analisar_posicao(pos: &Posicao, prof: i32, tempo_ms: u64, cancel: &Cancel) -> ResultadoBusca {
    let legais = pos.legais(false);
    if legais.is_empty() {
        let cp = if pos.em_xeque() { if pos.brancas { -MATE } else { MATE } } else { 0 };
        return ResultadoBusca { melhor: None, pontos_brancas: cp };
    }
    if legais.len() == 1 {
        let f = analisar_posicao(&pos.fazer(legais[0]), prof, tempo_ms, cancel);
        return ResultadoBusca { melhor: Some(pos.lance_para_uci(legais[0])), pontos_brancas: f.pontos_brancas };
    }
    let mut b = Busca::nova(cancel.clone());
    let m = b.melhor_lance(pos, prof, tempo_ms, 0);
    let cp = b.ultima;
    ResultadoBusca { melhor: m.map(|m| pos.lance_para_uci(m)), pontos_brancas: if pos.brancas { cp } else { -cp } }
}

/// Avalia a posição (de quem joga) com uma busca forte até o limite.
fn avaliar_forte(pos: &Posicao, cancel: &Cancel, limite: Instant) -> i32 {
    let resta = limite.saturating_duration_since(Instant::now()).as_millis() as u64;
    let mut b = Busca::nova(cancel.clone());
    b.melhor_lance(pos, PROF_MAXIMA, resta.max(200), 0);
    b.ultima
}

/// Escolhe o lance do computador: livro de aberturas ou busca (com erros simulados nos níveis fracos).
pub fn escolher(pos: &Posicao, hist: &str, nivel: Nivel, alvo_ms: u64, cancel: &Cancel) -> Option<(String, i32)> {
    let limite = Instant::now() + Duration::from_millis(alvo_ms.saturating_sub(MARGEM_MS));
    let mut rng = Rng::novo();
    let livro = abertura::livro_sortear(hist, &mut rng).filter(|u| pos.uci_para_lance(u).is_some());
    let (uci, pontos) = match livro {
        Some(u) => (u, avaliar_forte(pos, cancel, limite)),
        None => {
            let humano = !nivel.visao_tatica() || nivel.ruido_cp() > 0;
            let plena = !humano && nivel.profundidade() >= PROF_MAXIMA && nivel.chance_aleatoria() == 0;
            let tempo = if plena { alvo_ms.saturating_sub(MARGEM_MS) } else { TEMPO_NIVEL_FRACO_MS };
            let mut b = Busca::nova(cancel.clone());
            let m = if humano {
                b.melhor_lance_humano(pos, nivel.profundidade(), nivel.visao_tatica(), nivel.ruido_cp(), nivel.chance_aleatoria(), tempo)
            } else {
                b.melhor_lance(pos, nivel.profundidade(), tempo, nivel.chance_aleatoria())
            }?;
            if cancelado(cancel) {
                return None;
            }
            let pontos = if plena { b.ultima } else { avaliar_forte(pos, cancel, limite) };
            (pos.lance_para_uci(m), pontos)
        }
    };
    if cancelado(cancel) {
        return None;
    }
    Some((uci, if pos.brancas { pontos } else { -pontos }))
}

pub struct MotorInterno;

struct AnalistaInterno;
impl Analista for AnalistaInterno {
    fn analisar(&mut self, pos: &Posicao, tempo_ms: u64, prof: i32, cancel: &Cancel) -> ResultadoBusca {
        analisar_posicao(pos, prof, tempo_ms, cancel)
    }
}

impl Motor for MotorInterno {
    fn nome(&self) -> String {
        "Motor próprio".into()
    }
    fn paralelismo(&self) -> usize {
        std::thread::available_parallelism().map(|n| n.get().saturating_sub(1).max(1)).unwrap_or(1)
    }
    fn analisar_ao_vivo(&self, pos: &Posicao, cancel: &Cancel) -> ResultadoBusca {
        analisar_posicao(pos, 5, 1200, cancel)
    }
    fn escolher_jogada(&self, pos: &Posicao, hist: &str, nivel: Nivel, alvo_ms: u64, cancel: &Cancel) -> Option<(String, i32)> {
        escolher(pos, hist, nivel, alvo_ms, cancel)
    }
    fn criar_analista(&self) -> Box<dyn Analista> {
        Box::new(AnalistaInterno)
    }
}
