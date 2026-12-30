//! Janela principal do jogo: modos, níveis, setas, painéis laterais, análise de PGN e escolha do motor.
use super::revisao::{Acao, Modo, Revisao};
use super::tabuleiro::{self, uci_casas, Tema, Visual};
use crate::abertura;
use crate::analise::{self, Analisador, NivelAnalise, Qualidade};
use crate::motor::stockfish::{salvar_caminho, MotorStockfish};
use crate::motor::{cancelado, novo_cancel, sortear_alvo_ms, Cancel, Motor, Nivel};
use crate::pgn::{self, PartidaPgn};
use crate::regras::*;
use eframe::egui::{self, Color32, RichText};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const VERDE: Color32 = Color32::from_rgb(0x7B, 0xD8, 0x8F);
const VERMELHO: Color32 = Color32::from_rgb(0xFF, 0x7B, 0x7B);

enum Evento {
    Jogada { ger: u64, uci: String, pontos: i32 },
    Analise { ger: u64, pontos: i32, melhor: String },
}

enum Tela {
    Jogo,
    Revisao(Box<Revisao>),
}

pub struct App {
    motor: Arc<dyn Motor>,
    aviso_motor: Option<String>,
    permite_stockfish: bool,
    partida: Partida,
    qualidade: Qualidade,
    pvp: bool,
    humano_branco: bool,
    invertido: bool,
    nivel: Nivel,
    tema: Tema,
    mostrar_sugestao: bool,
    sel: Option<usize>,
    setas: Vec<(usize, usize)>,
    seta_origem: Option<usize>,
    hover_seta: Option<usize>,
    sugestao: Option<String>,
    ultimo: Option<(usize, usize)>,
    cancel: Cancel,
    ger: u64,
    tx: Sender<Evento>,
    rx: Receiver<Evento>,
    tela: Tela,
    tela_cheia: bool,
    promocao: Option<Vec<Lance>>,
    fim_msg: Option<String>,
    dlg_pgn: bool,
    texto_pgn: String,
    caminho_pgn: String,
    nivel_analise: NivelAnalise,
    erro_pgn: Option<String>,
    dlg_motor: bool,
    caminho_sf: String,
    msg_motor: Option<String>,
}

/// Abre a janela. `permite_stockfish = false` esconde o botão "Motor..." (versão só com o motor próprio).
pub fn executar(motor: Arc<dyn Motor>, aviso: Option<String>, permite_stockfish: bool) -> eframe::Result<()> {
    let opcoes = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Xadrez").with_inner_size([1280.0, 800.0]).with_fullscreen(true),
        ..Default::default()
    };
    eframe::run_native(
        "Xadrez",
        opcoes,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Box::new(App::novo(motor, aviso, permite_stockfish))
        }),
    )
}

impl App {
    pub fn novo(motor: Arc<dyn Motor>, aviso: Option<String>, permite_stockfish: bool) -> App {
        let (tx, rx) = channel();
        let mut a = App {
            motor,
            aviso_motor: aviso,
            permite_stockfish,
            partida: Partida::nova(),
            qualidade: Qualidade::default(),
            pvp: false,
            humano_branco: true,
            invertido: false,
            nivel: Nivel::Medio,
            tema: Tema::Azul,
            mostrar_sugestao: true,
            sel: None,
            setas: Vec::new(),
            seta_origem: None,
            hover_seta: None,
            sugestao: None,
            ultimo: None,
            cancel: novo_cancel(),
            ger: 0,
            tx,
            rx,
            tela: Tela::Jogo,
            tela_cheia: true,
            promocao: None,
            fim_msg: None,
            dlg_pgn: false,
            texto_pgn: String::new(),
            caminho_pgn: String::new(),
            nivel_analise: NivelAnalise::Normal,
            erro_pgn: None,
            dlg_motor: false,
            caminho_sf: String::new(),
            msg_motor: None,
        };
        a.apos_mudanca();
        a
    }

