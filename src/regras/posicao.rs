//! Posição imutável e geração de lances legais.
//! Casas 0..63: `linha * 8 + coluna`, linha 0 = 8ª fileira (pretas), coluna 0 = "a".
//! Peças: positivo = brancas, negativo = pretas. Lance = `de | para << 6 | promoção << 12`.

pub const P: i8 = 1;
pub const N: i8 = 2;
pub const B: i8 = 3;
pub const R: i8 = 4;
pub const Q: i8 = 5;
pub const K: i8 = 6;

pub type Lance = u32;
pub const LETRAS_PT: [&str; 7] = ["", "", "C", "B", "T", "D", "R"];
pub const LETRAS_EN: [&str; 7] = ["", "", "N", "B", "R", "Q", "K"];

const DR: [i32; 8] = [-1, -1, -1, 0, 0, 1, 1, 1];
const DC: [i32; 8] = [-1, 0, 1, -1, 1, -1, 0, 1];
const NR: [i32; 8] = [-2, -2, -1, -1, 1, 1, 2, 2];
const NC: [i32; 8] = [-1, 1, -2, 2, -2, 2, -1, 1];

pub fn mk(de: usize, para: usize, promo: i8) -> Lance {
    (de as u32) | ((para as u32) << 6) | ((promo as u32) << 12)
}
pub fn de(m: Lance) -> usize {
    (m & 63) as usize
}
pub fn para(m: Lance) -> usize {
    ((m >> 6) & 63) as usize
}
pub fn promo(m: Lance) -> i8 {
    (m >> 12) as i8
}
pub fn nome_casa(sq: usize) -> String {
    format!("{}{}", (b'a' + (sq % 8) as u8) as char, 8 - sq / 8)
}
fn dentro(r: i32, c: i32) -> bool {
    (0..8).contains(&r) && (0..8).contains(&c)
}
fn mascara(sq: usize) -> u8 {
    match sq {
        60 => 3,
        56 => 2,
        63 => 1,
        4 => 12,
        0 => 8,
        7 => 4,
        _ => 0,
    }
}

#[derive(Clone, Debug)]
pub struct Posicao {
    pub b: [i8; 64],
    pub brancas: bool,
    /// Direitos de roque: 1 = O-O brancas, 2 = O-O-O brancas, 4 = O-O pretas, 8 = O-O-O pretas.
    pub cr: u8,
    /// Casa de en passant ou -1.
    pub ep: i32,
    /// Meios-lances desde a última captura/lance de peão.
    pub meio: u32,
}

impl Posicao {
    pub fn inicial() -> Posicao {
        let fundo = [R, N, B, Q, K, B, N, R];
        let mut b = [0i8; 64];
        for c in 0..8 {
            b[c] = -fundo[c];
            b[8 + c] = -P;
            b[48 + c] = P;
            b[56 + c] = fundo[c];
        }
        Posicao { b, brancas: true, cr: 15, ep: -1, meio: 0 }
    }

    pub fn de_fen(fen: &str) -> Posicao {
        let t: Vec<&str> = fen.split_whitespace().collect();
        let mut b = [0i8; 64];
        let mut sq = 0usize;
        for ch in t[0].chars() {
            if ch == '/' {
                continue;
            }
            if let Some(d) = ch.to_digit(10) {
                sq += d as usize;
                continue;
            }
            let tipo = "pnbrqk".find(ch.to_ascii_lowercase()).map(|i| i as i8 + 1).unwrap_or(0);
            if sq < 64 {
                b[sq] = if ch.is_ascii_uppercase() { tipo } else { -tipo };
            }
            sq += 1;
        }
        let brancas = t.get(1).map_or(true, |s| *s == "w");
        let rq = t.get(2).copied().unwrap_or("-");
        let cr = (rq.contains('K') as u8)
            | ((rq.contains('Q') as u8) << 1)
            | ((rq.contains('k') as u8) << 2)
            | ((rq.contains('q') as u8) << 3);
        let ep = match t.get(3) {
            Some(s) if *s != "-" && s.len() == 2 => {
                let by = s.as_bytes();
                (8 - (by[1] as i32 - b'0' as i32)) * 8 + (by[0] as i32 - b'a' as i32)
            }
            _ => -1,
        };
        let meio = t.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
        Posicao { b, brancas, cr, ep, meio }
    }

