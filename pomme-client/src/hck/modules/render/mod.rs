use super::Module;

pub mod fullbright;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Leaf {
    FullBright(fullbright::Leaf),
}
pub struct Obj {
    // TBD: unpub
    pub fullbright: Module<fullbright::Settings>,
}

impl Obj {
    pub fn new() -> Self {
        Self {
            fullbright: fullbright::new(),
        }
    }
}
