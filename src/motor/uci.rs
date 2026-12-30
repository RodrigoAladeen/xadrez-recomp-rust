//! Conversa com o Stockfish (ou outro motor UCI) por um processo filho.
//! Uma thread lê a saída do motor, então a busca pode ser cancelada ("stop") a qualquer momento.
use super::{cancelado, Cancel};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

const FIM: &str = "\u{0}FIM";

/// Última informação exata da melhor variante e o melhor lance.
#[derive(Default, Clone, Debug)]
pub struct Resposta {
    pub melhor: Option<String>,
    pub tem_pontuacao: bool,
    pub mate: bool,
    /// Centipeões (ou lances até o mate, com sinal) do ponto de vista de QUEM JOGA.
    pub valor: i32,
    pub profundidade: i32,
}

pub struct ProcessoUci {
    caminho: String,
    hash_mb: u32,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    rx: Option<Receiver<String>>,
    pub nome: String,
    suportadas: HashSet<String>,
    desejadas: Vec<(String, String)>,
    enviadas: HashMap<String, String>,
}

impl ProcessoUci {
    pub fn novo(caminho: &str, hash_mb: u32) -> ProcessoUci {
        ProcessoUci {
            caminho: caminho.to_string(),
            hash_mb,
            child: None,
            stdin: None,
            rx: None,
            nome: "Motor UCI".to_string(),
            suportadas: HashSet::new(),
            desejadas: Vec::new(),
            enviadas: HashMap::new(),
        }
    }

    pub fn vivo(&mut self) -> bool {
        match self.child.as_mut() {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => false,
        }
    }

