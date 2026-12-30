//! Versão só com o motor próprio (nenhum programa externo).
use std::sync::Arc;
use xadrez::motor::interno::MotorInterno;

fn main() -> eframe::Result<()> {
    xadrez::ui::app::executar(Arc::new(MotorInterno), None, false)
}
