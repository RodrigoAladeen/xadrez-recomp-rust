//! Nome da abertura (a partir dos lances em UCI) e livro de aberturas do computador.
use crate::motor::busca::Rng;

pub struct Info {
    pub nome: &'static str,
    pub variante: &'static str,
}

const DICIONARIO: &[(&str, &str, &str)] = &[
    ("", "Posição Inicial", "Início da Partida"),
    ("e2e4", "Abertura do Peão do Rei", "1. e4"),
    ("e2e4 e7e5", "Abertura do Peão do Rei", "1... e5"),
    ("e2e4 e7e5 d2d4", "Jogo do Centro", "2. d4"),
    ("e2e4 e7e5 g1f3", "Abertura do Cavalo do Rei", "2. Cf3"),
    ("e2e4 e7e5 g1f3 b8c6", "Abertura do Cavalo do Rei", "2... Cc6"),
    ("e2e4 e7e5 g1f3 b8c6 f1b5", "Abertura Ruy Lopez (Espanhola)", "3. Bb5"),
    ("e2e4 e7e5 g1f3 b8c6 f1b5 a7a6", "Abertura Ruy Lopez (Espanhola)", "Defesa Morphy (3... a6)"),
    ("e2e4 e7e5 g1f3 b8c6 f1c4", "Abertura Italiana", "3. Bc4"),
    ("e2e4 e7e5 g1f3 b8c6 f1c4 f8c5", "Abertura Italiana", "Giuoco Piano (3... Bc5)"),
    ("e2e4 e7e5 g1f3 b8c6 f1c4 g8f6", "Abertura Italiana", "Defesa dos Dois Cavalos (3... Cf6)"),
    ("e2e4 c7c5", "Defesa Siciliana", "1... c5"),
    ("e2e4 c7c5 g1f3", "Defesa Siciliana", "2. Cf3"),
    ("e2e4 c7c5 g1f3 d7d6", "Defesa Siciliana", "2... d6"),
    ("e2e4 c7c5 g1f3 d7d6 d2d4", "Defesa Siciliana", "Variante Aberta (3. d4)"),
    ("e2e4 c7c5 g1f3 d7d6 d2d4 c5d4 f3d4 g8f6 b1c3 a7a6", "Defesa Siciliana", "Variante Najdorf"),
    ("e2e4 e7e6", "Defesa Francesa", "1... e6"),
    ("e2e4 c7c6", "Defesa Caro-Kann", "1... c6"),
    ("d2d4", "Abertura do Peão da Dama", "1. d4"),
    ("d2d4 d7d5", "Abertura do Peão da Dama", "1... d5"),
    ("d2d4 d7d5 c2c4", "Gambito da Dama", "2. c4"),
    ("d2d4 d7d5 c1f4", "Sistema London", "2. Bf4"),
    ("d2d4 g8f6", "Defesas Índias", "1... Cf6"),
    ("c2c4", "Abertura Inglesa", "1. c4"),
    ("g1f3", "Abertura Réti", "1. Cf3"),
];

const LIVRO: &[(&str, &[&str])] = &[
    ("", &["e2e4", "d2d4", "g1f3", "c2c4"]),
    ("e2e4", &["c7c5", "e7e5", "e7e6", "c7c6"]),
    ("e2e4 c7c5", &["g1f3", "b1c3"]),
    ("e2e4 c7c5 g1f3", &["d7d6", "e7e6", "b8c6"]),
    ("e2e4 e7e6", &["d2d4"]),
    ("e2e4 e7e6 d2d4", &["d7d5"]),
    ("e2e4 e7e5", &["g1f3", "f1c4", "d2d4"]),
    ("e2e4 e7e5 g1f3", &["b8c6", "g8f6"]),
    ("e2e4 e7e5 g1f3 b8c6", &["f1b5", "f1c4", "d2d4"]),
    ("d2d4", &["d7d5", "g8f6", "e7e6"]),
    ("d2d4 d7d5", &["c2c4", "c1f4", "g1f3"]),
    ("d2d4 g8f6", &["c2c4", "g1f3"]),
    ("c2c4", &["e7e5", "c7c5", "g8f6"]),
];

/// Maior abertura conhecida que seja prefixo da sequência de lances.
pub fn detectar(hist: &str) -> Info {
    let lances: Vec<&str> = hist.split_whitespace().collect();
    if lances.is_empty() {
        return Info { nome: DICIONARIO[0].1, variante: DICIONARIO[0].2 };
    }
    for i in (1..=lances.len()).rev() {
        let chave = lances[..i].join(" ");
        if let Some(e) = DICIONARIO.iter().find(|e| e.0 == chave) {
            return Info { nome: e.1, variante: e.2 };
        }
    }
    Info { nome: "Jogo Fora da Teoria", variante: "Linha Personalizada / Não Mapeada" }
}

/// A sequência de lances é exatamente uma linha conhecida (dicionário ou livro do computador)?
pub fn e_teoria(hist: &str) -> bool {
    let chave = hist.trim();
    !chave.is_empty() && (DICIONARIO.iter().any(|e| e.0 == chave) || livro_contem(chave))
}

pub fn livro_contem(hist: &str) -> bool {
    LIVRO.iter().any(|e| e.0 == hist.trim())
}

/// Sorteia um lance do livro para a sequência exata de lances (None se não estiver no livro).
pub fn livro_sortear(hist: &str, rng: &mut Rng) -> Option<String> {
    let opcoes = LIVRO.iter().find(|e| e.0 == hist.trim())?.1;
    if opcoes.is_empty() {
        return None;
    }
    Some(opcoes[rng.abaixo(opcoes.len())].to_string())
}
