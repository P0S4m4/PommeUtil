//! Typed object paths.
//!
//! The empty path identifies the Hck root. Every following segment is a typed
//! enum value; display names are never used for lookup.

use crate::hck::modules::{ModuleCategory, ModuleId, SettingId};

use super::id::{AccountId, ConfigNodeId, ServerId};

/// One segment of a path through the object tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PathSegment {
    Root(RootObject),
    ModuleCategory(ModuleCategory),
    Module(ModuleId),
    /// Repeated for every level of a nested module setting tree.
    Setting(SettingId),
    Account(AccountId),
    /// Repeated for nested configuration groups and their configuration leaves.
    ConfigNode(ConfigNodeId),
    Server(ServerId),
}

/// The statically known objects immediately below the Hck root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RootObject {
    AltManager,
    Configs,
    Modules,
    Proxy,
    Servers,
}

impl RootObject {
    pub const ALL: [Self; 5] = [
        Self::AltManager,
        Self::Configs,
        Self::Modules,
        Self::Proxy,
        Self::Servers,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::AltManager => "AltManager",
            Self::Configs => "Configs",
            Self::Modules => "Modules",
            Self::Proxy => "Proxy",
            Self::Servers => "Servers",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::AltManager => "Manage Minecraft accounts.",
            Self::Configs => "Browse and manage configurations.",
            Self::Modules => "Browse compiled-in modules.",
            Self::Proxy => "Manage proxy settings.",
            Self::Servers => "Manage multiplayer servers.",
        }
    }
}

/// Stable address of an object in the current object tree.
///
/// Paths are intentionally values rather than references. They can be kept by
/// navigation state and safely re-resolved after the underlying tree changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ObjectPath {
    segments: Vec<PathSegment>,
}

impl ObjectPath {
    pub fn root() -> Self {
        Self::default()
    }

    pub fn from_segments(segments: impl Into<Vec<PathSegment>>) -> Self {
        Self {
            segments: segments.into(),
        }
    }

    pub fn segments(&self) -> &[PathSegment] {
        &self.segments
    }

    pub fn is_root(&self) -> bool {
        self.segments.is_empty()
    }

    pub fn len(&self) -> usize {
        self.segments.len()
    }

    pub fn is_empty(&self) -> bool {
        self.is_root()
    }

    pub fn last(&self) -> Option<PathSegment> {
        self.segments.last().copied()
    }

    pub fn child(&self, segment: PathSegment) -> Self {
        let mut segments = self.segments.clone();
        segments.push(segment);
        Self { segments }
    }

    pub fn parent(&self) -> Option<Self> {
        if self.is_root() {
            return None;
        }

        let mut segments = self.segments.clone();
        segments.pop();
        Some(Self { segments })
    }

    /// Whether `self` is equal to or below `ancestor` in the path hierarchy.
    pub fn is_at_or_below(&self, ancestor: &Self) -> bool {
        self.segments.starts_with(&ancestor.segments)
    }

    /// Returns the prefix ending immediately before `depth` segments.
    pub fn prefix(&self, depth: usize) -> Option<Self> {
        (depth <= self.segments.len()).then(|| Self {
            segments: self.segments[..depth].to_vec(),
        })
    }
}
