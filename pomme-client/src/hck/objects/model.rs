//! Domain data owned by the Hck object environment.
//!
//! This phase only provides the dynamic collections needed by the initial
//! object tree. Their richer account/server/config behavior can be added
//! without changing path or resolver semantics.

use std::collections::HashSet;

use super::arena::GenerationalArena;
use super::id::{AccountId, ConfigNodeId, ServerId};
use crate::hck::modules::{self, ModuleDefinition, ModuleId, SettingDefinition, SettingId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    name: String,
    username: String,
}

impl Account {
    pub fn new(name: impl Into<String>, username: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            username: username.into(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn username(&self) -> &str {
        &self.username
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    name: String,
    address: String,
}

impl Server {
    pub fn new(name: impl Into<String>, address: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            address: address.into(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn address(&self) -> &str {
        &self.address
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigNodeKind {
    Group,
    Config,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigNode {
    name: String,
    kind: ConfigNodeKind,
    parent: Option<ConfigNodeId>,
    children: Vec<ConfigNodeId>,
}

impl ConfigNode {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> ConfigNodeKind {
        self.kind
    }

    pub fn parent(&self) -> Option<ConfigNodeId> {
        self.parent
    }

    pub fn children(&self) -> &[ConfigNodeId] {
        &self.children
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigTreeError {
    UnknownParent(ConfigNodeId),
    ParentIsConfig(ConfigNodeId),
    UnknownNode(ConfigNodeId),
}

/// Hierarchical in-memory index of configuration groups and config leaves.
///
/// The tree stores IDs in parent nodes; the actual nodes live in a generational
/// arena. Removing a group removes its descendants and invalidates every old
/// path into that subtree.
pub struct ConfigTree {
    nodes: GenerationalArena<ConfigNode, ConfigNodeId>,
    roots: Vec<ConfigNodeId>,
}

impl Default for ConfigTree {
    fn default() -> Self {
        Self {
            nodes: GenerationalArena::new(),
            roots: Vec::new(),
        }
    }
}

impl ConfigTree {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_group(
        &mut self,
        parent: Option<ConfigNodeId>,
        name: impl Into<String>,
    ) -> Result<ConfigNodeId, ConfigTreeError> {
        self.insert_node(parent, name.into(), ConfigNodeKind::Group)
    }

    pub fn insert_config(
        &mut self,
        parent: Option<ConfigNodeId>,
        name: impl Into<String>,
    ) -> Result<ConfigNodeId, ConfigTreeError> {
        self.insert_node(parent, name.into(), ConfigNodeKind::Config)
    }

    fn insert_node(
        &mut self,
        parent: Option<ConfigNodeId>,
        name: String,
        kind: ConfigNodeKind,
    ) -> Result<ConfigNodeId, ConfigTreeError> {
        if let Some(parent_id) = parent {
            let parent_node = self
                .nodes
                .get(parent_id)
                .ok_or(ConfigTreeError::UnknownParent(parent_id))?;

            if parent_node.kind != ConfigNodeKind::Group {
                return Err(ConfigTreeError::ParentIsConfig(parent_id));
            }
        }

        let id = self.nodes.insert(ConfigNode {
            name,
            kind,
            parent,
            children: Vec::new(),
        });

        match parent {
            Some(parent_id) => self
                .nodes
                .get_mut(parent_id)
                .expect("validated config parent disappeared during insertion")
                .children
                .push(id),
            None => self.roots.push(id),
        }

        Ok(id)
    }

    pub fn get(&self, id: ConfigNodeId) -> Option<&ConfigNode> {
        self.nodes.get(id)
    }

    pub fn roots(&self) -> &[ConfigNodeId] {
        &self.roots
    }

    pub fn children(&self, parent: ConfigNodeId) -> Option<&[ConfigNodeId]> {
        self.nodes.get(parent).map(ConfigNode::children)
    }

    pub fn contains(&self, id: ConfigNodeId) -> bool {
        self.nodes.contains(id)
    }

    /// Removes a configuration node. Removing a group recursively removes
    /// everything below it.
    pub fn remove(&mut self, id: ConfigNodeId) -> Result<(), ConfigTreeError> {
        let node = self
            .nodes
            .get(id)
            .ok_or(ConfigTreeError::UnknownNode(id))?;
        let parent = node.parent;
        let children = node.children.clone();

        for child in children {
            self.remove(child)?;
        }

        match parent {
            Some(parent_id) => {
                if let Some(parent) = self.nodes.get_mut(parent_id) {
                    parent.children.retain(|child| *child != id);
                }
            }
            None => self.roots.retain(|root| *root != id),
        }

        self.nodes
            .remove(id)
            .map(|_| ())
            .ok_or(ConfigTreeError::UnknownNode(id))
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// All mutable data needed to resolve the initial object tree.
pub struct ObjectModel {
    accounts: GenerationalArena<Account, AccountId>,
    configs: ConfigTree,
    servers: GenerationalArena<Server, ServerId>,
    modules: &'static [ModuleDefinition],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectModelError {
    DuplicateModule(ModuleId),
    DuplicateSetting { module: ModuleId, setting: SettingId },
}

impl Default for ObjectModel {
    fn default() -> Self {
        Self::new()
    }
}

impl ObjectModel {
    pub fn new() -> Self {
        Self::with_modules(modules::MODULES)
            .expect("the compiled-in module catalog must have unique identities")
    }

    /// Builds a model against a compile-time module catalog.
    ///
    /// Setting IDs must be unique among siblings, but may be reused in
    /// different branches because the complete path contains every ancestor.
    /// This validation prevents two children of the same object from sharing
    /// one path identity.
    pub fn with_modules(
        modules: &'static [ModuleDefinition],
    ) -> Result<Self, ObjectModelError> {
        let mut module_ids = HashSet::with_capacity(modules.len());

        for module in modules {
            if !module_ids.insert(module.id) {
                return Err(ObjectModelError::DuplicateModule(module.id));
            }
            validate_setting_ids(module.id, module.settings)?;
        }

        Ok(Self {
            accounts: GenerationalArena::new(),
            configs: ConfigTree::new(),
            servers: GenerationalArena::new(),
            modules,
        })
    }

    pub fn modules(&self) -> &'static [ModuleDefinition] {
        self.modules
    }

    pub fn add_account(&mut self, account: Account) -> AccountId {
        self.accounts.insert(account)
    }

    pub fn account(&self, id: AccountId) -> Option<&Account> {
        self.accounts.get(id)
    }

    pub fn remove_account(&mut self, id: AccountId) -> Option<Account> {
        self.accounts.remove(id)
    }

    pub fn accounts(&self) -> impl Iterator<Item = (AccountId, &Account)> {
        self.accounts.iter()
    }

    pub fn add_server(&mut self, server: Server) -> ServerId {
        self.servers.insert(server)
    }

    pub fn server(&self, id: ServerId) -> Option<&Server> {
        self.servers.get(id)
    }

    pub fn remove_server(&mut self, id: ServerId) -> Option<Server> {
        self.servers.remove(id)
    }

    pub fn servers(&self) -> impl Iterator<Item = (ServerId, &Server)> {
        self.servers.iter()
    }

    pub fn configs(&self) -> &ConfigTree {
        &self.configs
    }

    pub fn configs_mut(&mut self) -> &mut ConfigTree {
        &mut self.configs
    }
}

fn validate_setting_ids(
    module: ModuleId,
    settings: &'static [SettingDefinition],
) -> Result<(), ObjectModelError> {
    let mut ids = HashSet::with_capacity(settings.len());

    for setting in settings {
        if !ids.insert(setting.id) {
            return Err(ObjectModelError::DuplicateSetting {
                module,
                setting: setting.id,
            });
        }
        validate_setting_ids(module, setting.children)?;
    }

    Ok(())
}
