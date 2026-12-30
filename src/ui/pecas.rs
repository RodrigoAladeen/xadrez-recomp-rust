//! Peças desenhadas com formas simples (sem fontes nem imagens). Cada peça é um conjunto de círculos e polígonos
//! convexos num espaço 100x100. O contorno é desenhado primeiro (formas engrossadas) e o preenchimento por cima,
//! então a silhueta da união fica contornada.
use eframe::egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

enum Prim {
    Circ(f32, f32, f32),
    Poli(&'static [(f32, f32)]),
}

const BASE1: &[(f32, f32)] = &[(27.0, 78.0), (73.0, 78.0), (73.0, 87.0), (27.0, 87.0)];
const BASE2: &[(f32, f32)] = &[(21.0, 86.0), (79.0, 86.0), (79.0, 95.0), (21.0, 95.0)];

static PEAO: &[Prim] = &[
    Prim::Circ(50.0, 31.5, 12.5),
    Prim::Poli(&[(35.0, 42.0), (65.0, 42.0), (65.0, 49.0), (35.0, 49.0)]),
    Prim::Poli(&[(34.0, 80.0), (44.0, 47.0), (56.0, 47.0), (66.0, 80.0)]),
    Prim::Poli(BASE1),
    Prim::Poli(BASE2),
];
static TORRE: &[Prim] = &[
    Prim::Poli(&[(27.0, 19.0), (37.0, 19.0), (37.0, 39.0), (27.0, 39.0)]),
    Prim::Poli(&[(44.0, 19.0), (56.0, 19.0), (56.0, 39.0), (44.0, 39.0)]),
    Prim::Poli(&[(63.0, 19.0), (73.0, 19.0), (73.0, 39.0), (63.0, 39.0)]),
    Prim::Poli(&[(27.0, 30.0), (73.0, 30.0), (73.0, 40.0), (27.0, 40.0)]),
    Prim::Poli(&[(31.0, 36.0), (69.0, 36.0), (69.0, 43.0), (31.0, 43.0)]),
    Prim::Poli(&[(33.0, 80.0), (36.0, 40.0), (64.0, 40.0), (67.0, 80.0)]),
    Prim::Poli(BASE1),
    Prim::Poli(BASE2),
];
static BISPO: &[Prim] = &[
    Prim::Poli(&[(50.0, 20.0), (58.0, 26.0), (62.0, 37.0), (58.0, 48.0), (50.0, 54.0), (42.0, 48.0), (38.0, 37.0), (42.0, 26.0)]),
    Prim::Circ(50.0, 16.5, 4.5),
    Prim::Poli(&[(35.0, 48.0), (65.0, 48.0), (65.0, 55.0), (35.0, 55.0)]),
    Prim::Poli(&[(36.0, 80.0), (44.0, 50.0), (56.0, 50.0), (64.0, 80.0)]),
    Prim::Poli(BASE1),
    Prim::Poli(BASE2),
];
static CAVALO: &[Prim] = &[
    Prim::Poli(&[(30.0, 80.0), (40.0, 56.0), (52.0, 34.0), (68.0, 26.0), (74.0, 56.0), (70.0, 80.0)]),
    Prim::Poli(&[(20.0, 46.0), (28.0, 54.0), (44.0, 50.0), (40.0, 32.0), (28.0, 36.0)]),
    Prim::Poli(&[(34.0, 28.0), (46.0, 16.0), (58.0, 18.0), (60.0, 44.0), (42.0, 52.0), (36.0, 40.0)]),
    Prim::Poli(&[(46.0, 18.0), (50.0, 8.0), (56.0, 18.0)]),
    Prim::Poli(BASE1),
    Prim::Poli(BASE2),
];
static DAMA: &[Prim] = &[
    Prim::Poli(&[(21.0, 50.0), (28.0, 30.0), (35.0, 50.0)]),
    Prim::Poli(&[(32.0, 50.0), (39.0, 26.0), (46.0, 50.0)]),
    Prim::Poli(&[(43.0, 50.0), (50.0, 22.0), (57.0, 50.0)]),
    Prim::Poli(&[(54.0, 50.0), (61.0, 26.0), (68.0, 50.0)]),
    Prim::Poli(&[(65.0, 50.0), (72.0, 30.0), (79.0, 50.0)]),
    Prim::Circ(28.0, 27.0, 3.6),
    Prim::Circ(39.0, 23.0, 3.6),
    Prim::Circ(50.0, 19.0, 3.6),
    Prim::Circ(61.0, 23.0, 3.6),
    Prim::Circ(72.0, 27.0, 3.6),
    Prim::Poli(&[(31.0, 40.0), (69.0, 40.0), (69.0, 50.0), (31.0, 50.0)]),
    Prim::Poli(&[(33.0, 47.0), (67.0, 47.0), (67.0, 54.0), (33.0, 54.0)]),
    Prim::Poli(&[(33.0, 80.0), (37.0, 49.0), (63.0, 49.0), (67.0, 80.0)]),
    Prim::Poli(BASE1),
    Prim::Poli(BASE2),
];
static REI: &[Prim] = &[
    Prim::Poli(&[(46.0, 5.0), (54.0, 5.0), (54.0, 32.0), (46.0, 32.0)]),
    Prim::Poli(&[(39.0, 12.0), (61.0, 12.0), (61.0, 20.0), (39.0, 20.0)]),
    Prim::Poli(&[(30.0, 30.0), (70.0, 30.0), (70.0, 50.0), (30.0, 50.0)]),
    Prim::Poli(&[(33.0, 47.0), (67.0, 47.0), (67.0, 54.0), (33.0, 54.0)]),
    Prim::Poli(&[(33.0, 80.0), (37.0, 49.0), (63.0, 49.0), (67.0, 80.0)]),
    Prim::Poli(BASE1),
    Prim::Poli(BASE2),
];

fn prims(tipo: usize) -> &'static [Prim] {
    match tipo {
        1 => PEAO,
        2 => CAVALO,
        3 => BISPO,
        4 => TORRE,
        5 => DAMA,
        _ => REI,
    }
}

