pub mod modules;
pub mod setting;
pub mod ui;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Root {
    Modules(modules::Leaf),
    Alt(), // TBD
    Servers(), // TBD
}
pub struct Hck {
    // TBD: unpub
    pub modules: modules::Obj,
}

impl Hck {
    pub fn new() -> Self {
        Self {
            modules: modules::Obj::new(),
        }
    }
}
