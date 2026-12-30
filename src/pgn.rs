//! Leitor de PGN: valida cada lance no tabuleiro real. Aceita comentários {..}, variações (..), $n, !?,
//! roque com zeros, promoção sem "=", notação em português e coordenadas (e2e4). Só a primeira partida é lida.
use crate::regras::*;

const FEN_INICIAL: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w";

#[derive(Clone, Debug)]
pub struct PartidaPgn {
    pub tags: Vec<(String, String)>,
    /// Lances já validados, em UCI.
    pub lances: Vec<String>,
    pub resultado: String,
    /// Observação do leitor (partida cortada num lance inválido etc.).
    pub aviso: Option<String>,
}

impl PartidaPgn {
    pub fn tag(&self, nome: &str, padrao: &str) -> String {
        match self.tags.iter().find(|(k, _)| k == nome) {
            Some((_, v)) if !v.trim().is_empty() && v.trim() != "?" => v.trim().to_string(),
            _ => padrao.to_string(),
        }
    }
    pub fn brancas(&self) -> String {
        self.tag("White", "Brancas")
    }
    pub fn pretas(&self) -> String {
        self.tag("Black", "Pretas")
    }
}

fn tag_da_linha(linha: &str) -> Option<(String, String)> {
    let t = linha.trim();
    if !(t.starts_with('[') && t.ends_with(']')) || t.len() < 4 {
        return None;
    }
    let interno = &t[1..t.len() - 1];
    let esp = interno.find(char::is_whitespace)?;
    let (nome, resto) = (&interno[..esp], interno[esp..].trim());
    if resto.len() >= 2 && resto.starts_with('"') && resto.ends_with('"') {
        Some((nome.to_string(), resto[1..resto.len() - 1].to_string()))
    } else {
        None
    }
}

/// Remove comentários, códigos NAG e variações.
fn limpar(s: &str) -> String {
    let mut out = String::new();
    let (mut chave, mut prof) = (false, 0i32);
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if chave {
            if c == '}' {
                chave = false;
                out.push(' ');
            }
            continue;
        }
        match c {
            '{' => chave = true,
            '(' => prof += 1,
            ')' => {
                if prof > 0 {
                    prof -= 1;
                }
            }
            '$' => {
                while it.peek().map_or(false, |d| d.is_ascii_digit()) {
                    it.next();
                }
                out.push(' ');
            }
            _ => {
                if prof == 0 {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// Ignora "+", "#", "=", "x" e escreve o roque sempre como O-O / O-O-O.
fn normalizar(san: &str) -> String {
    let limpo: String = san.replace("e.p.", "").chars().filter(|c| !"+#=x:".contains(*c)).collect();
    if limpo.contains('-') && limpo.chars().all(|c| matches!(c, '0' | 'O' | 'o' | '-')) {
        return (if limpo.matches('-').count() >= 2 { "O-O-O" } else { "O-O" }).to_string();
    }
    limpo
}

fn achar_lance(pos: &Posicao, token: &str) -> Option<Lance> {
    let legais = pos.legais(false);
    let alvo = normalizar(token);
    for letras in [&LETRAS_EN, &LETRAS_PT] {
        // inglês tem prioridade
        let achados: Vec<Lance> = legais.iter().copied().filter(|&m| normalizar(&pos.san(m, letras)) == alvo).collect();
        if achados.len() == 1 {
            return Some(achados[0]);
        }
        if achados.len() > 1 {
            return None; // ambíguo
        }
    }
    if token.len() >= 4 && token.len() <= 5 && token.as_bytes()[0].is_ascii_lowercase() {
        return pos.uci_para_lance(&token.to_lowercase());
    }
    None
}

pub fn analisar(texto: &str) -> Result<PartidaPgn, String> {
    if texto.trim().is_empty() {
        return Err("Nenhuma partida foi informada.".into());
    }
    let mut tags: Vec<(String, String)> = Vec::new();
    let mut lances_txt = String::new();
    let mut aviso: Option<String> = None;
    for linha in texto.replace('\u{feff}', "").lines() {
        if let Some(t) = tag_da_linha(linha) {
            if !lances_txt.trim().is_empty() {
                aviso = Some("O texto tem mais de uma partida; só a primeira foi analisada.".into());
                break;
            }
            tags.push(t);
        } else if !linha.trim().starts_with(';') && !linha.trim().starts_with('%') {
            lances_txt.push_str(linha);
            lances_txt.push(' ');
        }
    }
    if let Some((_, fen)) = tags.iter().find(|(k, _)| k == "FEN") {
        if !fen.starts_with(FEN_INICIAL) {
            return Err("Partidas que começam de uma posição personalizada (tag FEN) ainda não são suportadas.".into());
        }
    }
    let mut resultado = tags.iter().find(|(k, _)| k == "Result").map(|(_, v)| v.clone()).unwrap_or_else(|| "*".into());
    let mut uci: Vec<String> = Vec::new();
    let mut pos = Posicao::inicial();
    for bruto in limpar(&lances_txt).split_whitespace() {
        let mut token = bruto;
        let digitos = token.chars().take_while(|c| c.is_ascii_digit()).count();
        if digitos > 0 && token[digitos..].starts_with('.') {
            token = token[digitos..].trim_start_matches('.');
        }
        if token.is_empty() {
            continue;
        }
        if ["1-0", "0-1", "1/2-1/2", "*"].contains(&token) {
            resultado = token.to_string();
            break;
        }
        let token = token.trim_end_matches(|c| c == '!' || c == '?');
        if token.is_empty() {
            continue;
        }
        match achar_lance(&pos, token) {
            Some(m) => {
                uci.push(pos.lance_para_uci(m));
                pos = pos.fazer(m);
            }
            None => {
                let (numero, lado) = (uci.len() / 2 + 1, if pos.brancas { "brancas" } else { "pretas" });
                if uci.is_empty() {
                    return Err(format!("Lance inválido ou ambíguo: \"{}\" (lance 1, {}).", token, lado));
                }
                aviso = Some(format!(
                    "Lance inválido ou ambíguo: \"{}\" (lance {}, {}). Foram analisados os {} lances anteriores.",
                    token, numero, lado, uci.len()
                ));
                break;
            }
        }
    }
    if uci.is_empty() {
        return Err("Nenhum lance foi encontrado no texto.".into());
    }
    Ok(PartidaPgn { tags, lances: uci, resultado, aviso })
}
