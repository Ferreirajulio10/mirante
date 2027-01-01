//! Temas: cada tema é um conjunto de variáveis CSS. A lista aqui é a fonte da
//! verdade para o seletor da interface; as cores ficam em static/app.css.

pub const THEMES: &[(&str, &str)] = &[
    ("grafite", "Escuro"),
    ("papel", "Claro"),
];

pub fn is_valid(name: &str) -> bool {
    THEMES.iter().any(|(id, _)| *id == name)
}
