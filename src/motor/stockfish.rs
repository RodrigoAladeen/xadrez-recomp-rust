//! Motor que usa o Stockfish instalado no computador, mais a procura do executável e a escolha do motor ao iniciar.
use super::busca::Rng;
use super::interno;
use super::uci::{ProcessoUci, Resposta};
use super::*;
use crate::abertura;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

fn travar<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Converte a nota do Stockfish (de quem joga) para o formato do programa: centipeões das brancas;
/// mate em N lances = ±(MATE - meios-lances).
pub fn para_pontos_brancas(r: &Resposta, brancas_jogam: bool) -> i32 {
    let cp = if r.mate {
        let n = r.valor.abs();
        let meios = if r.valor > 0 { 2 * n - 1 } else { 2 * n };
        (if r.valor > 0 { 1 } else { -1 }) * (MATE - meios)
    } else {
        r.valor
    };
    if brancas_jogam { cp } else { -cp }
}

fn analisar_com(proc: &mut ProcessoUci, pos: &Posicao, tempo_ms: u64, cancel: &Cancel) -> Result<ResultadoBusca, String> {
    let legais = pos.legais(false);
    if legais.is_empty() {
        return Ok(interno::analisar_posicao(pos, 1, 1, cancel));
    }
    if legais.len() == 1 {
        let f = analisar_com(proc, &pos.fazer(legais[0]), tempo_ms, cancel)?;
        return Ok(ResultadoBusca { melhor: Some(pos.lance_para_uci(legais[0])), pontos_brancas: f.pontos_brancas });
    }
    let r = proc.buscar(&pos.para_fen(), tempo_ms, cancel)?;
    match r.melhor.clone() {
        Some(m) if r.tem_pontuacao => Ok(ResultadoBusca { melhor: Some(m), pontos_brancas: para_pontos_brancas(&r, pos.brancas) }),
        _ if cancelado(cancel) => Ok(ResultadoBusca { melhor: None, pontos_brancas: 0 }),
        _ => Err("resposta sem pontuação".to_string()),
    }
}

pub struct MotorStockfish {
    caminho: String,
    nome: String,
    jogador: Mutex<ProcessoUci>,
    ao_vivo: Mutex<ProcessoUci>,
    aviso: Mutex<Option<String>>,
}

impl MotorStockfish {
    /// Falha se o programa não iniciar ou não falar UCI.
    pub fn novo(caminho: &str) -> Result<MotorStockfish, String> {
        let mut ao_vivo = ProcessoUci::novo(caminho, 32);
        ao_vivo.iniciar()?; // valida o executável
        let nome = ao_vivo.nome.clone();
        Ok(MotorStockfish {
            caminho: caminho.to_string(),
            nome,
            jogador: Mutex::new(ProcessoUci::novo(caminho, 32)),
            ao_vivo: Mutex::new(ao_vivo),
            aviso: Mutex::new(None),
        })
    }

    pub fn caminho(&self) -> &str {
        &self.caminho
    }

    fn avisar(&self, msg: String) {
        eprintln!("[Stockfish] {}", msg);
        *travar(&self.aviso) = Some(msg);
    }

    fn jogada_sf(&self, pos: &Posicao, hist: &str, nivel: Nivel, alvo_ms: u64, cancel: &Cancel) -> Result<Option<(String, i32)>, String> {
        let tempo = alvo_ms.saturating_sub(150);
        let mut rng = Rng::novo();
        let livro = abertura::livro_sortear(hist, &mut rng).filter(|u| pos.uci_para_lance(u).is_some());
        let (uci, resp) = match livro {
            Some(u) => {
                // lance de livro: usa o Stockfish só para avaliar a posição
                let r = travar(&self.ao_vivo).buscar(&pos.para_fen(), tempo, cancel)?;
                (u, r)
            }
            None => {
                let mut j = travar(&self.jogador);
                j.definir_opcao("Skill Level", &nivel.skill_stockfish().to_string())?;
                let r = j.buscar(&pos.para_fen(), tempo, cancel)?;
                if cancelado(cancel) {
                    return Ok(None);
                }
                let m = r
                    .melhor
                    .clone()
                    .filter(|u| pos.uci_para_lance(u).is_some())
                    .ok_or_else(|| format!("lance inválido recebido: {:?}", r.melhor))?;
                (m, r)
            }
        };
        if cancelado(cancel) {
            return Ok(None);
        }
        let pontos = if resp.tem_pontuacao { para_pontos_brancas(&resp, pos.brancas) } else { 0 };
        Ok(Some((uci, pontos)))
    }
}

struct AnalistaStockfish {
    proc: ProcessoUci,
    aviso_dado: bool,
}

impl Analista for AnalistaStockfish {
    fn analisar(&mut self, pos: &Posicao, tempo_ms: u64, prof: i32, cancel: &Cancel) -> ResultadoBusca {
        match analisar_com(&mut self.proc, pos, tempo_ms, cancel) {
            Ok(r) => r,
            Err(e) => {
                if !self.aviso_dado {
                    eprintln!("[Stockfish] análise falhou ({}); usando o motor próprio.", e);
                    self.aviso_dado = true;
                }
                interno::analisar_posicao(pos, prof, tempo_ms.min(600), cancel)
            }
        }
    }
}

