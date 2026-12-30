//! Tabuleiro gráfico: casas, peças, destaques (último lance, xeque, seleção, destinos) e setas.
use super::pecas;
use crate::regras::*;
use eframe::egui::{pos2, vec2, Align2, Color32, FontId, Painter, PointerButton, Pos2, Rect, Sense, Shape, Stroke, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tema {
    Azul,
    Verde,
    Madeira,
}

impl Tema {
    pub const TODOS: [Tema; 3] = [Tema::Azul, Tema::Verde, Tema::Madeira];
    pub fn rotulo(self) -> &'static str {
        match self {
            Tema::Azul => "Azul",
            Tema::Verde => "Verde",
            Tema::Madeira => "Madeira",
        }
    }
    /// (casa clara, casa escura)
    fn cores(self) -> (Color32, Color32) {
        match self {
            Tema::Azul => (Color32::from_rgb(0xEA, 0xE9, 0xD6), Color32::from_rgb(0x4B, 0x73, 0x99)),
            Tema::Verde => (Color32::from_rgb(0xEE, 0xEE, 0xD2), Color32::from_rgb(0x5C, 0x8A, 0x47)),
            Tema::Madeira => (Color32::from_rgb(0xF3, 0xE1, 0xB8), Color32::from_rgb(0x9A, 0x6A, 0x3F)),
        }
    }
}

/// Tudo o que o tabuleiro precisa para se desenhar.
pub struct Visual<'a> {
    pub pos: &'a Posicao,
    pub invertido: bool,
    pub tema: Tema,
    pub sel: Option<usize>,
    pub ultimo: Option<(usize, usize)>,
    /// Setas de análise (origem, destino, cor).
    pub setas_extras: Vec<(usize, usize, Color32)>,
    pub setas_usuario: &'a [(usize, usize)],
    pub previa: Option<(usize, usize)>,
    pub sugestao: Option<(usize, usize)>,
    pub mostrar_destinos: bool,
}

#[derive(Default)]
pub struct Interacao {
    /// Clique esquerdo numa casa.
    pub clique: Option<usize>,
    /// Botão direito pressionado numa casa.
    pub sec_pressionado: Option<usize>,
    /// Botão direito foi solto neste quadro.
    pub sec_solto: bool,
    /// Casa sob o ponteiro.
    pub hover: Option<usize>,
}

/// "e2e4" -> (52, 36)
pub fn uci_casas(uci: &str) -> Option<(usize, usize)> {
    let b = uci.as_bytes();
    if b.len() < 4 {
        return None;
    }
    let f = |c: u8, r: u8| -> Option<usize> {
        if (b'a'..=b'h').contains(&c) && (b'1'..=b'8').contains(&r) {
            Some((8 - (r - b'0') as usize) * 8 + (c - b'a') as usize)
        } else {
            None
        }
    };
    Some((f(b[0], b[1])?, f(b[2], b[3])?))
}

fn brilho(p: &Painter, r: Rect) {
    p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 214, 0, 95));
    let (c, l) = (r.center(), r.width());
    for (f, a) in [(0.45f32, 40u8), (0.32, 55), (0.20, 70)] {
        p.circle_filled(c, l * f, Color32::from_rgba_unmultiplied(255, 236, 110, a));
    }
    p.rect_stroke(r.shrink(1.0), 0.0, Stroke::new((l / 28.0).max(2.0), Color32::from_rgba_unmultiplied(255, 240, 150, 190)));
}

fn xeque(p: &Painter, r: Rect, mate: bool) {
    if mate {
        p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(200, 0, 0, 215));
        p.rect_stroke(r.shrink(2.0), 0.0, Stroke::new((r.width() / 16.0).max(3.0), Color32::from_rgb(110, 0, 0)));
    } else {
        for (f, a) in [(0.62f32, 60u8), (0.46, 90), (0.32, 120), (0.20, 150)] {
            p.circle_filled(r.center(), r.width() * f, Color32::from_rgba_unmultiplied(255, 40, 40, a));
        }
    }
}

/// Seta (ou círculo, se origem = destino). Lances de cavalo saem em "L".
fn seta(p: &Painter, a: usize, b: usize, cor: Color32, centro: &dyn Fn(usize) -> Pos2, lado: f32) {
    if a == b {
        p.circle_stroke(centro(a), lado * 0.42, Stroke::new((lado * 0.07).max(3.0), cor));
        return;
    }
    let (pa, pb) = (centro(a), centro(b));
    let (dc, dl) = ((a % 8) as i32 - (b % 8) as i32, (a / 8) as i32 - (b / 8) as i32);
    let mut pts = vec![pa];
    if (dc.abs() == 1 && dl.abs() == 2) || (dc.abs() == 2 && dl.abs() == 1) {
        pts.push(if dl.abs() == 2 { pos2(pa.x, pb.y) } else { pos2(pb.x, pa.y) });
    }
    pts.push(pb);
    let n = pts.len();
    let dir = (pts[n - 1] - pts[n - 2]).normalized();
    let perp = vec2(-dir.y, dir.x);
    let (largura, cabeca, meia, folga) = (lado * 0.17, lado * 0.40, lado * 0.26, lado * 0.10);
    let ponta = pts[n - 1] - dir * folga;
    let base = ponta - dir * cabeca;
    pts[n - 1] = base;
    let tr = Stroke::new(largura, cor);
    for w in pts.windows(2) {
        p.line_segment([w[0], w[1]], tr);
    }
    for &q in pts.iter() {
        p.circle_filled(q, largura / 2.0, cor);
    }
    p.add(Shape::convex_polygon(vec![ponta, base + perp * meia, base - perp * meia], cor, Stroke::NONE));
}

