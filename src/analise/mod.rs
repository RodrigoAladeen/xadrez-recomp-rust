//! Análise de partidas: classificação dos lances, explicações em português e análise paralela de uma partida inteira.
//! A posição de índice `i` é a que existe depois de `i` lances; o lance `i` leva da posição `i` para a `i+1`
//! e foi jogado pelas brancas quando `i` é par.
use crate::abertura;
use crate::motor::{cancelado, eh_mate, lances_ate_mate, novo_cancel, Cancel, Motor, ResultadoBusca};
use crate::regras::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

// ---------------------------------------------------------------- formatação (nunca fala em "mate em N")

pub const LIMITE_CP: i32 = 1500;
pub fn limitar(cp: i32) -> i32 {
    cp.clamp(-LIMITE_CP, LIMITE_CP)
}
/// Ex.: "+0.32" (valores extremos são limitados a ±15.00).
pub fn formatar(cp: i32) -> String {
    format!("{:+.2}", limitar(cp) as f64 / 100.0)
}
pub fn formatar_curto(cp: i32) -> String {
    format!("{:+.1}", limitar(cp) as f64 / 100.0)
}
pub fn descricao(cp: i32) -> String {
    let lado = if cp > 0 { "das brancas" } else { "das pretas" };
    match cp.abs() {
        0..=29 => "Posição equilibrada".to_string(),
        30..=99 => format!("Leve vantagem {}", lado),
        100..=299 => format!("Vantagem clara {}", lado),
        _ => format!("Vantagem decisiva {}", lado),
    }
}
/// Chances de vitória (0 a 100) das brancas para uma avaliação em centipeões.
pub fn chances_de_vitoria(cp: i32) -> f64 {
    50.0 + 50.0 * (2.0 / (1.0 + (-0.00368208 * cp as f64).exp()) - 1.0)
}

// ---------------------------------------------------------------- classificação

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Classificacao {
    Brilhante,
    Melhor,
    Bom,
    Teoria,
    Imprecisao,
    Erro,
    Gafe,
}

impl Classificacao {
    pub const TODAS: [Classificacao; 7] = [
        Classificacao::Brilhante,
        Classificacao::Melhor,
        Classificacao::Bom,
        Classificacao::Teoria,
        Classificacao::Imprecisao,
        Classificacao::Erro,
        Classificacao::Gafe,
    ];
    pub fn indice(self) -> usize {
        self as usize
    }
    pub fn simbolo(self) -> &'static str {
        match self {
            Classificacao::Brilhante => "!!",
            Classificacao::Melhor => "!",
            Classificacao::Imprecisao => "?!",
            Classificacao::Erro => "?",
            Classificacao::Gafe => "??",
            _ => "",
        }
    }
    pub fn rotulo(self) -> &'static str {
        match self {
            Classificacao::Brilhante => "Brilhante",
            Classificacao::Melhor => "Melhor lance",
            Classificacao::Bom => "Bom lance",
            Classificacao::Teoria => "Teoria da abertura",
            Classificacao::Imprecisao => "Imprecisão",
            Classificacao::Erro => "Erro",
            Classificacao::Gafe => "Gafe",
        }
    }
    pub fn rgb(self) -> (u8, u8, u8) {
        match self {
            Classificacao::Brilhante => (0x1B, 0xAC, 0xA6),
            Classificacao::Melhor => (0x6C, 0xCB, 0x7A),
            Classificacao::Bom => (0xA3, 0xD9, 0x77),
            Classificacao::Teoria => (0xC9, 0xA6, 0x6B),
            Classificacao::Imprecisao => (0xF0, 0xC2, 0x4B),
            Classificacao::Erro => (0xF2, 0x8C, 0x38),
            Classificacao::Gafe => (0xF0, 0x5A, 0x5A),
        }
    }
    pub fn e_ruim(self) -> bool {
        matches!(self, Classificacao::Imprecisao | Classificacao::Erro | Classificacao::Gafe)
    }
    /// Classificação pela perda de chances de vitória (pontos percentuais). Perto do equilíbrio,
    /// 6 pontos ≈ 0,65 peão, 12 ≈ 1,35 e 20 ≈ 2,3.
    pub fn por_perda(perda: f64) -> Classificacao {
        if perda < 1.5 {
            Classificacao::Melhor
        } else if perda < 6.0 {
            Classificacao::Bom
        } else if perda < 12.0 {
            Classificacao::Imprecisao
        } else if perda < 20.0 {
            Classificacao::Erro
        } else {
            Classificacao::Gafe
        }
    }
}

