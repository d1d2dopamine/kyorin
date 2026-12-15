use sunrise_client::items::{ItemStack, Items};

/// Find an interchangeable replacement in the backpack, not the hotbar.
pub(super) fn source(
    slots: &[Option<ItemStack>],
    previous: &ItemStack,
    items: &Items,
) -> Option<usize> {
    (9..36).find(|&slot| {
        let Some(stack) = slots.get(slot).and_then(Option::as_ref) else {
            return false;
        };
        if stack.is_empty() || stack.item != previous.item {
            return false;
        }
        if stack.same_item_same_components_with_prototype(previous, items) {
            return true;
        }

        // A fresh tool can replace a worn one. Ignore only its wear, not
        // enchantments, names or any other component.
        let info = items.get(&stack.item);
        if stack.max_damage(info) <= 0 || previous.max_damage(info) <= 0 {
            return false;
        }
        let mut candidate = stack.clone();
        candidate.apply_component_fields_from(previous.clone(), ["minecraft:damage"].into_iter());
        candidate.same_item_same_components_with_prototype(previous, items)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sunrise_core::nbt::Tag;

    #[test]
    fn refill_selects_the_same_potion_effect() {
        let mut backpack = vec![None; 36];
        let healing = ItemStack::new("minecraft:splash_potion", 1).with_potion("minecraft:healing");
        backpack[9] =
            Some(ItemStack::new("minecraft:splash_potion", 1).with_potion("minecraft:harming"));
        assert_eq!(source(&backpack, &healing, &Items::empty()), None);
        backpack[10] = Some(healing.clone());
        assert_eq!(source(&backpack, &healing, &Items::empty()), Some(10));
    }

    #[test]
    fn fresh_tool_matches_worn_tool_but_not_a_different_enchantment() {
        let mut fresh = ItemStack::new("minecraft:iron_pickaxe", 1);
        fresh
            .data_mut()
            .set_other("minecraft:max_damage", Some(Tag::Int(250)));
        fresh.enchant("minecraft:efficiency", 2);
        let mut worn = fresh.clone();
        worn.damage = 249;
        let mut different = fresh.clone();
        different.enchant("minecraft:efficiency", 3);
        let mut backpack = vec![None; 36];
        backpack[9] = Some(different);
        backpack[10] = Some(fresh);
        assert_eq!(source(&backpack, &worn, &Items::empty()), Some(10));
    }
}