pub fn desenhar(ui: &mut Ui, v: &Visual) -> Interacao {
    let tam = ui.available_size();
    let (resp, p) = ui.allocate_painter(tam, Sense::click());
    let rect = resp.rect;
    let lado = ((rect.width().min(rect.height()) - 44.0) / 8.0).floor().max(16.0);
    let origem = pos2(rect.center().x - 4.0 * lado, rect.center().y - 4.0 * lado);
    p.rect_filled(rect, 0.0, Color32::from_rgb(0x16, 0x18, 0x1D));

    let casa_rect = |sq: usize| -> Rect {
        let (c, r) = (sq % 8, sq / 8);
        let (cc, rr) = if v.invertido { (7 - c, 7 - r) } else { (c, r) };
        Rect::from_min_size(pos2(origem.x + cc as f32 * lado, origem.y + rr as f32 * lado), vec2(lado, lado))
    };
    let casa_em = |q: Pos2| -> Option<usize> {
        let (x, y) = ((q.x - origem.x) / lado, (q.y - origem.y) / lado);
        if x < 0.0 || y < 0.0 || x >= 8.0 || y >= 8.0 {
            return None;
        }
        let (cc, rr) = (x as usize, y as usize);
        let (c, r) = if v.invertido { (7 - cc, 7 - rr) } else { (cc, rr) };
        Some(r * 8 + c)
    };

    // --- entrada
    let hover = ui.input(|i| i.pointer.hover_pos()).and_then(|q| casa_em(q));
    let clique = if resp.clicked() { resp.interact_pointer_pos().and_then(|q| casa_em(q)) } else { None };
    let (sp, ss) = ui.input(|i| (i.pointer.button_pressed(PointerButton::Secondary), i.pointer.button_released(PointerButton::Secondary)));
    let inter = Interacao { clique, sec_pressionado: if sp { hover } else { None }, sec_solto: ss, hover };

    // --- destaques calculados
    let mut destinos: Vec<(usize, bool)> = Vec::new();
    if v.mostrar_destinos {
        if let Some(s) = v.sel {
            for m in v.pos.legais(false) {
                if de(m) == s {
                    destinos.push((para(m), v.pos.captura_real(m)));
                }
            }
        }
    }
    let rei_xeque = if v.pos.em_xeque() { v.pos.casa_rei(v.pos.brancas) } else { None };
    let mate = rei_xeque.is_some() && v.pos.legais(false).is_empty();
    let (clara, escura) = v.tema.cores();

    p.rect_filled(Rect::from_min_size(origem, vec2(8.0 * lado, 8.0 * lado)).expand(6.0), 6.0, Color32::from_rgb(0x2B, 0x2F, 0x38));
    for sq in 0..64usize {
        let r = casa_rect(sq);
        let (linha, coluna) = (sq / 8, sq % 8);
        p.rect_filled(r, 0.0, if (linha + coluna) % 2 == 1 { escura } else { clara });
        if let Some((a, b)) = v.ultimo {
            if sq == a || sq == b {
                brilho(&p, r);
            }
        }
        if Some(sq) == v.sel {
            p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(60, 220, 110, 150));
        }
        if Some(sq) == rei_xeque {
            xeque(&p, r, mate);
        }
        let peca = v.pos.b[sq];
        if peca != 0 {
            pecas::desenhar(&p, peca.unsigned_abs() as usize, peca > 0, r);
        }
        if let Some(&(_, captura)) = destinos.iter().find(|(d, _)| *d == sq) {
            let marca = Color32::from_black_alpha(80);
            if captura {
                p.circle_stroke(r.center(), lado * 0.42, Stroke::new((lado / 14.0).max(3.0), marca));
            } else {
                p.circle_filled(r.center(), lado / 7.0, marca);
            }
        }
    }

    // --- coordenadas
    let cor_txt = Color32::from_rgb(0xC9, 0xCE, 0xDA);
    for i in 0..8usize {
        let letra = (b'a' + if v.invertido { 7 - i } else { i } as u8) as char;
        let num = if v.invertido { i + 1 } else { 8 - i };
        p.text(pos2(origem.x + (i as f32 + 0.5) * lado, origem.y + 8.0 * lado + 16.0), Align2::CENTER_CENTER, letra.to_string(), FontId::proportional(13.0), cor_txt);
        p.text(pos2(origem.x - 16.0, origem.y + (i as f32 + 0.5) * lado), Align2::CENTER_CENTER, num.to_string(), FontId::proportional(13.0), cor_txt);
    }

    // --- setas
    let centro = |sq: usize| casa_rect(sq).center();
    if let Some((a, b)) = v.sugestao {
        seta(&p, a, b, Color32::from_rgba_unmultiplied(0, 150, 255, 160), &centro, lado);
    }
    for &(a, b, cor) in v.setas_extras.iter() {
        seta(&p, a, b, cor, &centro, lado);
    }
    for &(a, b) in v.setas_usuario.iter() {
        seta(&p, a, b, Color32::from_rgba_unmultiplied(255, 160, 0, 205), &centro, lado);
    }
    if let Some((a, b)) = v.previa {
        seta(&p, a, b, Color32::from_rgba_unmultiplied(255, 160, 0, 115), &centro, lado);
    }
    inter
}
