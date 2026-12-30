//! Busca alfa-beta (negamax) com aprofundamento iterativo, quiescência e limite de tempo; avaliação estática.
use super::{cancelado, Cancel, MATE};
use crate::regras::*;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const INF: i32 = 1_000_000;
const VALOR: [i32; 7] = [0, 100, 320, 330, 500, 900, 0];

/// Gerador pseudoaleatório simples (xorshift), sem dependências externas.
pub struct Rng(u64);
impl Rng {
    pub fn novo() -> Rng {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(88172645463325252);
        Rng((n ^ 0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn abaixo(&mut self, n: usize) -> usize {
        (self.u64() % n.max(1) as u64) as usize
    }
    fn unif(&mut self) -> f64 {
        ((self.u64() >> 11) as f64 + 1.0) / ((1u64 << 53) as f64 + 2.0)
    }
    pub fn gauss(&mut self) -> f64 {
        let (u1, u2) = (self.unif(), self.unif());
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

/// Avaliação estática em centipeões do ponto de vista das brancas: material + centro, peões avançados e rei.
pub fn avaliar(p: &Posicao) -> i32 {
    let damas = p.b.iter().filter(|v| v.abs() == Q).count();
    let mut pontos = 0;
    for sq in 0..64usize {
        let v = p.b[sq];
        if v == 0 {
            continue;
        }
        let tipo = v.unsigned_abs() as usize;
        let lado = if v > 0 { 1 } else { -1 };
        let (linha, coluna) = ((sq / 8) as i32, (sq % 8) as i32);
        let centro = 14 - ((2 * linha - 7).abs() + (2 * coluna - 7).abs());
        let bonus = match tipo {
            1 => centro + 6 * (if v > 0 { 6 - linha } else { linha - 1 }),
            2 => 3 * centro,
            3 => 2 * centro,
            6 => {
                if damas == 0 {
                    4 * centro
                } else if linha == (if v > 0 { 7 } else { 0 }) && (coluna <= 2 || coluna >= 6) {
                    30
                } else {
                    0
                }
            }
            _ => 0,
        };
        pontos += lado * (VALOR[tipo] + bonus);
    }
    pontos
}

type Res = Result<i32, ()>;

pub struct Busca {
    cancel: Cancel,
    prazo: Instant,
    nos: u64,
    /// Pontuação (de quem joga) da última profundidade completa.
    pub ultima: i32,
    visao: bool,
    rng: Rng,
}

impl Busca {
    pub fn nova(cancel: Cancel) -> Busca {
        Busca { cancel, prazo: Instant::now(), nos: 0, ultima: 0, visao: true, rng: Rng::novo() }
    }

    fn tempo(&mut self) -> Result<(), ()> {
        self.nos += 1;
        if self.nos & 2047 == 0 && (cancelado(&self.cancel) || Instant::now() > self.prazo) {
            Err(())
        } else {
            Ok(())
        }
    }

    fn ordenar(p: &Posicao, lances: &[Lance], principal: Option<Lance>) -> Vec<Lance> {
        let mut v: Vec<(i32, Lance)> = lances
            .iter()
            .map(|&m| {
                let (d, pa) = (de(m), para(m));
                let mut vitima = p.b[pa].unsigned_abs() as i32;
                if vitima == 0 && p.b[d].abs() == P && pa as i32 == p.ep {
                    vitima = 1;
                }
                let mut sc = if vitima != 0 { 1000 + 10 * vitima - p.b[d].unsigned_abs() as i32 } else { 0 };
                if promo(m) != 0 {
                    sc += 900 + promo(m) as i32;
                }
                if Some(m) == principal {
                    sc += 100_000;
                }
                (sc, m)
            })
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v.into_iter().map(|(_, m)| m).collect()
    }

    fn quiescencia(&mut self, p: &Posicao, mut alfa: i32, beta: i32, ply: i32) -> Res {
        self.tempo()?;
        let parado = avaliar(p) * if p.brancas { 1 } else { -1 };
        if parado >= beta {
            return Ok(parado);
        }
        if parado > alfa {
            alfa = parado;
        }
        if ply >= 40 {
            return Ok(parado);
        }
        for m in Self::ordenar(p, &p.legais(true), None) {
            let sc = -self.quiescencia(&p.fazer(m), -beta, -alfa, ply + 1)?;
            if sc >= beta {
                return Ok(sc);
            }
            if sc > alfa {
                alfa = sc;
            }
        }
        Ok(alfa)
    }

    fn negamax(&mut self, p: &Posicao, mut prof: i32, mut alfa: i32, beta: i32, ply: i32) -> Res {
        self.tempo()?;
        if p.meio >= 100 {
            return Ok(0);
        }
        let xeque = p.em_xeque();
        if self.visao && xeque && ply < 40 {
            prof += 1;
        }
        if prof <= 0 {
            return if self.visao { self.quiescencia(p, alfa, beta, ply) } else { Ok(avaliar(p) * if p.brancas { 1 } else { -1 }) };
        }
        let lances = p.legais(false);
        if lances.is_empty() {
            return Ok(if xeque { -MATE + ply } else { 0 });
        }
        let mut melhor = -INF;
        for m in Self::ordenar(p, &lances, None) {
            let sc = -self.negamax(&p.fazer(m), prof - 1, -beta, -alfa, ply + 1)?;
            if sc > melhor {
                melhor = sc;
            }
            if sc > alfa {
                alfa = sc;
            }
            if alfa >= beta {
                break;
            }
        }
        Ok(melhor)
    }

    /// Melhor lance por aprofundamento iterativo (até `prof_max` ou até acabar o tempo / ser cancelado).
    pub fn melhor_lance(&mut self, p: &Posicao, prof_max: i32, tempo_ms: u64, chance_aleatoria: u32) -> Option<Lance> {
        let mut lances = p.legais(false);
        self.ultima = avaliar(p) * if p.brancas { 1 } else { -1 };
        if lances.len() <= 1 {
            return lances.first().copied();
        }
        if (self.rng.abaixo(100) as u32) < chance_aleatoria {
            let i = self.rng.abaixo(lances.len());
            return Some(lances[i]);
        }
        for i in (1..lances.len()).rev() {
            let j = self.rng.abaixo(i + 1);
            lances.swap(i, j);
        }
        self.visao = true;
        self.prazo = Instant::now() + Duration::from_millis(tempo_ms);
        let mut melhor = lances[0];
        'prof: for d in 1..=prof_max {
            let mut melhor_rodada = melhor;
            let mut pontos = -INF;
            for m in Self::ordenar(p, &lances, Some(melhor)) {
                let filho = p.fazer(m);
                let sc = match self.negamax(&filho, d - 1, -INF, -pontos.max(-INF + 1), 1) {
                    Ok(v) => -v,
                    Err(()) => break 'prof,
                };
                if sc > pontos {
                    pontos = sc;
                    melhor_rodada = m;
                }
            }
            melhor = melhor_rodada;
            self.ultima = pontos;
            if pontos.abs() > MATE - 100 {
                break;
            }
        }
        Some(melhor)
    }

    /// Lance "humano" para os níveis fracos: profundidade fixa, nota exata de cada lance e erro simulado (ruído gaussiano).
    pub fn melhor_lance_humano(&mut self, p: &Posicao, prof: i32, visao_tatica: bool, ruido_cp: i32, chance_aleatoria: u32, tempo_ms: u64) -> Option<Lance> {
        let lances = p.legais(false);
        self.ultima = avaliar(p) * if p.brancas { 1 } else { -1 };
        if lances.len() <= 1 {
            return lances.first().copied();
        }
        if (self.rng.abaixo(100) as u32) < chance_aleatoria {
            let i = self.rng.abaixo(lances.len());
            return Some(lances[i]);
        }
        self.visao = visao_tatica;
        self.prazo = Instant::now() + Duration::from_millis(tempo_ms);
        let mut escolhido = lances[0];
        let mut melhor_nota = f64::MIN;
        let mut melhor_pontuacao = -INF;
        for &m in lances.iter() {
            let sc = match self.negamax(&p.fazer(m), prof - 1, -INF, INF, 1) {
                Ok(v) => -v,
                Err(()) => break,
            };
            let nota = sc as f64 + self.rng.gauss() * ruido_cp as f64;
            if nota > melhor_nota {
                melhor_nota = nota;
                escolhido = m;
            }
            if sc > melhor_pontuacao {
                melhor_pontuacao = sc;
                self.ultima = sc;
            }
        }
        self.visao = true;
        Some(escolhido)
    }
}
