//! Path-based navigation state for the object tree.
//!
//! Navigation stores paths, never row indices or borrowed object references.

use std::collections::HashSet;

use super::objects::{
    ObjectModel, ObjectPath, ObjectResolver, PathSegment, ResolveError, RootObject,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleRow {
    pub path: ObjectPath,
    pub depth: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationError {
    Resolve(ResolveError),
    RootIsNotSelectable,
}

impl From<ResolveError> for NavigationError {
    fn from(value: ResolveError) -> Self {
        Self::Resolve(value)
    }
}

#[derive(Debug, Clone)]
pub struct NavigationState {
    selected_path: ObjectPath,
    viewport_root: ObjectPath,
    expanded: HashSet<ObjectPath>,
    scroll_offset: usize,
}

impl Default for NavigationState {
    fn default() -> Self {
        Self {
            selected_path: ObjectPath::root().child(PathSegment::Root(RootObject::AltManager)),
            viewport_root: ObjectPath::root(),
            expanded: HashSet::new(),
            scroll_offset: 0,
        }
    }
}

impl NavigationState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn selected_path(&self) -> &ObjectPath {
        &self.selected_path
    }

    pub fn viewport_root(&self) -> &ObjectPath {
        &self.viewport_root
    }

    pub fn scroll_offset(&self) -> usize {
        self.scroll_offset
    }

    pub fn set_scroll_offset(&mut self, offset: usize) {
        self.scroll_offset = offset;
    }

    /// Select a valid object. If it is outside the focused viewport, return to
    /// the application root before expanding its ancestors.
    pub fn select(
        &mut self,
        model: &ObjectModel,
        path: ObjectPath,
    ) -> Result<(), NavigationError> {
        if path.is_root() {
            return Err(NavigationError::RootIsNotSelectable);
        }
        ObjectResolver.resolve(model, &path)?;

        if !path.is_at_or_below(&self.viewport_root) {
            self.viewport_root = ObjectPath::root();
        }

        self.selected_path = path;
        self.expand_selected_ancestors(model)?;
        Ok(())
    }

    /// Move to the previous or next visible row. The delta is normally -1 or
    /// 1, but larger universal arguments are supported as well.
    pub fn move_vertical(
        &mut self,
        model: &ObjectModel,
        delta: isize,
    ) -> Result<bool, NavigationError> {
        let rows = self.visible_rows(model)?;
        if rows.is_empty() {
            return Ok(false);
        }

        let current = rows
            .iter()
            .position(|row| row.path == self.selected_path)
            .unwrap_or(0) as isize;
        let last = rows.len().saturating_sub(1) as isize;
        let next = current.saturating_add(delta).clamp(0, last) as usize;

        self.selected_path = rows[next].path.clone();
        Ok(true)
    }

    /// Select the parent object, unless the current selection is already at
    /// the viewport boundary.
    pub fn move_parent(&mut self, model: &ObjectModel) -> Result<bool, NavigationError> {
        let Some(parent) = ObjectResolver.parent(model, &self.selected_path)? else {
            return Ok(false);
        };

        if parent.is_root() || !parent.is_at_or_below(&self.viewport_root) {
            return Ok(false);
        }

        self.selected_path = parent;
        Ok(true)
    }

    /// Expand the selected object and move to its first child.
    pub fn enter_selected(&mut self, model: &ObjectModel) -> Result<bool, NavigationError> {
        let children = ObjectResolver.children(model, &self.selected_path)?;
        let Some(first) = children.first() else {
            return Ok(false);
        };

        self.expanded.insert(self.selected_path.clone());
        self.selected_path = first.clone();
        Ok(true)
    }

    /// Toggle expansion of the selected object. Returns false for a leaf.
    pub fn toggle_expanded(&mut self, model: &ObjectModel) -> Result<bool, NavigationError> {
        if ObjectResolver.children(model, &self.selected_path)?.is_empty() {
            return Ok(false);
        }

        if !self.expanded.remove(&self.selected_path) {
            self.expanded.insert(self.selected_path.clone());
        }

        Ok(true)
    }

    /// Zoom to the selected path, or one level out when already zoomed to it.
    /// Selection is never changed by zooming.
    pub fn toggle_zoom(&mut self) {
        if self.selected_path == self.viewport_root {
            self.viewport_root = self
                .viewport_root
                .parent()
                .unwrap_or_else(ObjectPath::root);
        } else {
            self.viewport_root = self.selected_path.clone();
        }
        self.scroll_offset = 0;
    }

    /// Restore the full application tree without changing the selection.
    pub fn zoom_to_root(&mut self) {
        self.viewport_root = ObjectPath::root();
        self.scroll_offset = 0;
    }

    /// Reconcile navigation after dynamic objects are added or removed.
    ///
    /// If the selected object disappears, selection walks toward the nearest
    /// surviving ancestor. Stale expanded paths are discarded.
    pub fn reconcile(&mut self, model: &ObjectModel) {
        while ObjectResolver.resolve(model, &self.selected_path).is_err() {
            let Some(parent) = self.selected_path.parent() else {
                self.selected_path = ObjectPath::root();
                break;
            };
            self.selected_path = parent;
        }

        while ObjectResolver.resolve(model, &self.viewport_root).is_err() {
            self.viewport_root = self
                .viewport_root
                .parent()
                .unwrap_or_else(ObjectPath::root);
        }

        if !self.selected_path.is_at_or_below(&self.viewport_root) {
            self.viewport_root = ObjectPath::root();
        }

        self.expanded.retain(|path| {
            ObjectResolver
                .children(model, path)
                .is_ok_and(|children| !children.is_empty())
        });

        let _ = self.expand_selected_ancestors(model);
    }

    /// Build the visible tree projection. The viewport root itself is shown
    /// when zoomed; at the application root only its direct children are rows.
    pub fn visible_rows(
        &self,
        model: &ObjectModel,
    ) -> Result<Vec<VisibleRow>, NavigationError> {
        let mut rows = Vec::new();

        if self.viewport_root.is_root() {
            for child in ObjectResolver.children(model, &self.viewport_root)? {
                self.append_visible(model, child, 0, false, &mut rows)?;
            }
        } else {
            self.append_visible(
                model,
                self.viewport_root.clone(),
                0,
                true,
                &mut rows,
            )?;
        }

        Ok(rows)
    }

    fn append_visible(
        &self,
        model: &ObjectModel,
        path: ObjectPath,
        depth: usize,
        force_expand: bool,
        rows: &mut Vec<VisibleRow>,
    ) -> Result<(), NavigationError> {
        rows.push(VisibleRow {
            path: path.clone(),
            depth,
        });

        if force_expand || self.expanded.contains(&path) {
            for child in ObjectResolver.children(model, &path)? {
                self.append_visible(model, child, depth + 1, false, rows)?;
            }
        }

        Ok(())
    }

    fn expand_selected_ancestors(
        &mut self,
        model: &ObjectModel,
    ) -> Result<(), NavigationError> {
        if !self.selected_path.is_at_or_below(&self.viewport_root) {
            return Ok(());
        }

        let start = self.viewport_root.len().max(1);
        for depth in start..self.selected_path.len() {
            let ancestor = self
                .selected_path
                .prefix(depth)
                .expect("depth is bounded by selected path length");

            if !ObjectResolver.children(model, &ancestor)?.is_empty() {
                self.expanded.insert(ancestor);
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hck::objects::{Account, ObjectKind, PathSegment, RootObject};

    #[test]
    fn zoom_changes_viewport_but_preserves_selection() {
        let model = ObjectModel::new();
        let selected = ObjectPath::from_segments(vec![PathSegment::Root(RootObject::Modules)]);
        let mut navigation = NavigationState::new();

        navigation.select(&model, selected.clone()).unwrap();
        navigation.toggle_zoom();

        assert_eq!(navigation.selected_path(), &selected);
        assert_eq!(navigation.viewport_root(), &selected);

        navigation.toggle_zoom();
        assert_eq!(navigation.selected_path(), &selected);
        assert!(navigation.viewport_root().is_root());
    }

    #[test]
    fn deleted_selection_falls_back_to_parent() {
        let mut model = ObjectModel::new();
        let account = model.add_account(Account::new("Test", "test-user"));
        let path = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::AltManager),
            PathSegment::Account(account),
        ]);
        let parent = path.parent().unwrap();
        let mut navigation = NavigationState::new();

        navigation.select(&model, path).unwrap();
        model.remove_account(account).unwrap();
        navigation.reconcile(&model);

        assert_eq!(navigation.selected_path(), &parent);
    }

    #[test]
    fn selecting_nested_path_expands_its_ancestors() {
        let mut model = ObjectModel::new();
        let group = model.configs_mut().insert_group(None, "Server").unwrap();
        let config = model
            .configs_mut()
            .insert_config(Some(group), "Survival")
            .unwrap();
        let path = ObjectPath::from_segments(vec![
            PathSegment::Root(RootObject::Configs),
            PathSegment::ConfigNode(group),
            PathSegment::ConfigNode(config),
        ]);
        let mut navigation = NavigationState::new();

        navigation.select(&model, path.clone()).unwrap();
        let rows = navigation.visible_rows(&model).unwrap();

        assert!(rows.iter().any(|row| row.path == path));
        assert!(rows.iter().any(|row| {
            ObjectResolver.view(&model, &row.path).unwrap().kind == ObjectKind::ConfigGroup
        }));
    }
}
