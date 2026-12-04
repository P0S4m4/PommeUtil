use crate::hck::bind::key::ModuleBind;

pub type BlockId = u64;

#[derive(Clone, Default)]
pub struct Modules {
    pub combat: Combat,
    pub render: Render,
    pub misc: Misc,
}

#[derive(Clone, Default)]
pub struct Combat {
    pub killaura: KillAura,
    pub velocity: Velocity,
}

#[derive(Clone, Default)]
pub struct Render {
    pub block_esp: BlockEsp,
    pub fullbright: Fullbright,
}

#[derive(Clone, Default)]
pub struct Misc {
    pub sprint: Sprint,
}

#[derive(Clone)]
pub struct KillAura {
    pub toggle: bool,
    pub bind: Option<ModuleBind>,
    pub range: f32,
    pub cps: u32,
}

impl Default for KillAura {
    fn default() -> Self {
        Self { toggle: false, bind: None, range: 3.0, cps: 8 }
    }
}

#[derive(Clone, Default)]
pub struct Velocity {
    pub toggle: bool,
    pub bind: Option<ModuleBind>,
}

#[derive(Clone)]
pub struct BlockEsp {
    pub toggle: bool,
    pub bind: Option<ModuleBind>,
    pub blocks: Vec<BlockEntry>,
    pub next_block_id: u64,
}

#[derive(Clone)]
pub struct BlockEntry {
    pub id: BlockId,
    pub name: String,
}

impl Default for BlockEsp {
    fn default() -> Self {
        Self {
            toggle: false,
            bind: None,
            blocks: vec![
                BlockEntry { id: 0, name: "Red Bed".into() },
                BlockEntry { id: 1, name: "Obsidian".into() },
            ],
            next_block_id: 2,
        }
    }
}

#[derive(Clone, Default)]
pub struct Fullbright {
    pub toggle: bool,
    pub bind: Option<ModuleBind>,
}

#[derive(Clone, Default)]
pub struct Sprint {
    pub toggle: bool,
    pub bind: Option<ModuleBind>,
}