impl Motor for MotorStockfish {
    fn nome(&self) -> String {
        self.nome.clone()
    }
    fn aviso(&self) -> Option<String> {
        travar(&self.aviso).clone()
    }
    fn paralelismo(&self) -> usize {
        std::thread::available_parallelism().map(|n| n.get().saturating_sub(1).clamp(1, 6)).unwrap_or(1)
    }
    fn analisar_ao_vivo(&self, pos: &Posicao, cancel: &Cancel) -> ResultadoBusca {
        let r = analisar_com(&mut travar(&self.ao_vivo), pos, 1200, cancel);
        match r {
            Ok(r) => r,
            Err(e) => {
                self.avisar(format!("falhou na análise ({}); usando o motor próprio.", e));
                interno::analisar_posicao(pos, 5, 1200, cancel)
            }
        }
    }
    fn escolher_jogada(&self, pos: &Posicao, hist: &str, nivel: Nivel, alvo_ms: u64, cancel: &Cancel) -> Option<(String, i32)> {
        match self.jogada_sf(pos, hist, nivel, alvo_ms, cancel) {
            Ok(r) => r,
            Err(e) => {
                self.avisar(format!("falhou ({}); o motor próprio jogou desta vez.", e));
                interno::escolher(pos, hist, nivel, alvo_ms, cancel)
            }
        }
    }
    fn criar_analista(&self) -> Box<dyn Analista> {
        Box::new(AnalistaStockfish { proc: ProcessoUci::novo(&self.caminho, 16), aviso_dado: false })
    }
}

// ---------------------------------------------------------------- procura do executável

fn home() -> Option<PathBuf> {
    env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")).map(PathBuf::from)
}

fn arquivo_config() -> Option<PathBuf> {
    home().map(|h| h.join(".xadrez").join("stockfish.txt"))
}

/// Caminho salvo pelo botão "Motor...", se houver.
pub fn caminho_salvo() -> Option<String> {
    let s = fs::read_to_string(arquivo_config()?).ok()?;
    let s = s.trim();
    if s.is_empty() { None } else { Some(s.to_string()) }
}

pub fn salvar_caminho(caminho: &str) {
    if let Some(a) = arquivo_config() {
        if let Some(pasta) = a.parent() {
            let _ = fs::create_dir_all(pasta);
        }
        let _ = fs::write(a, caminho);
    }
}

#[cfg(unix)]
fn executavel(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p).map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}
#[cfg(not(unix))]
fn executavel(_p: &Path) -> bool {
    true
}

/// Arquivos cujo nome começa com "stockfish" e parecem executáveis (ex.: stockfish-windows-x86-64-avx2.exe).
fn procurar_em(pasta: &Path) -> Vec<String> {
    let mut achados: Vec<String> = Vec::new();
    let Ok(entradas) = fs::read_dir(pasta) else { return achados };
    let mut caminhos: Vec<PathBuf> = entradas.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    caminhos.sort();
    for p in caminhos {
        let nome = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
        if !p.is_file() || !nome.starts_with("stockfish") {
            continue;
        }
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ["zip", "7z", "tar", "gz", "xz", "txt", "md", "pdf", "html", "json", "nnue", "log", "bat", "sh", "jar", "dll", "so"].contains(&ext.as_str()) {
            continue;
        }
        let ok = if cfg!(windows) { ext == "exe" } else { executavel(&p) };
        if ok {
            achados.push(p.to_string_lossy().to_string());
        }
    }
    achados
}

fn adicionar(lista: &mut Vec<String>, s: String) {
    let s = s.trim().to_string();
    if !s.is_empty() && !lista.contains(&s) {
        lista.push(s);
    }
}

/// Candidatos por prioridade: STOCKFISH_PATH, caminho salvo, pasta do programa / pasta atual (e subpasta `stockfish`) e o PATH.
pub fn candidatos() -> Vec<String> {
    let mut r: Vec<String> = Vec::new();
    if let Ok(v) = env::var("STOCKFISH_PATH") {
        adicionar(&mut r, v);
    }
    if let Some(v) = caminho_salvo() {
        adicionar(&mut r, v);
    }
    let mut pastas: Vec<PathBuf> = Vec::new();
    if let Some(p) = env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        pastas.push(p);
    }
    if let Ok(p) = env::current_dir() {
        pastas.push(p);
    }
    for p in pastas {
        for achado in procurar_em(&p).into_iter().chain(procurar_em(&p.join("stockfish"))) {
            adicionar(&mut r, achado);
        }
    }
    adicionar(&mut r, if cfg!(windows) { "stockfish.exe".to_string() } else { "stockfish".to_string() });
    r
}

/// Escolhe o motor ao iniciar: o primeiro Stockfish que funcionar, ou o motor próprio (com aviso).
pub fn criar_melhor_motor() -> (std::sync::Arc<dyn Motor>, Option<String>) {
    for c in candidatos() {
        if let Ok(m) = MotorStockfish::novo(&c) {
            return (std::sync::Arc::new(m), None);
        }
    }
    (
        std::sync::Arc::new(interno::MotorInterno),
        Some("Stockfish não encontrado: usando o motor próprio. Coloque o stockfish ao lado do programa ou clique em \"Motor...\".".to_string()),
    )
}