    pub fn para_fen(&self) -> String {
        let mut s = String::new();
        for r in 0..8 {
            let mut vazias = 0;
            for c in 0..8 {
                let v = self.b[r * 8 + c];
                if v == 0 {
                    vazias += 1;
                    continue;
                }
                if vazias > 0 {
                    s.push_str(&vazias.to_string());
                    vazias = 0;
                }
                let ch = ['?', 'P', 'N', 'B', 'R', 'Q', 'K'][v.unsigned_abs() as usize];
                s.push(if v > 0 { ch } else { ch.to_ascii_lowercase() });
            }
            if vazias > 0 {
                s.push_str(&vazias.to_string());
            }
            if r < 7 {
                s.push('/');
            }
        }
        s.push_str(if self.brancas { " w " } else { " b " });
        let mut rq = String::new();
        for (bit, ch) in [(1u8, 'K'), (2, 'Q'), (4, 'k'), (8, 'q')] {
            if self.cr & bit != 0 {
                rq.push(ch);
            }
        }
        s.push_str(if rq.is_empty() { "-" } else { rq.as_str() });
        s.push(' ');
        s.push_str(&if self.ep < 0 { "-".to_string() } else { nome_casa(self.ep as usize) });
        s.push_str(&format!(" {} 1", self.meio));
        s
    }

    pub fn atacada(&self, sq: usize, pelas_brancas: bool) -> bool {
        let (r, c) = ((sq / 8) as i32, (sq % 8) as i32);
        let s: i8 = if pelas_brancas { 1 } else { -1 };
        let pr = if pelas_brancas { r + 1 } else { r - 1 };
        if (0..8).contains(&pr) {
            for dc in [-1, 1] {
                let cc = c + dc;
                if (0..8).contains(&cc) && self.b[(pr * 8 + cc) as usize] == s * P {
                    return true;
                }
            }
        }
        for i in 0..8 {
            let (rr, cc) = (r + NR[i], c + NC[i]);
            if dentro(rr, cc) && self.b[(rr * 8 + cc) as usize] == s * N {
                return true;
            }
            let (rr, cc) = (r + DR[i], c + DC[i]);
            if dentro(rr, cc) && self.b[(rr * 8 + cc) as usize] == s * K {
                return true;
            }
        }
        for d in 0..8 {
            let diag = DR[d] != 0 && DC[d] != 0;
            let (mut rr, mut cc) = (r + DR[d], c + DC[d]);
            while dentro(rr, cc) {
                let p = self.b[(rr * 8 + cc) as usize];
                if p != 0 {
                    if p * s > 0 {
                        let t = p.abs();
                        if t == Q || t == (if diag { B } else { R }) {
                            return true;
                        }
                    }
                    break;
                }
                rr += DR[d];
                cc += DC[d];
            }
        }
        false
    }