fn pt(o: Pos2, s: f32, x: f32, y: f32) -> Pos2 {
    pos2(o.x + x * s, o.y + y * s)
}

fn tracar(p: &Painter, pr: &Prim, o: Pos2, s: f32, fill: Color32, largura: f32, cor: Color32) {
    match pr {
        Prim::Circ(x, y, r) => {
            p.circle(pt(o, s, *x, *y), r * s, fill, Stroke::new(largura, cor));
        }
        Prim::Poli(ps) => {
            let v: Vec<Pos2> = ps.iter().map(|&(x, y)| pt(o, s, x, y)).collect();
            p.add(Shape::convex_polygon(v, fill, Stroke::new(largura, cor)));
        }
    }
}

/// Desenha a peça `tipo` (1..6) dentro do quadrado `r`.
pub fn desenhar(p: &Painter, tipo: usize, branca: bool, r: Rect) {
    let s = r.width() / 100.0;
    let o = r.min;
    let (preenche, contorno) = if branca {
        (Color32::from_rgb(244, 244, 246), Color32::from_rgb(27, 29, 34))
    } else {
        (Color32::from_rgb(52, 55, 63), Color32::from_rgb(4, 4, 5))
    };
    p.rect_filled(Rect::from_min_size(pos2(o.x + 18.0 * s, o.y + 88.0 * s), vec2(64.0 * s, 8.0 * s)), 4.0 * s, Color32::from_black_alpha(60));
    let formas = prims(tipo);
    if !branca {
        let aura = Color32::from_rgba_unmultiplied(255, 255, 255, 130);
        for f in formas {
            tracar(p, f, o, s, aura, 5.4 * s, aura);
        }
    }
    for f in formas {
        tracar(p, f, o, s, contorno, 2.8 * s, contorno);
    }
    for f in formas {
        tracar(p, f, o, s, preenche, 0.0, Color32::TRANSPARENT);
    }
    if tipo == 2 {
        p.circle_filled(pt(o, s, 37.2, 33.4), 2.0 * s, contorno); // olho do cavalo
    }
}
