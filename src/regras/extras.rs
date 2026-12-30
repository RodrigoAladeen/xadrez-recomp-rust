//! Material (pontos e peças capturadas) e avaliação estática de trocas (SEE).
use super::posicao::*;

const PONTOS: [i32; 7] = [0, 1, 3, 3, 5, 9, 0];
const INICIAL: [usize; 6] = [0, 8, 2, 2, 2, 1];
pub const VALOR: [i32; 7] = [0, 100, 320, 330, 500, 900, 20000];

pub struct Material {
    pub pontos_brancas: i32,
    pub pontos_pretas: i32,
    /// Tipos (1..5) das peças pretas capturadas pelas brancas, da mais valiosa para a menos.
    pub cap_pelas_brancas: Vec<usize>,
    pub cap_pelas_pretas: Vec<usize>,
}

impl Material {
    pub fn saldo(&self) -> i32 {
        self.pontos_brancas - self.pontos_pretas
    }

    /// As peças capturadas são a diferença para a posição inicial (após promoções pode ficar levemente distorcida).
    pub fn calcular(p: &Posicao) -> Material {
        let mut cont = [[0usize; 7]; 2];
        let (mut pb, mut pp) = (0, 0);
        for &v in p.b.iter() {
            if v == 0 {
                continue;
            }
            let t = v.unsigned_abs() as usize;
            if v > 0 {
                cont[0][t] += 1;
                pb += PONTOS[t];
            } else {
                cont[1][t] += 1;
                pp += PONTOS[t];
            }
        }
        let (mut cb, mut cp) = (Vec::new(), Vec::new());
        for t in (1..=5usize).rev() {
            for _ in 0..INICIAL[t].saturating_sub(cont[1][t]) {
                cb.push(t);
            }
            for _ in 0..INICIAL[t].saturating_sub(cont[0][t]) {
                cp.push(t);
            }
        }
        Material { pontos_brancas: pb, pontos_pretas: pp, cap_pelas_brancas: cb, cap_pelas_pretas: cp }
    }
}

/// Quanto material (centipeões, de quem joga) o lance ganha ou perde na sequência de capturas da casa. Aproximado.
pub fn see(p: &Posicao, m: Lance) -> i32 {
    let (d, pa, pr) = (de(m), para(m), promo(m));
    let movido = p.b[d].unsigned_abs() as usize;
    let mut capturado = p.b[pa].unsigned_abs() as usize;
    if capturado == 0 && movido == 1 && pa as i32 == p.ep && d % 8 != pa % 8 {
        capturado = 1;
    }
    let meus = p.atacantes(pa, p.brancas, d as i32);
    let deles = p.atacantes(pa, !p.brancas, -1);
    let mut ganho = [0i32; 40];
    let mut n = 0usize;
    ganho[0] = VALOR[capturado] + if pr != 0 { VALOR[pr as usize] - VALOR[1] } else { 0 };
    let mut na_casa = if pr != 0 { VALOR[pr as usize] } else { VALOR[movido] };
    let (mut im, mut id) = (0usize, 0usize);
    let mut vez_deles = true;
    while n < 38 {
        if vez_deles {
            if id >= deles.len() {
                break;
            }
            n += 1;
            ganho[n] = na_casa - ganho[n - 1];
            na_casa = VALOR[deles[id] as usize];
            id += 1;
        } else {
            if im >= meus.len() {
                break;
            }
            n += 1;
            ganho[n] = na_casa - ganho[n - 1];
            na_casa = VALOR[meus[im] as usize];
            im += 1;
        }
        vez_deles = !vez_deles;
    }
    for k in (1..=n).rev() {
        ganho[k - 1] = -std::cmp::max(-ganho[k - 1], ganho[k]);
    }
    ganho[0]
}