    /// Tipos (1..6) das peças que atacam a casa, do menos para o mais valioso (ignora raios-X).
    pub fn atacantes(&self, sq: usize, pelas_brancas: bool, excluir: i32) -> Vec<i8> {
        let mut r: Vec<i8> = Vec::new();
        let (linha, coluna) = ((sq / 8) as i32, (sq % 8) as i32);
        let s: i8 = if pelas_brancas { 1 } else { -1 };
        let pr = if pelas_brancas { linha + 1 } else { linha - 1 };
        if (0..8).contains(&pr) {
            for dc in [-1, 1] {
                let cc = coluna + dc;
                if (0..8).contains(&cc) {
                    let o = pr * 8 + cc;
                    if o != excluir && self.b[o as usize] == s * P {
                        r.push(P);
                    }
                }
            }
        }
        for i in 0..8 {
            let (rr, cc) = (linha + NR[i], coluna + NC[i]);
            if dentro(rr, cc) && rr * 8 + cc != excluir && self.b[(rr * 8 + cc) as usize] == s * N {
                r.push(N);
            }
            let (rr, cc) = (linha + DR[i], coluna + DC[i]);
            if dentro(rr, cc) && rr * 8 + cc != excluir && self.b[(rr * 8 + cc) as usize] == s * K {
                r.push(K);
            }
        }
        for d in 0..8 {
            let diag = DR[d] != 0 && DC[d] != 0;
            let (mut rr, mut cc) = (linha + DR[d], coluna + DC[d]);
            while dentro(rr, cc) {
                let o = rr * 8 + cc;
                let p = if o == excluir { 0 } else { self.b[o as usize] };
                if p != 0 {
                    let t = p.abs();
                    if p * s > 0 && (t == Q || t == (if diag { B } else { R })) {
                        r.push(t);
                    }
                    break;
                }
                rr += DR[d];
                cc += DC[d];
            }
        }
        r.sort();
        r
    }

    pub fn casa_rei(&self, branca: bool) -> Option<usize> {
        let k = if branca { K } else { -K };
        self.b.iter().position(|&v| v == k)
    }

    pub fn em_xeque(&self) -> bool {
        match self.casa_rei(self.brancas) {
            Some(rei) => self.atacada(rei, !self.brancas),
            None => false,
        }
    }

    fn add_peao(o: &mut Vec<Lance>, de: usize, para: usize, promocao: bool) {
        if promocao {
            for t in [Q, R, B, N] {
                o.push(mk(de, para, t));
            }
        } else {
            o.push(mk(de, para, 0));
        }
    }

    fn gerar_pseudo(&self, so_capturas: bool) -> Vec<Lance> {
        let mut o: Vec<Lance> = Vec::with_capacity(48);
        let s: i8 = if self.brancas { 1 } else { -1 };
        for sq in 0..64usize {
            let p = self.b[sq];
            if p * s <= 0 {
                continue;
            }
            let t = p.abs();
            let (r, c) = ((sq / 8) as i32, (sq % 8) as i32);
            if t == P {
                let dr: i32 = if self.brancas { -1 } else { 1 };
                let inicio = if self.brancas { 6 } else { 1 };
                let ultima = if self.brancas { 0 } else { 7 };
                let r1 = r + dr;
                if self.b[(r1 * 8 + c) as usize] == 0 {
                    Self::add_peao(&mut o, sq, (r1 * 8 + c) as usize, r1 == ultima);
                    if r == inicio && self.b[((r + 2 * dr) * 8 + c) as usize] == 0 {
                        o.push(mk(sq, ((r + 2 * dr) * 8 + c) as usize, 0));
                    }
                }
                for dc in [-1, 1] {
                    let cc = c + dc;
                    if !(0..8).contains(&cc) {
                        continue;
                    }
                    let pa = (r1 * 8 + cc) as usize;
                    if self.b[pa] * s < 0 {
                        Self::add_peao(&mut o, sq, pa, r1 == ultima);
                    } else if pa as i32 == self.ep {
                        o.push(mk(sq, pa, 0));
                    }
                }
            } else if t == N || t == K {
                for i in 0..8 {
                    let (rr, cc) = if t == N { (r + NR[i], c + NC[i]) } else { (r + DR[i], c + DC[i]) };
                    if dentro(rr, cc) && self.b[(rr * 8 + cc) as usize] * s <= 0 {
                        o.push(mk(sq, (rr * 8 + cc) as usize, 0));
                    }
                }
                if t == K && !so_capturas {
                    self.roques(&mut o, sq);
                }
            } else {
                for d in 0..8 {
                    let diag = DR[d] != 0 && DC[d] != 0;
                    if (t == B && !diag) || (t == R && diag) {
                        continue;
                    }
                    let (mut rr, mut cc) = (r + DR[d], c + DC[d]);
                    while dentro(rr, cc) {
                        let q = self.b[(rr * 8 + cc) as usize];
                        if q * s <= 0 {
                            o.push(mk(sq, (rr * 8 + cc) as usize, 0));
                        }
                        if q != 0 {
                            break;
                        }
                        rr += DR[d];
                        cc += DC[d];
                    }
                }
            }
        }
        o
    }

