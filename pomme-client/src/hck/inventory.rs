//! Item lookup and predefined special stacks for Hck inventory commands.

use pomme_item::components::BlockItemStateProperties;
use pomme_item::{ItemStack, ItemStackData};
use pomme_registry::builtin::ItemKind;

#[derive(Clone, Copy)]
struct SpecialItemDefinition {
    name: &'static str,
    item: ItemKind,
    property: &'static str,
    value: &'static str,
}

// These are the existing operator-tab presets represented as typed stacks.
// Add further factories here for command-block data, custom enchantments, etc.
const SPECIAL_ITEMS: &[SpecialItemDefinition] = &[
    SpecialItemDefinition { name: "test_block_start", item: ItemKind::TestBlock, property: "mode", value: "start" },
    SpecialItemDefinition { name: "test_block_log", item: ItemKind::TestBlock, property: "mode", value: "log" },
    SpecialItemDefinition { name: "test_block_fail", item: ItemKind::TestBlock, property: "mode", value: "fail" },
    SpecialItemDefinition { name: "test_block_accept", item: ItemKind::TestBlock, property: "mode", value: "accept" },
    SpecialItemDefinition { name: "light_15", item: ItemKind::Light, property: "level", value: "15" },
    SpecialItemDefinition { name: "light_14", item: ItemKind::Light, property: "level", value: "14" },
    SpecialItemDefinition { name: "light_13", item: ItemKind::Light, property: "level", value: "13" },
    SpecialItemDefinition { name: "light_12", item: ItemKind::Light, property: "level", value: "12" },
    SpecialItemDefinition { name: "light_11", item: ItemKind::Light, property: "level", value: "11" },
    SpecialItemDefinition { name: "light_10", item: ItemKind::Light, property: "level", value: "10" },
    SpecialItemDefinition { name: "light_9", item: ItemKind::Light, property: "level", value: "9" },
    SpecialItemDefinition { name: "light_8", item: ItemKind::Light, property: "level", value: "8" },
    SpecialItemDefinition { name: "light_7", item: ItemKind::Light, property: "level", value: "7" },
    SpecialItemDefinition { name: "light_6", item: ItemKind::Light, property: "level", value: "6" },
    SpecialItemDefinition { name: "light_5", item: ItemKind::Light, property: "level", value: "5" },
    SpecialItemDefinition { name: "light_4", item: ItemKind::Light, property: "level", value: "4" },
    SpecialItemDefinition { name: "light_3", item: ItemKind::Light, property: "level", value: "3" },
    SpecialItemDefinition { name: "light_2", item: ItemKind::Light, property: "level", value: "2" },
    SpecialItemDefinition { name: "light_1", item: ItemKind::Light, property: "level", value: "1" },
    SpecialItemDefinition { name: "light_0", item: ItemKind::Light, property: "level", value: "0" },
];

fn normalize_query(query: &str) -> String {
    query.trim().to_ascii_lowercase()
}

pub(super) fn item_suggestions(query: &str) -> Vec<String> {
    let needle = normalize_query(query);
    if needle.is_empty() {
        return Vec::new();
    }

    ItemKind::ALL
        .iter()
        .copied()
        .filter_map(|item| {
            let name = crate::player::inventory::item_resource_name(item);
            name.to_ascii_lowercase().contains(&needle).then_some(name)
        })
        .collect()
}

pub(super) fn special_item_suggestions(query: &str) -> Vec<String> {
    let needle = normalize_query(query);
    if needle.is_empty() {
        return Vec::new();
    }

    SPECIAL_ITEMS
        .iter()
        .filter(|item| item.name.to_ascii_lowercase().contains(&needle))
        .map(|item| item.name.to_owned())
        .collect()
}

pub(super) fn item_stack(name: &str) -> Option<ItemStack> {
    name.parse::<ItemKind>().ok().map(|item| ItemStack::new(item, 1))
}

pub(super) fn special_item_stack(name: &str) -> Option<ItemStack> {
    let definition = SPECIAL_ITEMS.iter().find(|item| item.name == name)?;
    let data = ItemStackData::new(definition.item, 1).with(&BlockItemStateProperties {
        properties: vec![(
            definition.property.to_owned(),
            definition.value.to_owned(),
        )],
    });
    Some(ItemStack::from(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_search_matches_by_substring_in_registry_order() {
        assert_eq!(item_suggestions("barri"), vec!["barrier".to_owned()]);
    }

    #[test]
    fn special_items_build_their_block_state_components() {
        let stack = special_item_stack("test_block_start").unwrap();
        assert_eq!(stack.kind(), ItemKind::TestBlock);
        let state = stack.component::<BlockItemStateProperties>().unwrap();
        assert_eq!(
            state.properties,
            vec![("mode".to_owned(), "start".to_owned())],
        );
    }
}
