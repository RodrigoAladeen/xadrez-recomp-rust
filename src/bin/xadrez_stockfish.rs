//! Versão com o Stockfish local (se não for encontrado, usa o motor próprio e avisa).
fn main() -> eframe::Result<()> {
    let (motor, aviso) = xadrez::motor::stockfish::criar_melhor_motor();
    xadrez::ui::app::executar(motor, aviso, true)
}