    fn roques(&self, o: &mut Vec<Lance>, sq: usize) {
        let b = &self.b;
        if self.brancas && sq == 60 {
            if self.cr & 1 != 0 && b[61] == 0 && b[62] == 0 && b[63] == R
                && !self.atacada(60, false) && !self.atacada(61, false) && !self.atacada(62, false)
            {
                o.push(mk(60, 62, 0));
            }
            if self.cr & 2 != 0 && b[59] == 0 && b[58] == 0 && b[57] == 0 && b[56] == R
                && !self.atacada(60, false) && !self.atacada(59, false) && !self.atacada(58, false)
            {
                o.push(mk(60, 58, 0));
            }
        } else if !self.brancas && sq == 4 {
            if self.cr & 4 != 0 && b[5] == 0 && b[6] == 0 && b[7] == -R
                && !self.atacada(4, true) && !self.atacada(5, true) && !self.atacada(6, true)
            {
                o.push(mk(4, 6, 0));
            }
            if self.cr & 8 != 0 && b[3] == 0 && b[2] == 0 && b[1] == 0 && b[0] == -R
                && !self.atacada(4, true) && !self.atacada(3, true) && !self.atacada(2, true)
            {
                o.push(mk(4, 2, 0));
            }
        }
    }

    /// Captura ou promoção (usado na busca de quiescência).
    pub fn eh_captura(&self, m: Lance) -> bool {
        self.b[para(m)] != 0 || promo(m) != 0 || self.captura_real(m)
    }

    /// Captura de verdade (inclui en passant; promoção sozinha não conta).
    pub fn captura_real(&self, m: Lance) -> bool {
        let (d, p) = (de(m), para(m));
        self.b[p] != 0 || (self.b[d].abs() == P && p as i32 == self.ep && d % 8 != p % 8)
    }

    pub fn legais(&self, so_capturas: bool) -> Vec<Lance> {
        let mut r = Vec::with_capacity(40);
        for m in self.gerar_pseudo(so_capturas) {
            if so_capturas && !self.eh_captura(m) {
                continue;
            }
            let q = self.fazer(m);
            if let Some(rei) = q.casa_rei(self.brancas) {
                if !q.atacada(rei, !self.brancas) {
                    r.push(m);
                }
            }
        }
        r
    }

    pub fn fazer(&self, m: Lance) -> Posicao {
        let (d, p, pr) = (de(m), para(m), promo(m));
        let mut nb = self.b;
        let peca = nb[d];
        let s: i8 = if peca > 0 { 1 } else { -1 };
        let t = peca.abs();
        let captura = nb[p];
        nb[p] = peca;
        nb[d] = 0;
        let mut novo_ep = -1;
        let novo_meio = if t == P || captura != 0 { 0 } else { self.meio + 1 };
        if t == P {
            if p as i32 == self.ep && captura == 0 && d % 8 != p % 8 {
                let idx = if self.brancas { p + 8 } else { p - 8 };
                nb[idx] = 0;
            }
            if (p as i32 - d as i32).abs() == 16 {
                novo_ep = ((d + p) / 2) as i32;
            }
            if pr != 0 {
                nb[p] = s * pr;
            }
        }
        if t == K && (p as i32 - d as i32).abs() == 2 {
            if p > d {
                nb[p - 1] = nb[p + 1];
                nb[p + 1] = 0;
            } else {
                nb[p + 1] = nb[p - 2];
                nb[p - 2] = 0;
            }
        }
        Posicao { b: nb, brancas: !self.brancas, cr: self.cr & !mascara(d) & !mascara(p), ep: novo_ep, meio: novo_meio }
    }

