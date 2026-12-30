//! Estado de uma partida: posição atual, histórico (para desfazer) e detecção do fim.
use super::posicao::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fim {
    Nenhum,
    XequeMate,
    Afogamento,
    CinquentaLances,
    Repeticao,
    MaterialInsuficiente,
}

#[derive(Clone)]
pub struct Partida {
    pub atual: Posicao,
    anteriores: Vec<Posicao>,
    pub uci: Vec<String>,
    pub san: Vec<String>,
    pub fim: Fim,
}

impl Partida {
    pub fn nova() -> Partida {
        Partida { atual: Posicao::inicial(), anteriores: Vec::new(), uci: Vec::new(), san: Vec::new(), fim: Fim::Nenhum }
    }

    pub fn jogar(&mut self, m: Lance) {
        let mut notacao = self.atual.san_pt(m);
        self.anteriores.push(self.atual.clone());
        self.uci.push(self.atual.lance_para_uci(m));
        self.atual = self.atual.fazer(m);
        if self.atual.em_xeque() {
            notacao.push(if self.atual.legais(false).is_empty() { '#' } else { '+' });
        }
        self.san.push(notacao);
        self.atualizar_fim();
    }

    pub fn desfazer(&mut self) {
        if let Some(p) = self.anteriores.pop() {
            self.atual = p;
            self.uci.pop();
            self.san.pop();
            self.atualizar_fim();
        }
    }

    pub fn reiniciar(&mut self) {
        *self = Partida::nova();
    }

    fn atualizar_fim(&mut self) {
        self.fim = if self.atual.legais(false).is_empty() {
            if self.atual.em_xeque() { Fim::XequeMate } else { Fim::Afogamento }
        } else if self.atual.meio >= 100 {
            Fim::CinquentaLances
        } else if self.atual.material_insuficiente() {
            Fim::MaterialInsuficiente
        } else {
            let chave = self.atual.chave();
            let rep = self.anteriores.iter().filter(|p| p.chave() == chave).count();
            if rep >= 2 { Fim::Repeticao } else { Fim::Nenhum }
        };
    }

    pub fn eh_fim(&self) -> bool {
        self.fim != Fim::Nenhum
    }

    pub fn total(&self) -> usize {
        self.uci.len()
    }

    pub fn lances_uci(&self) -> String {
        self.uci.join(" ")
    }

    pub fn texto_fim(&self) -> String {
        match self.fim {
            Fim::XequeMate => format!("Xeque-mate! Vitória das {}.", if self.atual.brancas { "Pretas" } else { "Brancas" }),
            Fim::Afogamento => "Empate por afogamento.".into(),
            Fim::CinquentaLances => "Empate pela regra dos 50 lances.".into(),
            Fim::Repeticao => "Empate por tripla repetição.".into(),
            Fim::MaterialInsuficiente => "Empate por material insuficiente.".into(),
            Fim::Nenhum => String::new(),
        }
    }
}
