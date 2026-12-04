pub mod alts;
pub mod configs;
pub mod modules;
pub mod proxy;
pub mod servers;

pub use alts::Alts;
pub use configs::Configs;
pub use modules::Modules;
pub use proxy::Proxy;
pub use servers::Servers;

pub struct State {
    pub modules: Modules,
    pub configs: Configs,
    pub servers: Servers,
    pub alts: Alts,
    pub proxy: Proxy,
}

impl State {
    pub fn new() -> Self {
        Self {
            modules: Modules::default(),
            configs: Configs::new(),
            servers: Servers::new(),
            alts: Alts::new(),
            proxy: Proxy::default(),
        }
    }
}

impl Default for State {
    fn default() -> Self { Self::new() }
}
