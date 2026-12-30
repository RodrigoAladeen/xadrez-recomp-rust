//! Tela de análise de uma partida (PGN): tabuleiro real com navegação, gráfico de avaliação, classificação,
//! explicação de cada lance e "jogar a partir daqui". O tabuleiro mostra a posição ANTES do lance selecionado.
use super::tabuleiro::{self, uci_casas, Tema, Visual};
use crate::analise::{self, Analisador, Classificacao};
use crate::pgn::PartidaPgn;
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense, Stroke};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modo {
    BrancasVsComputador,
    PretasVsComputador,
    Pvp,
}

pub enum Acao {
    Nada,
    Fechar,
    Continuar { lances: Vec<String>, ate: usize, modo: Modo, avaliacoes: Vec<(usize, i32)> },
}

pub struct Revisao {
    partida: PartidaPgn,
    analisador: Analisador,
    atual: usize,
    invertido: bool,
    mostrar_melhor: bool,
    mostrar_jogado: bool,
    escolhendo: bool,
}

fn cor(c: Classificacao) -> Color32 {
    let (r, g, b) = c.rgb();
    Color32::from_rgb(r, g, b)
}

impl Revisao {
    pub fn nova(partida: PartidaPgn, analisador: Analisador) -> Revisao {
        Revisao { partida, analisador, atual: 0, invertido: false, mostrar_melhor: true, mostrar_jogado: true, escolhendo: false }
    }

    pub fn cancelar(&self) {
        self.analisador.cancelar();
    }

    fn continuar(&self, modo: Modo) -> Acao {
        let avaliacoes: Vec<(usize, i32)> = (0..=self.atual).filter_map(|i| self.analisador.avaliacao(i).map(|cp| (i, cp))).collect();
        let lances = self.analisador.lances_uci[..self.atual.min(self.analisador.total())].to_vec();
        Acao::Continuar { lances, ate: self.atual, modo, avaliacoes }
    }

