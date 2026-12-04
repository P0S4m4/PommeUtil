//! Resolves typed paths against the current object model.

use crate::hck::modules::{
    ModuleCategory, ModuleDefinition, ModuleId, SettingDefinition, SettingId,
};

use super::id::{AccountId, ConfigNodeId, ServerId};
use super::model::{Account, ConfigNode, ConfigNodeKind, ObjectModel, Server};
use super::path::{ObjectPath, PathSegment, RootObject};
use super::view::{ObjectKind, ObjectView};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolveError {
    InvalidChild {
        parent: ObjectKind,
        segment: PathSegment,
    },
    UnknownModule(ModuleId),
    UnknownSetting {
        module: ModuleId,
        setting: SettingId,
    },
    UnknownAccount(AccountId),
    UnknownConfigNode(ConfigNodeId),
    UnknownServer(ServerId),
}

/// A resolved object is a borrowed view into the current model or a static
/// module definition. It is never stored in navigation state; store paths and
/// resolve them when needed instead.
#[derive(Clone, Copy)]
pub enum ResolvedObject<'a> {
    Root,
    RootObject(RootObject),
    ModuleCategory(ModuleCategory),
    Module(&'static ModuleDefinition),
    Setting {
        module: ModuleId,
        definition: &'static SettingDefinition,
    },
    Account(&'a Account),
    ConfigGroup {
        id: ConfigNodeId,
        node: &'a ConfigNode,
    },
    Config(&'a ConfigNode),
    Server(&'a Server),
}

impl ResolvedObject<'_> {
    pub fn kind(&self) -> ObjectKind {
        match self {
            Self::Root => ObjectKind::Root,
            Self::RootObject(RootObject::AltManager) => ObjectKind::Manager,
            Self::RootObject(RootObject::Configs | RootObject::Modules | RootObject::Servers) => {
                ObjectKind::Collection
            }
            Self::RootObject(RootObject::Proxy) => ObjectKind::Proxy,
            Self::ModuleCategory(_) => ObjectKind::ModuleCategory,
            Self::Module(_) => ObjectKind::Module,
            Self::Setting { definition, .. } if definition.value_kind.is_none() => {
                ObjectKind::SettingGroup
            }
            Self::Setting { .. } => ObjectKind::Setting,
            Self::Account(_) => ObjectKind::Account,
            Self::ConfigGroup { .. } => ObjectKind::ConfigGroup,
            Self::Config(_) => ObjectKind::Config,
            Self::Server(_) => ObjectKind::Server,
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ObjectResolver;

impl ObjectResolver {
    /// Resolve the empty path to the Hck root, or walk each typed segment.
    pub fn resolve<'a>(
        &self,
        model: &'a ObjectModel,
        path: &ObjectPath,
    ) -> Result<ResolvedObject<'a>, ResolveError> {
        let mut current = ResolvedObject::Root;

        for segment in path.segments() {
            current = self.resolve_child(model, current, *segment)?;
        }

        Ok(current)
    }

    /// Return the direct children as stable typed paths.
    pub fn children(
        &self,
        model: &ObjectModel,
        path: &ObjectPath,
    ) -> Result<Vec<ObjectPath>, ResolveError> {
        let object = self.resolve(model, path)?;
        Ok(self
            .child_segments(model, object)
            .into_iter()
            .map(|segment| path.child(segment))
            .collect())
    }

    /// Produce presentation metadata for a path.
    pub fn view<'a>(
        &self,
        model: &'a ObjectModel,
        path: &ObjectPath,
    ) -> Result<ObjectView<'a>, ResolveError> {
        let object = self.resolve(model, path)?;
        let has_children = !self.child_segments(model, object).is_empty();

        let view = match object {
            ResolvedObject::Root => ObjectView::new(
                ObjectKind::Root,
                "Pomme",
                "PommeUtil object environment.",
                None,
                has_children,
            ),
            ResolvedObject::RootObject(root) => ObjectView::new(
                object_kind_for_root(root),
                root.name(),
                root.description(),
                None,
                has_children,
            ),
            ResolvedObject::ModuleCategory(category) => ObjectView::new(
                ObjectKind::ModuleCategory,
                category.name(),
                "Browse modules in this category.",
                None,
                has_children,
            ),
            ResolvedObject::Module(module) => ObjectView::new(
                ObjectKind::Module,
                module.name,
                module.description,
                None,
                has_children,
            ),
            ResolvedObject::Setting { definition, .. } => ObjectView::new(
                if definition.value_kind.is_none() {
                    ObjectKind::SettingGroup
                } else {
                    ObjectKind::Setting
                },
                definition.name,
                definition.description,
                definition.value_kind,
                has_children,
            ),
            ResolvedObject::Account(account) => ObjectView::new(
                ObjectKind::Account,
                account.name(),
                account.username(),
                None,
                has_children,
            ),
            ResolvedObject::ConfigGroup { node, .. } => ObjectView::new(
                ObjectKind::ConfigGroup,
                node.name(),
                "Configuration group.",
                None,
                has_children,
            ),
            ResolvedObject::Config(node) => ObjectView::new(
                ObjectKind::Config,
                node.name(),
                "Saved configuration.",
                None,
                has_children,
            ),
            ResolvedObject::Server(server) => ObjectView::new(
                ObjectKind::Server,
                server.name(),
                server.address(),
                None,
                has_children,
            ),
        };

        Ok(view)
    }

    /// Return the validated parent path. The root has no parent.
    pub fn parent(
        &self,
        model: &ObjectModel,
        path: &ObjectPath,
    ) -> Result<Option<ObjectPath>, ResolveError> {
        self.resolve(model, path)?;
        let Some(parent) = path.parent() else {
            return Ok(None);
        };
        self.resolve(model, &parent)?;
        Ok(Some(parent))
    }

    fn resolve_child<'a>(
        &self,
        model: &'a ObjectModel,
        parent: ResolvedObject<'a>,
        segment: PathSegment,
    ) -> Result<ResolvedObject<'a>, ResolveError> {
        match (parent, segment) {
            (ResolvedObject::Root, PathSegment::Root(root)) => {
                Ok(ResolvedObject::RootObject(root))
            }

            (
                ResolvedObject::RootObject(RootObject::Modules),
                PathSegment::ModuleCategory(category),
            ) => Ok(ResolvedObject::ModuleCategory(category)),

            (ResolvedObject::ModuleCategory(category), PathSegment::Module(module_id)) => {
                let module = model
                    .modules()
                    .iter()
                    .find(|module| module.id == module_id)
                    .ok_or(ResolveError::UnknownModule(module_id))?;

                if module.category != category {
                    return Err(ResolveError::InvalidChild {
                        parent: ObjectKind::ModuleCategory,
                        segment,
                    });
                }

                Ok(ResolvedObject::Module(module))
            }

            (ResolvedObject::Module(module), PathSegment::Setting(setting_id)) => {
                let definition = find_setting(module.settings, setting_id).ok_or(
                    ResolveError::UnknownSetting {
                        module: module.id,
                        setting: setting_id,
                    },
                )?;

                Ok(ResolvedObject::Setting {
                    module: module.id,
                    definition,
                })
            }

            (
                ResolvedObject::Setting { module, definition: parent },
                PathSegment::Setting(setting_id),
            ) => {
                let definition = find_setting(parent.children, setting_id).ok_or(
                    ResolveError::UnknownSetting {
                        module,
                        setting: setting_id,
                    },
                )?;

                Ok(ResolvedObject::Setting { module, definition })
            }

            (ResolvedObject::RootObject(RootObject::AltManager), PathSegment::Account(id)) => {
                model
                    .account(id)
                    .map(ResolvedObject::Account)
                    .ok_or(ResolveError::UnknownAccount(id))
            }

            (ResolvedObject::RootObject(RootObject::Servers), PathSegment::Server(id)) => model
                .server(id)
                .map(ResolvedObject::Server)
                .ok_or(ResolveError::UnknownServer(id)),

            (ResolvedObject::RootObject(RootObject::Configs), PathSegment::ConfigNode(id)) => {
                let node = model
                    .configs()
                    .get(id)
                    .ok_or(ResolveError::UnknownConfigNode(id))?;

                if node.parent().is_some() {
                    return Err(ResolveError::InvalidChild {
                        parent: ObjectKind::Collection,
                        segment,
                    });
                }

                Ok(resolve_config_node(id, node))
            }

            (ResolvedObject::ConfigGroup { id: parent_id, .. }, PathSegment::ConfigNode(id)) => {
                let node = model
                    .configs()
                    .get(id)
                    .ok_or(ResolveError::UnknownConfigNode(id))?;

                if node.parent() != Some(parent_id) {
                    return Err(ResolveError::InvalidChild {
                        parent: ObjectKind::ConfigGroup,
                        segment,
                    });
                }

                Ok(resolve_config_node(id, node))
            }

            (parent, segment) => Err(ResolveError::InvalidChild {
                parent: parent.kind(),
                segment,
            }),
        }
    }

    fn child_segments(
        &self,
        model: &ObjectModel,
        object: ResolvedObject<'_>,
    ) -> Vec<PathSegment> {
        match object {
            ResolvedObject::Root => RootObject::ALL
                .into_iter()
                .map(PathSegment::Root)
                .collect(),

            ResolvedObject::RootObject(RootObject::AltManager) => model
                .accounts()
                .map(|(id, _)| PathSegment::Account(id))
                .collect(),

            ResolvedObject::RootObject(RootObject::Configs) => model
                .configs()
                .roots()
                .iter()
                .copied()
                .map(PathSegment::ConfigNode)
                .collect(),

            ResolvedObject::RootObject(RootObject::Modules) => ModuleCategory::ALL
                .into_iter()
                .map(PathSegment::ModuleCategory)
                .collect(),

            ResolvedObject::RootObject(RootObject::Servers) => model
                .servers()
                .map(|(id, _)| PathSegment::Server(id))
                .collect(),

            ResolvedObject::RootObject(RootObject::Proxy)
            | ResolvedObject::Account(_)
            | ResolvedObject::Config(_)
            | ResolvedObject::Server(_) => Vec::new(),

            ResolvedObject::ModuleCategory(category) => model
                .modules()
                .iter()
                .filter(|module| module.category == category)
                .map(|module| PathSegment::Module(module.id))
                .collect(),

            ResolvedObject::Module(module) => module
                .settings
                .iter()
                .map(|setting| PathSegment::Setting(setting.id))
                .collect(),

            ResolvedObject::Setting { definition, .. } => definition
                .children
                .iter()
                .map(|setting| PathSegment::Setting(setting.id))
                .collect(),

            ResolvedObject::ConfigGroup { node, .. } => node
                .children()
                .iter()
                .copied()
                .map(PathSegment::ConfigNode)
                .collect(),
        }
    }
}