// ---------------------------------------------------------------- avaliações do jogo em andamento

#[derive(Default)]
pub struct Qualidade {
    aval: HashMap<usize, i32>,
}

impl Qualidade {
    pub fn registrar(&mut self, posicao: usize, pontos_brancas: i32) {
        self.aval.insert(posicao, pontos_brancas);
    }
    pub fn avaliacao(&self, posicao: usize) -> Option<i32> {
        self.aval.get(&posicao).copied()
    }
    pub fn descartar_apos(&mut self, ultima: usize) {
        self.aval.retain(|&k, _| k <= ultima);
    }
    pub fn limpar(&mut self) {
        self.aval.clear();
    }
    /// "?!", "?", "??" ou "" (None enquanto faltar avaliação de uma das posições).
    pub fn marca(&self, i: usize) -> Option<&'static str> {
        let (a, d) = (self.aval.get(&i)?, self.aval.get(&(i + 1))?);
        let sinal = if i % 2 == 0 { 1.0 } else { -1.0 };
        let perda = sinal * (chances_de_vitoria(limitar(*a)) - chances_de_vitoria(limitar(*d)));
        let c = Classificacao::por_perda(perda);
        Some(if c.e_ruim() { c.simbolo() } else { "" })
    }
    /// [bons, imprecisões, erros, gafes] dos lances de um lado.
    pub fn resumo(&self, brancas: bool, total: usize) -> [usize; 4] {
        let mut r = [0usize; 4];
        let mut i = if brancas { 0 } else { 1 };
        while i < total {
            match self.marca(i) {
                Some("?!") => r[1] += 1,
                Some("?") => r[2] += 1,
                Some("??") => r[3] += 1,
                Some(_) => r[0] += 1,
                None => {}
            }
            i += 2;
        }
        r
    }
}

// ---------------------------------------------------------------- explicações

const COM_ARTIGO: [&str; 7] = ["", "o peão", "o cavalo", "o bispo", "a torre", "a dama", "o rei"];

fn tipo_capturado(p: &Posicao, m: Lance) -> usize {
    let t = p.b[para(m)].unsigned_abs() as usize;
    if t == 0 { 1 } else { t }
}

fn pontos_txt(cp: i32) -> String {
    let v = cp as f64 / 100.0;
    let n = if (v - v.round()).abs() < 0.05 { format!("{:.0}", v) } else { format!("{:.1}", v) };
    format!("{} {}", n, if cp >= 200 { "pontos" } else { "ponto" })
}

fn desc_aval(cp: i32) -> &'static str {
    if cp > 300 {
        "muito favorável"
    } else if cp > 100 {
        "claramente melhor"
    } else if cp > 30 {
        "levemente melhor"
    } else if cp > -30 {
        "equilibrada"
    } else {
        "defensável"
    }
}

fn ideia_do_melhor(antes: &Posicao, melhor: Lance, san: &str) -> String {
    let (d, pa) = (de(melhor), para(melhor));
    let tipo = antes.b[d].unsigned_abs() as usize;
    if san.starts_with("O-O") {
        return "O roque deixa o rei mais seguro e coloca a torre em jogo.".into();
    }
    if san.ends_with('#') {
        return "Dá xeque-mate.".into();
    }
    if antes.captura_real(melhor) {
        return format!("Captura {} em {}.", COM_ARTIGO[tipo_capturado(antes, melhor)], nome_casa(pa));
    }
    if san.ends_with('+') {
        return "Dá xeque e mantém a iniciativa.".into();
    }
    let linha_casa = if antes.brancas { 7 } else { 0 };
    if (tipo == N as usize || tipo == B as usize) && d / 8 == linha_casa {
        return format!("Desenvolve {} para uma casa ativa.", COM_ARTIGO[tipo]);
    }
    if tipo == P as usize && [27, 28, 35, 36].contains(&pa) {
        return "Ocupa o centro com o peão.".into();
    }
    "É o lance que o motor considera mais forte aqui, mantendo melhor a coordenação das peças.".into()
}

