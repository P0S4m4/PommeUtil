#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KeyCode {
    Char(char),
    F(u8),
    Esc,
    Enter,
    Backspace,
    Tab,
    Space,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl Mods {
    pub const NONE: Self = Mods { shift: false, ctrl: false, alt: false };
    pub const SHIFT: Self = Mods { shift: true, ctrl: false, alt: false };
    pub const CTRL: Self = Mods { shift: false, ctrl: true, alt: false };
    pub const ALT: Self = Mods { shift: false, ctrl: false, alt: true };
    pub const ALT_SHIFT: Self = Mods { shift: true, ctrl: false, alt: true };
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Key {
    pub code: KeyCode,
    pub mods: Mods,
}

impl Key {
    pub fn plain(c: char) -> Self {
        Key { code: KeyCode::Char(c), mods: Mods::NONE }
    }
    pub fn ctrl(c: char) -> Self {
        Key { code: KeyCode::Char(c), mods: Mods::CTRL }
    }
    pub fn alt(c: char) -> Self {
        Key { code: KeyCode::Char(c), mods: Mods::ALT }
    }
    pub fn alt_shift(c: char) -> Self {
        Key { code: KeyCode::Char(c), mods: Mods::ALT_SHIFT }
    }
    pub fn alt_code(code: KeyCode) -> Self {
        Key { code, mods: Mods::ALT }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BindMode {
    Toggle,
    Hold,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ModuleBind {
    pub key: Key,
    pub mode: BindMode,
}

impl ModuleBind {
    pub fn new(key: Key, mode: BindMode) -> Self {
        Self { key, mode }
    }
}

pub fn format_key(key: &Key) -> String {
    let mut s = String::new();
    if key.mods.ctrl { s.push_str("CTRL+"); }
    if key.mods.alt { s.push_str("ALT+"); }
    if key.mods.shift { s.push_str("SHIFT+"); }
    match key.code {
        KeyCode::Char(c) => s.push(c.to_ascii_uppercase()),
        KeyCode::F(n) => s.push_str(&format!("F{}", n)),
        KeyCode::Esc => s.push_str("ESC"),
        KeyCode::Enter => s.push_str("ENTER"),
        KeyCode::Backspace => s.push_str("BS"),
        KeyCode::Tab => s.push_str("TAB"),
        KeyCode::Space => s.push_str("SPC"),
    }
    s
}