    // ------------------------------------------------------------ regras de turno

    fn humano_pode_jogar(&self) -> bool {
        !self.partida.eh_fim() && (self.pvp || self.partida.atual.brancas == self.humano_branco)
    }
    fn turno_computador(&self) -> bool {
        !self.pvp && !self.partida.eh_fim() && self.partida.atual.brancas != self.humano_branco
    }
    fn valor_fim(&self) -> i32 {
        if self.partida.fim == Fim::XequeMate {
            if self.partida.atual.brancas { -100_000 } else { 100_000 }
        } else {
            0
        }
    }

    // ------------------------------------------------------------ ações

    /// Chamado sempre que a posição ou o modo mudam: invalida o trabalho antigo e decide o que o motor faz agora.
    fn apos_mudanca(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = novo_cancel();
        self.ger += 1;
        self.sugestao = None;
        self.sel = None;
        if self.partida.eh_fim() {
            let v = self.valor_fim();
            self.qualidade.registrar(self.partida.total(), v);
            return;
        }
        if self.turno_computador() {
            self.spawn_jogada();
        } else {
            self.spawn_analise();
        }
    }

    fn spawn_jogada(&self) {
        let (motor, pos, hist, nivel, tx, cancel, ger) =
            (self.motor.clone(), self.partida.atual.clone(), self.partida.lances_uci(), self.nivel, self.tx.clone(), self.cancel.clone(), self.ger);
        thread::spawn(move || {
            let alvo = sortear_alvo_ms();
            let inicio = Instant::now();
            let Some((uci, pontos)) = motor.escolher_jogada(&pos, &hist, nivel, alvo, &cancel) else { return };
            while inicio.elapsed() < Duration::from_millis(alvo) && !cancelado(&cancel) {
                thread::sleep(Duration::from_millis(25)); // o computador sempre leva de 2 a 3 segundos
            }
            if cancelado(&cancel) {
                return;
            }
            let _ = tx.send(Evento::Jogada { ger, uci, pontos });
        });
    }

    fn spawn_analise(&self) {
        let (motor, pos, tx, cancel, ger) = (self.motor.clone(), self.partida.atual.clone(), self.tx.clone(), self.cancel.clone(), self.ger);
        thread::spawn(move || {
            let r = motor.analisar_ao_vivo(&pos, &cancel);
            if cancelado(&cancel) {
                return;
            }
            if let Some(melhor) = r.melhor {
                let _ = tx.send(Evento::Analise { ger, pontos: r.pontos_brancas, melhor });
            }
        });
    }