/// Texto da explicação do lance. `melhor` = análise ANTES do lance; `depois` = análise DEPOIS dele.
fn explicar(antes: &Posicao, lance: Lance, cl: Classificacao, melhor: &ResultadoBusca, depois: &ResultadoBusca, abertura: &str) -> String {
    let pos_depois = antes.fazer(lance);
    let san_jogado = antes.san_completo(lance);
    let melhor_lance = melhor.melhor.as_deref().and_then(|u| antes.uci_para_lance(u));
    let san_melhor = melhor_lance.map(|m| antes.san_completo(m));
    let e_melhor = melhor_lance == Some(lance);
    let sinal = if antes.brancas { 1 } else { -1 };
    let (aval_antes, aval_depois) = (sinal * melhor.pontos_brancas, sinal * depois.pontos_brancas);

    match cl {
        Classificacao::Brilhante => {
            return format!(
                "Sacrifício brilhante! A peça em {} pode ser capturada, mas o motor mostra que a posição continua {} para você. \
                 Lances assim abrem mão de material para conseguir algo maior.",
                nome_casa(para(lance)),
                desc_aval(aval_depois)
            )
        }
        Classificacao::Melhor => {
            if san_jogado.ends_with('#') {
                return "Xeque-mate! Fim da partida.".into();
            }
            if e_melhor {
                return format!("É o melhor lance do motor nesta posição.{}", if san_jogado.ends_with('+') { " Além disso, dá xeque." } else { "" });
            }
            return format!(
                "Equivale ao melhor lance do motor{}: praticamente a mesma avaliação.",
                san_melhor.as_ref().map(|s| format!(" ({})", s)).unwrap_or_default()
            );
        }
        Classificacao::Teoria => return format!("Lance de teoria: {}. Bem conhecido e seguro.", abertura),
        Classificacao::Bom => {
            return match &san_melhor {
                Some(s) => format!("Lance sólido, mas {} era um pouco mais preciso ({}).", s, formatar(melhor.pontos_brancas)),
                None => "Lance sólido.".into(),
            }
        }
        _ => {}
    }

    let mut t = format!(
        "A avaliação passou de {} para {} (do ponto de vista das brancas).\n\n",
        formatar(melhor.pontos_brancas),
        formatar(depois.pontos_brancas)
    );
    let resposta = depois.melhor.as_deref().and_then(|u| pos_depois.uci_para_lance(u));
    let san_resposta = resposta.map(|m| pos_depois.san_completo(m));
    let mut motivo: Option<String> = None;

    if eh_mate(depois.pontos_brancas) && aval_depois < 0 {
        let n = lances_ate_mate(depois.pontos_brancas);
        motivo = Some(format!(
            "Permite xeque-mate em {} {}{}",
            n,
            if n == 1 { "lance" } else { "lances" },
            san_resposta.as_ref().map(|s| format!(": o adversário responde {}.", s)).unwrap_or_else(|| ".".into())
        ));
    } else if eh_mate(melhor.pontos_brancas) && aval_antes > 0 && san_melhor.is_some() {
        let n = lances_ate_mate(melhor.pontos_brancas);
        motivo = Some(format!(
            "Havia xeque-mate forçado em {} {}, começando com {}.",
            n,
            if n == 1 { "lance" } else { "lances" },
            san_melhor.clone().unwrap_or_default()
        ));
    } else if let Some(r) = resposta {
        if pos_depois.captura_real(r) {
            let ganho = see(&pos_depois, r);
            if ganho >= 100 {
                let pa = para(r);
                let defensores = pos_depois.atacantes(pa, !pos_depois.brancas, -1).len();
                motivo = Some(format!(
                    "Depois de {}, o adversário pode jogar {} e capturar {} em {}{}",
                    san_jogado,
                    san_resposta.clone().unwrap_or_default(),
                    COM_ARTIGO[tipo_capturado(&pos_depois, r)],
                    nome_casa(pa),
                    if defensores == 0 {
                        ", que ficou sem proteção.".to_string()
                    } else {
                        format!(", e mesmo com proteção a troca o favorece em cerca de {}.", pontos_txt(ganho))
                    }
                ));
            }
        }
    }
    if motivo.is_none() {
        if let Some(mm) = melhor_lance {
            if antes.captura_real(mm) && see(antes, mm) >= 100 {
                motivo = Some(format!(
                    "Perdeu a captura {}, que ganhava {} em {}.",
                    san_melhor.clone().unwrap_or_default(),
                    COM_ARTIGO[tipo_capturado(antes, mm)],
                    nome_casa(para(mm))
                ));
            }
        }
    }
    if let Some(m) = motivo {
        t.push_str(&m);
        t.push_str("\n\n");
    }
    if let (Some(s), Some(mm)) = (&san_melhor, melhor_lance) {
        t.push_str(&format!("Melhor era {} ({}). {}", s, formatar(melhor.pontos_brancas), ideia_do_melhor(antes, mm, s)));
    }
    t.trim().to_string()
}