    pub fn ui(&mut self, ctx: &egui::Context, tema: Tema) -> Acao {
        let total = self.analisador.total();
        let feitas = self.analisador.concluidas();
        if feitas < total + 1 {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        let (esq, dir, ini, fim) = ctx.input(|i| {
            (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight), i.key_pressed(egui::Key::Home), i.key_pressed(egui::Key::End))
        });
        if esq {
            self.atual = self.atual.saturating_sub(1);
        }
        if dir {
            self.atual = (self.atual + 1).min(total);
        }
        if ini {
            self.atual = 0;
        }
        if fim {
            self.atual = total;
        }
        let mut acao = Acao::Nada;

        egui::TopBottomPanel::top("rev_topo").show(ctx, |ui| {
            ui.label(
                RichText::new(format!(
                    "{} (brancas)  x  {} (pretas)   —   Resultado {}   —   {}",
                    self.partida.brancas(),
                    self.partida.pretas(),
                    self.partida.resultado,
                    self.partida.tag("Date", "").replace('.', "/")
                ))
                .strong()
                .size(15.0),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button("|<").clicked() {
                    self.atual = 0;
                }
                if ui.button("<  Anterior").clicked() {
                    self.atual = self.atual.saturating_sub(1);
                }
                if ui.button("Próximo  >").clicked() {
                    self.atual = (self.atual + 1).min(total);
                }
                if ui.button(">|").clicked() {
                    self.atual = total;
                }
                if ui.button("Girar tabuleiro").clicked() {
                    self.invertido = !self.invertido;
                }
                ui.checkbox(&mut self.mostrar_melhor, "Seta do melhor lance (verde)");
                ui.checkbox(&mut self.mostrar_jogado, "Seta do lance jogado");
                if ui.button("Jogar a partir daqui").clicked() {
                    self.escolhendo = true;
                }
                if ui.button("Fechar").clicked() {
                    acao = Acao::Fechar;
                }
            });
        });
        egui::TopBottomPanel::bottom("rev_status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if feitas >= total + 1 {
                    ui.label("Análise concluída. Use ← → do teclado para navegar.");
                } else {
                    ui.label(format!("Analisando posições... {} de {}", feitas, total + 1));
                    ui.add(egui::ProgressBar::new(feitas as f32 / (total + 1) as f32).desired_width(200.0));
                }
            });
        });
        egui::SidePanel::right("rev_lado").exact_width(440.0).show(ctx, |ui| self.lateral(ui));
        egui::CentralPanel::default().show(ctx, |ui| self.painel_tabuleiro(ui, tema));

        if self.escolhendo {
            let mut aberto = true;
            let mut escolha: Option<Modo> = None;
            let atual = self.atual;
            egui::Window::new("Jogar a partir daqui").open(&mut aberto).collapsible(false).show(ctx, |ui| {
                ui.label(format!("Continuar a partida depois de {} lances:", atual));
                if ui.button("Jogar de brancas contra o computador").clicked() {
                    escolha = Some(Modo::BrancasVsComputador);
                }
                if ui.button("Jogar de pretas contra o computador").clicked() {
                    escolha = Some(Modo::PretasVsComputador);
                }
                if ui.button("Dois jogadores (PvP)").clicked() {
                    escolha = Some(Modo::Pvp);
                }
            });
            if !aberto {
                self.escolhendo = false;
            }
            if let Some(m) = escolha {
                self.escolhendo = false;
                acao = self.continuar(m);
            }
        }
        acao
    }

    fn painel_tabuleiro(&mut self, ui: &mut egui::Ui, tema: Tema) {
        let total = self.analisador.total();
        let mut extras: Vec<(usize, usize, Color32)> = Vec::new();
        if self.atual < total {
            let jogado = self.analisador.lances_uci[self.atual].clone();
            let melhor = self.analisador.resultado(self.atual).and_then(|r| r.melhor);
            let igual = melhor.as_deref() == Some(jogado.as_str());
            let verde = Color32::from_rgba_unmultiplied(53, 194, 90, 200);
            if self.mostrar_melhor && !igual {
                if let Some((a, b)) = melhor.as_deref().and_then(uci_casas) {
                    extras.push((a, b, verde));
                }
            }
            if self.mostrar_jogado {
                let c = if igual {
                    verde
                } else {
                    match self.analisador.classificar(self.atual) {
                        Some(cl) => {
                            let (r, g, b) = cl.rgb();
                            Color32::from_rgba_unmultiplied(r, g, b, 210)
                        }
                        None => Color32::from_rgba_unmultiplied(255, 160, 0, 210),
                    }
                };
                if let Some((a, b)) = uci_casas(&jogado) {
                    extras.push((a, b, c));
                }
            }
        }
        let v = Visual {
            pos: &self.analisador.posicoes[self.atual],
            invertido: self.invertido,
            tema,
            sel: None,
            ultimo: None,
            setas_extras: extras,
            setas_usuario: &[],
            previa: None,
            sugestao: None,
            mostrar_destinos: false,
        };
        tabuleiro::desenhar(ui, &v);
    }

    fn grafico(&mut self, ui: &mut egui::Ui) {
        let total = self.analisador.total();
        let (resp, p) = ui.allocate_painter(vec2(ui.available_width(), 100.0), Sense::click_and_drag());
        let r = resp.rect;
        p.rect_filled(r, 2.0, Color32::from_rgb(0x2A, 0x2D, 0x34));
        let passo = ((r.width() - 12.0) / total.max(1) as f32).max(1.0);
        let x_de = |i: usize| r.min.x + 6.0 + i as f32 * passo;
        let y_de = |cp: i32| -> f32 {
            let v = 2.0 / (1.0 + (-0.00368208 * analise::limitar(cp) as f32).exp()) - 1.0;
            r.center().y - v * (r.height() / 2.0 - 6.0)
        };
        for i in 0..=total {
            if let Some(cp) = self.analisador.avaliacao(i) {
                let (x0, x1) = ((x_de(i) - passo / 2.0).max(r.min.x), (x_de(i) + passo / 2.0).min(r.max.x));
                p.rect_filled(Rect::from_min_max(pos2(x0, y_de(cp)), pos2(x1, r.max.y)), 0.0, Color32::from_rgb(0xE6, 0xE8, 0xEC));
            }
        }
        p.line_segment([pos2(r.min.x, r.center().y), pos2(r.max.x, r.center().y)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(220, 70, 70, 160)));
        for i in 0..total {
            if let (Some(c), Some(cp)) = (self.analisador.classificar(i), self.analisador.avaliacao(i + 1)) {
                if c.e_ruim() || c == Classificacao::Brilhante {
                    p.circle_filled(pos2(x_de(i + 1), y_de(cp)), 3.5, cor(c));
                }
            }
        }
        p.line_segment([pos2(x_de(self.atual), r.min.y), pos2(x_de(self.atual), r.max.y)], Stroke::new(2.0, Color32::from_rgb(255, 170, 0)));
        if resp.clicked() || resp.dragged() {
            if let Some(q) = resp.interact_pointer_pos() {
                self.atual = (((q.x - r.min.x - 6.0) / passo).round().max(0.0) as usize).min(total);
            }
        }
    }

    fn cartao(&mut self, ui: &mut egui::Ui, total: usize) {
        if self.atual >= total {
            ui.label(RichText::new("Fim da partida").size(17.0).strong());
            let fim = &self.analisador.posicoes[total];
            let motivo = if fim.legais(false).is_empty() { if fim.em_xeque() { "Xeque-mate." } else { "Afogamento." } } else { "" };
            ui.label(format!("Resultado: {}", self.partida.resultado));
            ui.label(format!("{} Volte com ← para rever os lances ou use \"Jogar a partir daqui\".", motivo));
            return;
        }
        let numero = format!("{}{}", self.atual / 2 + 1, if self.atual % 2 == 0 { ". " } else { "... " });
        match self.analisador.classificar(self.atual) {
            None => {
                ui.label(RichText::new(format!("Lance {}{}", numero, self.analisador.san(self.atual))).size(17.0).strong());
                ui.label("Este lance ainda está sendo avaliado...");
            }
            Some(c) => {
                ui.label(RichText::new(format!("{}{}{}  —  {}", numero, self.analisador.san(self.atual), c.simbolo(), c.rotulo())).size(17.0).strong().color(cor(c)));
                if let (Some(a), Some(d)) = (self.analisador.avaliacao(self.atual), self.analisador.avaliacao(self.atual + 1)) {
                    let mut t = format!("Avaliação (brancas): {} → {}", analise::formatar(a), analise::formatar(d));
                    if let Some(m) = self.analisador.melhor_san(self.atual) {
                        if m != self.analisador.san(self.atual) {
                            t.push_str(&format!("   |   Melhor: {}", m));
                        }
                    }
                    ui.label(RichText::new(t).weak());
                }
                let texto = self.analisador.explicar(self.atual).unwrap_or_default();
                egui::ScrollArea::vertical().id_source("explicacao").max_height(190.0).show(ui, |ui| {
                    ui.label(texto);
                });
            }
        }
    }

    fn lateral(&mut self, ui: &mut egui::Ui) {
        let total = self.analisador.total();
        ui.label(RichText::new("AVALIAÇÃO (clique para navegar)").small().weak());
        self.grafico(ui);
        ui.separator();

        ui.label(RichText::new("RESUMO").small().weak());
        let (cb, cp) = (self.analisador.contagem(true), self.analisador.contagem(false));
        let pct = |v: Option<f64>| v.map(|x| format!("{:.1}%", x)).unwrap_or_else(|| "—".to_string());
        egui::Grid::new("resumo").show(ui, |ui| {
            ui.label("");
            ui.label("Brancas");
            ui.label("Pretas");
            ui.end_row();
            ui.label("Precisão (estimada)");
            ui.label(pct(self.analisador.precisao(true)));
            ui.label(pct(self.analisador.precisao(false)));
            ui.end_row();
            for c in Classificacao::TODAS {
                if c == Classificacao::Bom {
                    continue;
                }
                ui.colored_label(cor(c), c.rotulo());
                ui.label(cb[c.indice()].to_string());
                ui.label(cp[c.indice()].to_string());
                ui.end_row();
            }
        });
        ui.separator();

        ui.label(RichText::new("LANCE SELECIONADO").small().weak());
        self.cartao(ui, total);
        ui.separator();

        ui.label(RichText::new("LANCES  (!! brilhante  ! melhor  ?! imprecisão  ? erro  ?? gafe)").small().weak());
        egui::ScrollArea::vertical().id_source("lista_lances").auto_shrink([false, false]).show(ui, |ui| {
            for i in 0..=total {
                let classe = if i < total { self.analisador.classificar(i) } else { None };
                let txt = if i >= total {
                    format!("Fim da partida  {}", self.partida.resultado)
                } else {
                    let num = if i % 2 == 0 { format!("{}. ", i / 2 + 1) } else { format!("{}... ", i / 2 + 1) };
                    let ev = self.analisador.avaliacao(i + 1).map(analise::formatar_curto).unwrap_or_else(|| "...".to_string());
                    format!("{:<7}{:<9}{:<3}{}", num, self.analisador.san(i), classe.map(|c| c.simbolo()).unwrap_or(""), ev)
                };
                let cor_txt = match classe {
                    Some(c) if c.e_ruim() || c == Classificacao::Brilhante => cor(c),
                    _ => Color32::LIGHT_GRAY,
                };
                if ui.selectable_label(self.atual == i, RichText::new(txt).monospace().color(cor_txt)).clicked() {
                    self.atual = i;
                }
            }
        });
    }
}