    fn processar_eventos(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Evento::Jogada { ger, uci, pontos } => {
                    if ger != self.ger {
                        continue;
                    }
                    if let Some(m) = self.partida.atual.uci_para_lance(&uci) {
                        self.qualidade.registrar(self.partida.total(), pontos); // avaliação da posição antes do lance
                        self.jogar(m);
                    }
                }
                Evento::Analise { ger, pontos, melhor } => {
                    if ger != self.ger {
                        continue;
                    }
                    self.qualidade.registrar(self.partida.total(), pontos);
                    self.sugestao = Some(melhor);
                }
            }
        }
    }

    fn jogar(&mut self, m: Lance) {
        self.ultimo = Some((de(m), para(m)));
        self.partida.jogar(m);
        self.apos_mudanca();
        if self.partida.eh_fim() {
            self.fim_msg = Some(self.partida.texto_fim());
        }
    }

    fn novo_jogo(&mut self) {
        self.partida.reiniciar();
        self.qualidade.limpar();
        self.setas.clear();
        self.ultimo = None;
        self.apos_mudanca();
    }

    fn desfazer(&mut self) {
        // Contra o computador, volta até ser a vez do humano de novo.
        let quantos = if self.pvp || self.partida.atual.brancas != self.humano_branco { 1 } else { 2 };
        if quantos > self.partida.total() {
            return;
        }
        for _ in 0..quantos {
            self.partida.desfazer();
        }
        self.qualidade.descartar_apos(self.partida.total());
        self.ultimo = None;
        self.apos_mudanca();
    }

    fn clique_casa(&mut self, c: usize) {
        if !self.humano_pode_jogar() {
            self.sel = None;
            return;
        }
        if let Some(s) = self.sel {
            let cands: Vec<Lance> = self.partida.atual.legais(false).into_iter().filter(|&m| de(m) == s && para(m) == c).collect();
            if !cands.is_empty() {
                self.sel = None;
                if cands.len() > 1 {
                    self.promocao = Some(cands);
                } else {
                    self.jogar(cands[0]);
                }
                return;
            }
        }
        let p = self.partida.atual.b[c];
        self.sel = if p != 0 && (p > 0) == self.partida.atual.brancas { Some(c) } else { None };
    }

    fn alternar_seta(&mut self, o: usize, c: usize) {
        match self.setas.iter().position(|&(a, b)| a == o && b == c) {
            Some(i) => {
                self.setas.remove(i);
            }
            None => self.setas.push((o, c)),
        }
    }

    fn trocar_motor(&mut self, novo: Arc<dyn Motor>, aviso: Option<String>) {
        self.motor = novo;
        self.aviso_motor = aviso;
        self.apos_mudanca();
    }

    fn partida_atual_como_pgn(&self) -> PartidaPgn {
        let comp = format!("Computador ({})", self.nivel.rotulo());
        let (b, p) = if self.pvp {
            ("Brancas".to_string(), "Pretas".to_string())
        } else if self.humano_branco {
            ("Você".to_string(), comp)
        } else {
            (comp, "Você".to_string())
        };
        let resultado = match self.partida.fim {
            Fim::XequeMate => if self.partida.atual.brancas { "0-1" } else { "1-0" },
            Fim::Nenhum => "*",
            _ => "1/2-1/2",
        }
        .to_string();
        PartidaPgn {
            tags: vec![("White".to_string(), b), ("Black".to_string(), p), ("Result".to_string(), resultado.clone())],
            lances: self.partida.uci.clone(),
            resultado,
            aviso: None,
        }
    }

    fn iniciar_revisao(&mut self, p: PartidaPgn) {
        match Analisador::novo(&p.lances) {
            Ok(a) => {
                a.iniciar(self.motor.clone(), self.nivel_analise);
                self.cancel.store(true, Ordering::Relaxed); // pausa a análise ao vivo do jogo
                self.tela = Tela::Revisao(Box::new(Revisao::nova(p, a)));
                self.dlg_pgn = false;
                self.erro_pgn = None;
            }
            Err(e) => self.erro_pgn = Some(e),
        }
    }

    /// "Jogar a partir daqui": refaz os lances até a posição escolhida e escolhe o modo de jogo.
    fn continuar_partida(&mut self, lances: Vec<String>, ate: usize, modo: Modo, avaliacoes: Vec<(usize, i32)>) {
        self.partida.reiniciar();
        self.qualidade.limpar();
        self.setas.clear();
        self.ultimo = None;
        for u in lances.iter().take(ate) {
            match self.partida.atual.uci_para_lance(u) {
                Some(m) => {
                    self.ultimo = Some((de(m), para(m)));
                    self.partida.jogar(m);
                }
                None => break,
            }
        }
        for (i, cp) in avaliacoes {
            if i <= self.partida.total() {
                self.qualidade.registrar(i, cp);
            }
        }
        match modo {
            Modo::Pvp => self.pvp = true,
            Modo::BrancasVsComputador => {
                self.pvp = false;
                self.humano_branco = true;
            }
            Modo::PretasVsComputador => {
                self.pvp = false;
                self.humano_branco = false;
            }
        }
        self.invertido = !self.pvp && !self.humano_branco;
        self.tela = Tela::Jogo;
        self.apos_mudanca();
    }

    fn tela_cheia(&mut self, ctx: &egui::Context, cheia: bool) {
        self.tela_cheia = cheia;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(cheia));
    }

    // ------------------------------------------------------------ interface

    fn texto_status(&self) -> String {
        if self.partida.eh_fim() {
            return self.partida.texto_fim();
        }
        let p = &self.partida.atual;
        let mut t = (if p.brancas { "Vez das brancas" } else { "Vez das pretas" }).to_string();
        if p.em_xeque() {
            t.push_str(" — xeque!");
        }
        if !self.pvp {
            t.push_str(if self.turno_computador() { "  (computador pensando...)" } else { "  (sua vez)" });
        }
        if let Some(a) = self.motor.aviso().or_else(|| self.aviso_motor.clone()) {
            t.push_str(&format!("   |   Aviso: {}", a));
        }
        t
    }

    fn ui_topo(&mut self, ui: &mut egui::Ui) {
        let (mut mudou_modo, mut mudou_lado) = (false, false);
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_label("Modo").selected_text(if self.pvp { "PvP Local" } else { "Vs Computador" }).show_ui(ui, |ui| {
                mudou_modo |= ui.selectable_value(&mut self.pvp, false, "Vs Computador").clicked();
                mudou_modo |= ui.selectable_value(&mut self.pvp, true, "PvP Local (2 jogadores)").clicked();
            });
            ui.add_enabled_ui(!self.pvp, |ui| {
                egui::ComboBox::from_label("Você joga de").selected_text(if self.humano_branco { "Brancas" } else { "Pretas" }).show_ui(ui, |ui| {
                    mudou_lado |= ui.selectable_value(&mut self.humano_branco, true, "Brancas").clicked();
                    mudou_lado |= ui.selectable_value(&mut self.humano_branco, false, "Pretas").clicked();
                });
                egui::ComboBox::from_label("Nível").selected_text(self.nivel.rotulo()).show_ui(ui, |ui| {
                    for n in Nivel::TODOS {
                        ui.selectable_value(&mut self.nivel, n, n.rotulo());
                    }
                });
            });
            egui::ComboBox::from_label("Tema").selected_text(self.tema.rotulo()).show_ui(ui, |ui| {
                for t in Tema::TODOS {
                    ui.selectable_value(&mut self.tema, t, t.rotulo());
                }
            });
            ui.checkbox(&mut self.mostrar_sugestao, "Mostrar melhor lance (seta azul)");
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Novo jogo").clicked() {
                self.novo_jogo();
            }
            if ui.button("Desfazer lance").clicked() {
                self.desfazer();
            }
            if ui.button("Inverter tabuleiro").clicked() {
                self.invertido = !self.invertido;
            }
            if ui.button("Limpar setas (C)").clicked() {
                self.setas.clear();
            }
            if ui.button("Analisar partida (PGN)...").clicked() {
                self.dlg_pgn = true;
            }
            if self.permite_stockfish && ui.button("Motor...").clicked() {
                self.dlg_motor = true;
            }
            ui.label(RichText::new(format!("Motor: {}", self.motor.nome())).weak());
            if ui.button("Tela cheia (F11)").clicked() {
                let c = !self.tela_cheia;
                self.tela_cheia(ui.ctx(), c);
            }
            if ui.button("Sair").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        if mudou_modo {
            self.apos_mudanca();
        }
        if mudou_lado {
            self.invertido = !self.humano_branco;
            self.novo_jogo();
        }
    }

    fn ui_lateral(&mut self, ui: &mut egui::Ui) {
        let total = self.partida.total();
        let branco = Color32::WHITE;
        ui.add_space(4.0);
        ui.label(RichText::new("AVALIAÇÃO DA POSIÇÃO").small().weak());
        let (texto, desc, cor) = if self.partida.eh_fim() {
            ("Fim de jogo".to_string(), String::new(), branco)
        } else if self.turno_computador() {
            ("Computador pensando...".to_string(), String::new(), branco)
        } else {
            match self.qualidade.avaliacao(total) {
                None => ("Avaliação: calculando...".to_string(), String::new(), branco),
                Some(cp) => {
                    let cor = if self.pvp || cp.abs() < 30 { branco } else if (cp > 0) == self.humano_branco { VERDE } else { VERMELHO };
                    (format!("Avaliação: {}", analise::formatar(cp)), analise::descricao(cp), cor)
                }
            }
        };
        ui.label(RichText::new(texto).size(20.0).strong().color(cor));
        ui.label(RichText::new(desc).weak());
        ui.separator();

        let m = Material::calcular(&self.partida.atual);
        let saldo = m.saldo();
        ui.label(RichText::new("VANTAGEM DE MATERIAL").small().weak());
        let (t, c) = if saldo == 0 {
            ("Material igual".to_string(), branco)
        } else {
            (
                format!("{} +{}", if saldo > 0 { "Brancas" } else { "Pretas" }, saldo.abs()),
                if self.pvp { branco } else if (saldo > 0) == self.humano_branco { VERDE } else { VERMELHO },
            )
        };
        ui.label(RichText::new(t).size(17.0).strong().color(c));
        ui.label(RichText::new(format!("Brancas {} pts × {} pts Pretas", m.pontos_brancas, m.pontos_pretas)).weak());
        let nomes = ["", "P", "C", "B", "T", "D"];
        let lista = |v: &[usize]| v.iter().map(|&t| nomes[t]).collect::<Vec<_>>().join(" ");
        ui.label(format!("Capturadas pelas brancas: {}", lista(&m.cap_pelas_brancas)));
        ui.label(format!("Capturadas pelas pretas: {}", lista(&m.cap_pelas_pretas)));
        ui.separator();

        ui.label(RichText::new("QUALIDADE DOS LANCES").small().weak());
        let fmt = |r: [usize; 4]| format!("{} bons · {} imprecisões · {} erros · {} gafes", r[0], r[1], r[2], r[3]);
        if self.pvp {
            ui.label(format!("Brancas: {}", fmt(self.qualidade.resumo(true, total))));
            ui.label(format!("Pretas: {}", fmt(self.qualidade.resumo(false, total))));
        } else {
            ui.label(format!("Seus lances: {}", fmt(self.qualidade.resumo(self.humano_branco, total))));
        }
        ui.separator();

        let ab = abertura::detectar(&self.partida.lances_uci());
        ui.label(RichText::new("ABERTURA DETECTADA").small().weak());
        ui.label(RichText::new(ab.nome).strong().color(VERDE));
        ui.label(RichText::new(ab.variante).weak());
        ui.separator();

        ui.label(RichText::new("LANCES (avaliação após cada lance)").small().weak());
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            for (n, par) in self.partida.san.chunks(2).enumerate() {
                ui.horizontal(|ui| {
                    ui.monospace(format!("{:>3}.", n + 1));
                    for (k, s) in par.iter().enumerate() {
                        let i = n * 2 + k;
                        let marca = self.qualidade.marca(i).unwrap_or("");
                        let ev = self.qualidade.avaliacao(i + 1).map(analise::formatar_curto).unwrap_or_else(|| "...".to_string());
                        let cor = match marca {
                            "?!" => Color32::from_rgb(0xF0, 0xC2, 0x4B),
                            "?" => Color32::from_rgb(0xF2, 0x8C, 0x38),
                            "??" => Color32::from_rgb(0xF0, 0x5A, 0x5A),
                            _ => Color32::LIGHT_GRAY,
                        };
                        ui.label(RichText::new(format!("{:<8}{:<6}", format!("{}{}", s, marca), ev)).monospace().color(cor));
                    }
                });
            }
        });
    }

    fn ui_tabuleiro(&mut self, ui: &mut egui::Ui) {
        let sug = if self.mostrar_sugestao { self.sugestao.as_deref().and_then(uci_casas) } else { None };
        let previa = match (self.seta_origem, self.hover_seta) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        };
        let int = {
            let v = Visual {
                pos: &self.partida.atual,
                invertido: self.invertido,
                tema: self.tema,
                sel: self.sel,
                ultimo: self.ultimo,
                setas_extras: Vec::new(),
                setas_usuario: &self.setas,
                previa,
                sugestao: sug,
                mostrar_destinos: true,
            };
            tabuleiro::desenhar(ui, &v)
        };
        self.hover_seta = int.hover;
        if let Some(c) = int.sec_pressionado {
            self.seta_origem = Some(c);
        }
        if int.sec_solto {
            if let (Some(o), Some(c)) = (self.seta_origem.take(), int.hover) {
                self.alternar_seta(o, c);
            }
        }
        if let Some(c) = int.clique {
            self.setas.clear(); // clique esquerdo no tabuleiro remove as setas
            self.clique_casa(c);
        }
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        // promoção de peão
        if let Some(cands) = self.promocao.clone() {
            let mut escolha: Option<Lance> = None;
            egui::Window::new("Promover o peão para:").collapsible(false).resizable(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (nome, tipo) in [("Dama", Q), ("Torre", R), ("Bispo", B), ("Cavalo", N)] {
                        if ui.button(nome).clicked() {
                            escolha = cands.iter().copied().find(|&m| promo(m) == tipo);
                        }
                    }
                });
            });
            if let Some(m) = escolha {
                self.promocao = None;
                self.jogar(m);
            }
        }
        // fim da partida
        if let Some(msg) = self.fim_msg.clone() {
            let mut aberto = true;
            egui::Window::new("Fim da partida").open(&mut aberto).collapsible(false).show(ctx, |ui| {
                ui.label(RichText::new(msg).size(18.0));
            });
            if !aberto {
                self.fim_msg = None;
            }
        }
        // análise de PGN
        if self.dlg_pgn {
            let (mut aberto, mut analisar, mut usar_atual, mut abrir_arq) = (true, false, false, false);
            egui::Window::new("Analisar partida (PGN)").open(&mut aberto).default_width(640.0).show(ctx, |ui| {
                ui.label("Cole o PGN abaixo (lichess, chess.com...) ou informe o caminho de um arquivo:");
                ui.add(egui::TextEdit::multiline(&mut self.texto_pgn).desired_rows(14).desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    ui.label("Arquivo:");
                    ui.add(egui::TextEdit::singleline(&mut self.caminho_pgn).desired_width(360.0));
                    if ui.button("Abrir arquivo").clicked() {
                        abrir_arq = true;
                    }
                });
                egui::ComboBox::from_label("Análise").selected_text(self.nivel_analise.rotulo()).show_ui(ui, |ui| {
                    for n in NivelAnalise::TODOS {
                        ui.selectable_value(&mut self.nivel_analise, n, n.rotulo());
                    }
                });
                if let Some(e) = &self.erro_pgn {
                    ui.colored_label(Color32::from_rgb(255, 120, 120), e);
                }
                ui.horizontal(|ui| {
                    if ui.button("Analisar").clicked() {
                        analisar = true;
                    }
                    if ui.add_enabled(self.partida.total() >= 2, egui::Button::new("Usar a partida atual")).clicked() {
                        usar_atual = true;
                    }
                });
            });
            if !aberto {
                self.dlg_pgn = false;
            }
            if abrir_arq {
                match std::fs::read_to_string(self.caminho_pgn.trim()) {
                    Ok(t) => {
                        self.texto_pgn = t;
                        self.erro_pgn = None;
                    }
                    Err(e) => self.erro_pgn = Some(format!("Não foi possível ler o arquivo: {}", e)),
                }
            }
            if analisar {
                match pgn::analisar(&self.texto_pgn) {
                    Ok(p) => self.iniciar_revisao(p),
                    Err(e) => self.erro_pgn = Some(e),
                }
            }
            if usar_atual {
                let p = self.partida_atual_como_pgn();
                self.iniciar_revisao(p);
            }
        }
        // escolha do motor
        if self.dlg_motor {
            let (mut aberto, mut usar_sf, mut usar_interno) = (true, false, false);
            egui::Window::new("Motor de xadrez").open(&mut aberto).show(ctx, |ui| {
                ui.label(format!("Motor atual: {}", self.motor.nome()));
                ui.label("O Stockfish é procurado ao lado do programa, na pasta \"stockfish\", em STOCKFISH_PATH e no PATH.");
                ui.horizontal(|ui| {
                    ui.label("Caminho do Stockfish:");
                    ui.add(egui::TextEdit::singleline(&mut self.caminho_sf).desired_width(340.0));
                });
                if let Some(m) = &self.msg_motor {
                    ui.colored_label(Color32::from_rgb(255, 170, 120), m);
                }
                ui.horizontal(|ui| {
                    if ui.button("Usar este Stockfish").clicked() {
                        usar_sf = true;
                    }
                    if ui.button("Usar o motor próprio").clicked() {
                        usar_interno = true;
                    }
                });
            });
            if !aberto {
                self.dlg_motor = false;
            }
            if usar_sf {
                let caminho = self.caminho_sf.trim().to_string();
                match MotorStockfish::novo(&caminho) {
                    Ok(m) => {
                        salvar_caminho(&caminho);
                        self.msg_motor = None;
                        self.dlg_motor = false;
                        self.trocar_motor(Arc::new(m), None);
                    }
                    Err(e) => self.msg_motor = Some(format!("Não foi possível usar esse arquivo: {}", e)),
                }
            }
            if usar_interno {
                self.dlg_motor = false;
                self.trocar_motor(Arc::new(crate::motor::interno::MotorInterno), Some("motor próprio em uso.".to_string()));
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.processar_eventos();
        let (f11, esc, tecla_c) = ctx.input(|i| (i.key_pressed(egui::Key::F11), i.key_pressed(egui::Key::Escape), i.key_pressed(egui::Key::C)));
        if f11 {
            let c = !self.tela_cheia;
            self.tela_cheia(ctx, c);
        }
        if esc && self.tela_cheia {
            self.tela_cheia(ctx, false);
        }

        let mut acao = Acao::Nada;
        if matches!(self.tela, Tela::Revisao(_)) {
            let tema = self.tema;
            if let Tela::Revisao(r) = &mut self.tela {
                acao = r.ui(ctx, tema);
            }
        } else {
            if tecla_c {
                self.setas.clear();
            }
            egui::TopBottomPanel::top("topo").show(ctx, |ui| self.ui_topo(ui));
            egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
                ui.label(RichText::new(self.texto_status()).strong().size(15.0));
            });
            egui::SidePanel::right("lado").exact_width(380.0).show(ctx, |ui| self.ui_lateral(ui));
            egui::CentralPanel::default().show(ctx, |ui| self.ui_tabuleiro(ui));
            self.janelas(ctx);
        }

        match acao {
            Acao::Nada => {}
            Acao::Fechar => {
                if let Tela::Revisao(r) = &self.tela {
                    r.cancelar();
                }
                self.tela = Tela::Jogo;
                self.apos_mudanca();
            }
            Acao::Continuar { lances, ate, modo, avaliacoes } => {
                if let Tela::Revisao(r) = &self.tela {
                    r.cancelar();
                }
                self.continuar_partida(lances, ate, modo, avaliacoes);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(100)); // para receber as respostas do motor
    }
}