// ---------------------------------------------------------------- análise de uma partida inteira

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NivelAnalise {
    Rapida,
    Normal,
    Profunda,
}

impl NivelAnalise {
    pub const TODOS: [NivelAnalise; 3] = [NivelAnalise::Rapida, NivelAnalise::Normal, NivelAnalise::Profunda];
    pub fn rotulo(self) -> &'static str {
        match self {
            NivelAnalise::Rapida => "Rápida (~0,3 s por posição)",
            NivelAnalise::Normal => "Normal (~1 s por posição)",
            NivelAnalise::Profunda => "Profunda (~2,5 s por posição)",
        }
    }
    pub fn tempo_ms(self) -> u64 {
        match self {
            NivelAnalise::Rapida => 300,
            NivelAnalise::Normal => 1000,
            NivelAnalise::Profunda => 2500,
        }
    }
    /// Usada pelo motor próprio (o Stockfish usa só o tempo).
    pub fn profundidade(self) -> i32 {
        match self {
            NivelAnalise::Rapida => 7,
            NivelAnalise::Normal => 8,
            NivelAnalise::Profunda => 10,
        }
    }
}

pub struct Analisador {
    pub lances_uci: Vec<String>,
    lances: Vec<Lance>,
    pub posicoes: Arc<Vec<Posicao>>,
    resultados: Arc<Mutex<Vec<Option<ResultadoBusca>>>>,
    concluidas: Arc<AtomicUsize>,
    cancel: Cancel,
    classes: Mutex<Vec<Option<Classificacao>>>,
}