fn object_kind_for_root(root: RootObject) -> ObjectKind {
    match root {
        RootObject::AltManager => ObjectKind::Manager,
        RootObject::Configs | RootObject::Modules | RootObject::Servers => ObjectKind::Collection,
        RootObject::Proxy => ObjectKind::Proxy,
    }
}

fn resolve_config_node<'a>(id: ConfigNodeId, node: &'a ConfigNode) -> ResolvedObject<'a> {
    match node.kind() {
        ConfigNodeKind::Group => ResolvedObject::ConfigGroup { id, node },
        ConfigNodeKind::Config => ResolvedObject::Config(node),
    }
}

fn find_setting(
    settings: &'static [SettingDefinition],
    id: SettingId,
) -> Option<&'static SettingDefinition> {
    settings.iter().find(|setting| setting.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hck::modules::{ModuleDefinition, SettingDefinition, SettingValueKind};
    use crate::hck::objects::model::{Account, ConfigTreeError, ObjectModelError};

    static LEAF_SETTINGS: &[SettingDefinition] = &[SettingDefinition::value(
        SettingId::new(1),
        "Reach",
        "Maximum reach distance.",
        SettingValueKind::Number,
    )];
    static NESTED_SETTINGS: &[SettingDefinition] = &[SettingDefinition::group(
        SettingId::new(1),
        "Combat",
        "Combat-related settings.",
        LEAF_SETTINGS,
    )];
    static TEST_MODULES: &[ModuleDefinition] = &[ModuleDefinition::new(
        ModuleId::FullBright,
        ModuleCategory::Render,
        "FullBright",
        "Test module.",
        NESTED_SETTINGS,
    )];

    #[test]
    fn root_has_the_declared_top_level_objects_in_order() {
        let model = ObjectModel::new();
        let children = ObjectResolver.children(&model, &ObjectPath::root()).unwrap();
        let roots = children
            .iter()
            .map(ObjectPath::last)
            .collect::<Vec<_>>();

        assert_eq!(
            roots,
            RootObject::ALL
                .into_iter()
                .map(PathSegment::Root)
                .map(Some)
                .collect::<Vec<_>>(),
        );
    }


    #[test]
    fn resolver_rejects_a_valid_id_under_the_wrong_parent() {
        let model = ObjectModel::new();
        let wrong_category = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::Modules),
            PathSegment::ModuleCategory(ModuleCategory::Combat),
            PathSegment::Module(ModuleId::FullBright),
        ]);

        assert!(matches!(
            ObjectResolver.resolve(&model, &wrong_category),
            Err(ResolveError::InvalidChild {
                parent: ObjectKind::ModuleCategory,
                segment: PathSegment::Module(ModuleId::FullBright),
            })
        ));
    }

    #[test]
    fn nested_setting_paths_resolve_at_arbitrary_depth() {
        let model = ObjectModel::with_modules(TEST_MODULES).unwrap();
        let path = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::Modules),
            PathSegment::ModuleCategory(ModuleCategory::Render),
            PathSegment::Module(ModuleId::FullBright),
            PathSegment::Setting(SettingId::new(1)),
            PathSegment::Setting(SettingId::new(1)),
        ]);

        let view = ObjectResolver.view(&model, &path).unwrap();
        assert_eq!(view.label, "Reach");
        assert_eq!(view.kind, ObjectKind::Setting);
        assert_eq!(view.value_kind, Some(SettingValueKind::Number));
    }

    #[test]
    fn nested_config_groups_resolve_and_remove_as_a_subtree() {
        let mut model = ObjectModel::new();
        let first = model.configs_mut().insert_group(None, "ExampleServer").unwrap();
        let second = model
            .configs_mut()
            .insert_group(Some(first), "Survival")
            .unwrap();
        let config = model
            .configs_mut()
            .insert_config(Some(second), "Current")
            .unwrap();

        let path = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::Configs),
            PathSegment::ConfigNode(first),
            PathSegment::ConfigNode(second),
            PathSegment::ConfigNode(config),
        ]);

        assert_eq!(ObjectResolver.view(&model, &path).unwrap().label, "Current");
        model.configs_mut().remove(first).unwrap();
        assert!(matches!(
            ObjectResolver.resolve(&model, &path),
            Err(ResolveError::UnknownConfigNode(_))
        ));
        assert_eq!(model.configs().len(), 0);
    }

    #[test]
    fn stale_dynamic_paths_do_not_resolve_after_slot_reuse() {
        let mut model = ObjectModel::new();
        let old_id = model.add_account(Account::new("Old", "old-user"));
        let old_path = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::AltManager),
            PathSegment::Account(old_id),
        ]);

        model.remove_account(old_id).unwrap();
        let new_id = model.add_account(Account::new("New", "new-user"));

        assert_eq!(old_id.slot(), new_id.slot());
        assert_ne!(old_id.generation(), new_id.generation());
        assert!(matches!(
            ObjectResolver.resolve(&model, &old_path),
            Err(ResolveError::UnknownAccount(id)) if id == old_id
        ));
    }

    #[test]
    fn duplicate_setting_ids_are_rejected_only_within_the_same_parent() {
        static DUPLICATE_SIBLINGS: &[SettingDefinition] = &[
            SettingDefinition::value(
                SettingId::new(7),
                "First",
                "First setting.",
                SettingValueKind::Bool,
            ),
            SettingDefinition::value(
                SettingId::new(7),
                "Second",
                "Second setting.",
                SettingValueKind::Bool,
            ),
        ];
        static DUPLICATE_MODULES: &[ModuleDefinition] = &[ModuleDefinition::new(
            ModuleId::FullBright,
            ModuleCategory::Render,
            "FullBright",
            "Test module.",
            DUPLICATE_SIBLINGS,
        )];

        assert!(matches!(
            ObjectModel::with_modules(DUPLICATE_MODULES),
            Err(ObjectModelError::DuplicateSetting {
                module: ModuleId::FullBright,
                setting,
            }) if setting == SettingId::new(7)
        ));

        // The nested setting test above deliberately reuses ID 1 in two
        // different branches of the path. Parent scope makes that unambiguous.
        assert!(ObjectModel::with_modules(TEST_MODULES).is_ok());
    }

    #[test]
    fn configs_cannot_be_used_as_parent_groups() {
        let mut model = ObjectModel::new();
        let config = model.configs_mut().insert_config(None, "Default").unwrap();
        assert_eq!(
            model.configs_mut().insert_group(Some(config), "Nested"),
            Err(ConfigTreeError::ParentIsConfig(config)),
        );
    }
}