    /// Identifica a posição (tabuleiro, vez, roques, en passant) para detectar repetições.
    pub fn chave(&self) -> String {
        format!("{:?}{}{}{}", self.b, self.brancas, self.cr, self.ep)
    }

    pub fn material_insuficiente(&self) -> bool {
        let mut menores = 0;
        for v in self.b.iter() {
            let t = v.abs();
            if t == P || t == R || t == Q {
                return false;
            }
            if t == N || t == B {
                menores += 1;
            }
        }
        menores <= 1
    }

    pub fn lance_para_uci(&self, m: Lance) -> String {
        let mut s = format!("{}{}", nome_casa(de(m)), nome_casa(para(m)));
        let pr = promo(m);
        if pr != 0 {
            s.push(['?', '?', 'n', 'b', 'r', 'q'][pr as usize]);
        }
        s
    }

    /// Converte "e2e4" (ou "e7e8q") no lance legal correspondente.
    pub fn uci_para_lance(&self, uci: &str) -> Option<Lance> {
        let by = uci.as_bytes();
        if by.len() < 4 {
            return None;
        }
        let d = (8 - (by[1] as i32 - b'0' as i32)) * 8 + (by[0] as i32 - b'a' as i32);
        let p = (8 - (by[3] as i32 - b'0' as i32)) * 8 + (by[2] as i32 - b'a' as i32);
        if !(0..64).contains(&d) || !(0..64).contains(&p) {
            return None;
        }
        let pr = if by.len() > 4 {
            match by[4] {
                b'q' => Q,
                b'r' => R,
                b'b' => B,
                b'n' => N,
                _ => 0,
            }
        } else {
            0
        };
        self.legais(false).into_iter().find(|&m| de(m) == d as usize && para(m) == p as usize && promo(m) == pr)
    }

    /// Notação algébrica com as letras indicadas (sem "+" / "#").
    pub fn san(&self, m: Lance, letras: &[&str; 7]) -> String {
        let (d, p, pr) = (de(m), para(m), promo(m));
        let peca = self.b[d].unsigned_abs() as usize;
        let dest = nome_casa(p);
        if peca == K as usize && (p as i32 - d as i32).abs() == 2 {
            return (if p > d { "O-O" } else { "O-O-O" }).to_string();
        }
        let captura = self.captura_real(m);
        let mut sb = String::new();
        if peca == P as usize {
            if captura {
                sb.push((b'a' + (d % 8) as u8) as char);
                sb.push('x');
            }
            sb.push_str(&dest);
            if pr != 0 {
                sb.push('=');
                sb.push_str(letras[pr as usize]);
            }
        } else {
            sb.push_str(letras[peca]);
            let (mut outro, mut mesma_col, mut mesma_lin) = (false, false, false);
            for o in self.legais(false) {
                let od = de(o);
                if o == m || para(o) != p || od == d || self.b[od].unsigned_abs() as usize != peca {
                    continue;
                }
                outro = true;
                if od % 8 == d % 8 {
                    mesma_col = true;
                }
                if od / 8 == d / 8 {
                    mesma_lin = true;
                }
            }
            if outro {
                if !mesma_col {
                    sb.push((b'a' + (d % 8) as u8) as char);
                } else if !mesma_lin {
                    sb.push_str(&(8 - d / 8).to_string());
                } else {
                    sb.push_str(&nome_casa(d));
                }
            }
            if captura {
                sb.push('x');
            }
            sb.push_str(&dest);
        }
        sb
    }

    pub fn san_pt(&self, m: Lance) -> String {
        self.san(m, &LETRAS_PT)
    }

    /// Notação em português com "+" (xeque) ou "#" (xeque-mate).
    pub fn san_completo(&self, m: Lance) -> String {
        let mut s = self.san_pt(m);
        let depois = self.fazer(m);
        if depois.em_xeque() {
            s.push(if depois.legais(false).is_empty() { '#' } else { '+' });
        }
        s
    }
}