fn travar<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Analisador {
    /// Refaz a partida a partir da posição inicial; falha se algum lance for ilegal.
    pub fn novo(lances_uci: &[String]) -> Result<Analisador, String> {
        let mut posicoes = vec![Posicao::inicial()];
        let mut lances = Vec::new();
        for (i, u) in lances_uci.iter().enumerate() {
            let atual = posicoes.last().cloned().ok_or("sem posição")?;
            let m = atual.uci_para_lance(u).ok_or_else(|| format!("Lance ilegal: {} (lance {})", u, i + 1))?;
            lances.push(m);
            posicoes.push(atual.fazer(m));
        }
        let n = posicoes.len();
        Ok(Analisador {
            lances_uci: lances_uci.to_vec(),
            lances,
            posicoes: Arc::new(posicoes),
            resultados: Arc::new(Mutex::new(vec![None; n])),
            concluidas: Arc::new(AtomicUsize::new(0)),
            cancel: novo_cancel(),
            classes: Mutex::new(vec![None; n]),
        })
    }

    /// Avalia todas as posições em paralelo (um analista por thread).
    pub fn iniciar(&self, motor: Arc<dyn Motor>, nivel: NivelAnalise) {
        let total = self.posicoes.len();
        let proximo = Arc::new(AtomicUsize::new(0));
        for _ in 0..motor.paralelismo().max(1) {
            let (motor, pos, res, conc, cancel, prox) =
                (motor.clone(), self.posicoes.clone(), self.resultados.clone(), self.concluidas.clone(), self.cancel.clone(), proximo.clone());
            thread::spawn(move || {
                let mut analista = motor.criar_analista();
                loop {
                    let i = prox.fetch_add(1, Ordering::SeqCst);
                    if i >= total || cancelado(&cancel) {
                        break;
                    }
                    let r = analista.analisar(&pos[i], nivel.tempo_ms(), nivel.profundidade(), &cancel);
                    if cancelado(&cancel) {
                        break;
                    }
                    let mut g = travar(&res);
                    g[i] = Some(r);
                    drop(g);
                    conc.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
    }

    pub fn cancelar(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn total(&self) -> usize {
        self.lances.len()
    }
    pub fn concluidas(&self) -> usize {
        self.concluidas.load(Ordering::SeqCst)
    }
    pub fn resultado(&self, i: usize) -> Option<ResultadoBusca> {
        travar(&self.resultados).get(i).cloned().flatten()
    }
    pub fn avaliacao(&self, i: usize) -> Option<i32> {
        self.resultado(i).map(|r| r.pontos_brancas)
    }
    pub fn pronto(&self, lance: usize) -> bool {
        self.resultado(lance).is_some() && self.resultado(lance + 1).is_some()
    }
    pub fn san(&self, lance: usize) -> String {
        self.posicoes[lance].san_completo(self.lances[lance])
    }
    pub fn melhor_san(&self, lance: usize) -> Option<String> {
        let r = self.resultado(lance)?;
        let m = self.posicoes[lance].uci_para_lance(r.melhor.as_deref()?)?;
        Some(self.posicoes[lance].san_completo(m))
    }

    fn vitoria_de_quem_joga(&self, lance: usize, pontos_brancas: i32) -> f64 {
        let b = chances_de_vitoria(limitar(pontos_brancas));
        if self.posicoes[lance].brancas { b } else { 100.0 - b }
    }

    /// Perda de chances de vitória (pontos percentuais) de quem jogou, nunca negativa.
    pub fn perda_percentual(&self, lance: usize) -> f64 {
        let (Some(a), Some(d)) = (self.resultado(lance), self.resultado(lance + 1)) else { return 0.0 };
        if a.melhor.as_deref() == Some(self.lances_uci[lance].as_str()) {
            return 0.0;
        }
        (self.vitoria_de_quem_joga(lance, a.pontos_brancas) - self.vitoria_de_quem_joga(lance, d.pontos_brancas)).max(0.0)
    }

    /// Entrega uma peça (cavalo ou mais) numa troca desfavorável e, mesmo assim, é o melhor lance e não perde.
    fn e_sacrificio(&self, lance: usize, aval_antes: i32, aval_depois: i32) -> bool {
        let p = &self.posicoes[lance];
        let m = self.lances[lance];
        let tipo = p.b[de(m)].unsigned_abs() as usize;
        if VALOR_PECA[tipo] < 300 || tipo == K as usize {
            return false;
        }
        let depois = &self.posicoes[lance + 1];
        if depois.em_xeque() && depois.legais(false).is_empty() {
            return false;
        }
        see(p, m) <= -200 && aval_antes < 600 && aval_depois > -150
    }

    pub fn classificar(&self, lance: usize) -> Option<Classificacao> {
        if lance >= self.lances.len() {
            return None;
        }
        if let Some(c) = travar(&self.classes)[lance] {
            return Some(c);
        }
        let (a, d) = (self.resultado(lance)?, self.resultado(lance + 1)?);
        let perda = self.perda_percentual(lance);
        let sinal = if self.posicoes[lance].brancas { 1 } else { -1 };
        let hist = self.lances_uci[..=lance].join(" ");
        let c = if perda < 2.0 && self.e_sacrificio(lance, sinal * a.pontos_brancas, sinal * d.pontos_brancas) {
            Classificacao::Brilhante
        } else if perda < 6.0 && abertura::e_teoria(&hist) {
            Classificacao::Teoria
        } else {
            Classificacao::por_perda(perda)
        };
        travar(&self.classes)[lance] = Some(c);
        Some(c)
    }

    pub fn explicar(&self, lance: usize) -> Option<String> {
        let c = self.classificar(lance)?;
        let hist = self.lances_uci[..=lance].join(" ");
        let nome = abertura::detectar(&hist).nome;
        Some(explicar(&self.posicoes[lance], self.lances[lance], c, &self.resultado(lance)?, &self.resultado(lance + 1)?, nome))
    }

    /// Quantidade de lances de cada classificação do lado (indexado por `Classificacao::indice`).
    pub fn contagem(&self, brancas: bool) -> [usize; 7] {
        let mut r = [0usize; 7];
        let mut i = if brancas { 0 } else { 1 };
        while i < self.lances.len() {
            if let Some(c) = self.classificar(i) {
                r[c.indice()] += 1;
            }
            i += 2;
        }
        r
    }

    /// Precisão estimada (0 a 100) do lado; None sem dados.
    pub fn precisao(&self, brancas: bool) -> Option<f64> {
        let (mut soma, mut n) = (0.0, 0);
        let mut i = if brancas { 0 } else { 1 };
        while i < self.lances.len() {
            if self.pronto(i) {
                soma += (103.1668 * (-0.04354 * self.perda_percentual(i)).exp() - 3.1669).clamp(0.0, 100.0);
                n += 1;
            }
            i += 2;
        }
        if n == 0 { None } else { Some(soma / n as f64) }
    }
}