    /// Abre o programa e faz o "aperto de mão" UCI (`uci` -> `uciok`, opções, `isready` -> `readyok`).
    pub fn iniciar(&mut self) -> Result<(), String> {
        self.destruir();
        let mut cmd = Command::new(&self.caminho);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some(dir) = std::path::Path::new(&self.caminho).parent() {
            if dir.is_dir() {
                cmd.current_dir(dir); // versões antigas procuram o arquivo .nnue na pasta do executável
            }
        }
        let mut child = cmd.spawn().map_err(|e| format!("não foi possível iniciar \"{}\": {}", self.caminho, e))?;
        let stdin = child.stdin.take().ok_or("sem entrada padrão")?;
        let stdout = child.stdout.take().ok_or("sem saída padrão")?;
        let (tx, rx) = mpsc::channel::<String>();
        thread::spawn(move || {
            for linha in BufReader::new(stdout).lines() {
                match linha {
                    Ok(l) => {
                        if tx.send(l).is_err() {
                            return;
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = tx.send(FIM.to_string());
        });
        self.child = Some(child);
        self.stdin = Some(stdin);
        self.rx = Some(rx);
        self.suportadas.clear();
        self.enviadas.clear();

        self.enviar("uci")?;
        let limite = Instant::now() + Duration::from_secs(6);
        loop {
            let l = self.proxima(limite)?;
            if let Some(n) = l.strip_prefix("id name ") {
                self.nome = n.trim().to_string();
            } else if let Some(resto) = l.strip_prefix("option name ") {
                let nome = match resto.find(" type ") {
                    Some(i) => &resto[..i],
                    None => resto,
                };
                self.suportadas.insert(nome.trim().to_string());
            } else if l == "uciok" {
                break;
            }
        }
        self.aplicar("Threads", "1")?;
        let hash = self.hash_mb.to_string();
        self.aplicar("Hash", &hash)?;
        for (k, v) in self.desejadas.clone() {
            self.aplicar(&k, &v)?;
        }
        self.enviar("isready")?;
        loop {
            if self.proxima(limite)? == "readyok" {
                break;
            }
        }
        Ok(())
    }

    /// Define uma opção (ex.: "Skill Level"); só é enviada se o motor a declarou.
    pub fn definir_opcao(&mut self, nome: &str, valor: &str) -> Result<(), String> {
        match self.desejadas.iter_mut().find(|(k, _)| k == nome) {
            Some(par) => par.1 = valor.to_string(),
            None => self.desejadas.push((nome.to_string(), valor.to_string())),
        }
        if self.vivo() {
            self.aplicar(nome, valor)?;
        }
        Ok(())
    }

    fn aplicar(&mut self, nome: &str, valor: &str) -> Result<(), String> {
        if !self.suportadas.contains(nome) || self.enviadas.get(nome).map(|s| s.as_str()) == Some(valor) {
            return Ok(());
        }
        self.enviar(&format!("setoption name {} value {}", nome, valor))?;
        self.enviadas.insert(nome.to_string(), valor.to_string());
        Ok(())
    }

    fn enviar(&mut self, comando: &str) -> Result<(), String> {
        let w = self.stdin.as_mut().ok_or("motor não iniciado")?;
        writeln!(w, "{}", comando).map_err(|e| e.to_string())?;
        w.flush().map_err(|e| e.to_string())
    }

    fn proxima(&mut self, limite: Instant) -> Result<String, String> {
        loop {
            let agora = Instant::now();
            if agora >= limite {
                self.destruir();
                return Err("o programa não respondeu como um motor UCI (tempo esgotado)".into());
            }
            let espera = (limite - agora).min(Duration::from_millis(100));
            let r = match self.rx.as_ref() {
                Some(rx) => rx.recv_timeout(espera),
                None => return Err("motor não iniciado".into()),
            };
            match r {
                Ok(l) => {
                    if l == FIM {
                        self.destruir();
                        return Err("o programa encerrou (confira se o arquivo é mesmo o Stockfish)".into());
                    }
                    return Ok(l);
                }
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    self.destruir();
                    return Err("o programa encerrou".into());
                }
            }
        }
    }

    /// Busca na posição (FEN) por `ms` milissegundos. Se `cancel` for ativado, manda "stop".
    /// Reinicia o motor sozinho se ele tiver caído.
    pub fn buscar(&mut self, fen: &str, ms: u64, cancel: &Cancel) -> Result<Resposta, String> {
        if !self.vivo() {
            self.iniciar()?;
        }
        self.enviar(&format!("position fen {}", fen))?;
        self.enviar(&format!("go movetime {}", ms.max(10)))?;
        let mut r = Resposta::default();
        let mut parado = false;
        let mut limite = Instant::now() + Duration::from_millis(ms + 8000);
        loop {
            let res = match self.rx.as_ref() {
                Some(rx) => rx.recv_timeout(Duration::from_millis(20)),
                None => return Err("motor não iniciado".into()),
            };
            match res {
                Ok(linha) => {
                    if linha == FIM {
                        self.destruir();
                        return Err("o Stockfish encerrou inesperadamente".into());
                    }
                    if linha.starts_with("info ") {
                        interpretar_info(&linha, &mut r);
                    } else if linha.starts_with("bestmove") {
                        // sempre lemos o bestmove, mesmo depois de "stop": mantém o motor sincronizado
                        let mb = linha.split_whitespace().nth(1).unwrap_or("");
                        r.melhor = if mb.is_empty() || mb == "(none)" || mb == "0000" { None } else { Some(mb.to_string()) };
                        return Ok(r);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if !parado && cancelado(cancel) {
                        self.enviar("stop")?;
                        parado = true;
                        limite = Instant::now() + Duration::from_secs(3);
                    }
                    if Instant::now() > limite {
                        self.destruir();
                        return Err("o Stockfish parou de responder".into());
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.destruir();
                    return Err("o Stockfish encerrou".into());
                }
            }
        }
    }

    pub fn destruir(&mut self) {
        if let Some(mut w) = self.stdin.take() {
            let _ = writeln!(w, "quit");
            let _ = w.flush();
        }
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.rx = None;
    }
}

impl Drop for ProcessoUci {
    fn drop(&mut self) {
        self.destruir();
    }
}

/// Lê "info depth 18 ... multipv 1 score cp 25 ... pv e2e4 ..." guardando só notas exatas da melhor variante.
pub fn interpretar_info(linha: &str, r: &mut Resposta) {
    let t: Vec<&str> = linha.split_whitespace().collect();
    let (mut multipv, mut prof) = (1i32, -1i32);
    let mut tipo: Option<&str> = None;
    let mut valor = 0i32;
    let mut limitada = false;
    let mut i = 1;
    while i < t.len() {
        match t[i] {
            "depth" => {
                if let Some(v) = t.get(i + 1).and_then(|s| s.parse::<i32>().ok()) {
                    prof = v;
                }
                i += 2;
            }
            "multipv" => {
                if let Some(v) = t.get(i + 1).and_then(|s| s.parse::<i32>().ok()) {
                    multipv = v;
                }
                i += 2;
            }
            "score" => {
                tipo = t.get(i + 1).copied();
                valor = match t.get(i + 2).and_then(|s| s.parse::<i32>().ok()) {
                    Some(v) => v,
                    None => return,
                };
                i += 3;
                if matches!(t.get(i).copied(), Some("lowerbound") | Some("upperbound")) {
                    limitada = true; // nota aproximada: ignorar
                    i += 1;
                }
            }
            "pv" => break,
            _ => i += 1,
        }
    }
    if tipo.is_none() || multipv != 1 || limitada {
        return;
    }
    r.tem_pontuacao = true;
    r.mate = tipo == Some("mate");
    r.valor = valor;
    if prof >= 0 {
        r.profundidade = prof;
    }
}
