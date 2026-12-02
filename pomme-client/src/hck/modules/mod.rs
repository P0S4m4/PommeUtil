use crate::app::input::InputKey;

pub mod render;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Leaf {
    Render(render::Leaf),
}
pub struct Obj {
    render: render::Obj,
}
pub struct Module<S> {
    state: State,
    settings: S,
}
pub struct State {
    enabled: bool,
    bind: Option<Bind>,
}
pub struct Bind {
    pub key: InputKey,
    pub is_hold: bool,
}

impl Obj {
    pub fn new() -> Self {
        Self {
            render: render::Obj::new(),
        }
    }
}
impl<S> Module<S> {
    pub fn new(state: State, settings: S) -> Self {
        Self { state, settings }
    }
}
impl State {
    pub fn new(enabled: bool, bind: Option<Bind>) -> Self {
        Self { enabled, bind }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
    }
}
impl Bind {
    pub fn toggle(key: InputKey) -> Self {
        Self {
            key,
            is_hold: false,
        }
    }
    pub fn hold(key: InputKey) -> Self {
        Self {
            key,
            is_hold: true,
        }
    }
}
