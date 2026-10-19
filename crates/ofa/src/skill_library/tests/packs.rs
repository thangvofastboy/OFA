use crate::skill_library::{ENTRIES, PACKS, Pack, Selection, Share};

#[test]
fn pack_ids_are_unique_and_parse_back() {
    let mut seen = std::collections::HashSet::new();
    for pack in PACKS {
        assert!(seen.insert(pack.id), "{} repeats", pack.id);
        assert_eq!(Pack::parse(pack.id).unwrap(), *pack);
        assert!(!pack.categories.is_empty());
    }
    assert!(matches!(
        Pack::parse("nope"),
        Err(crate::skill_library::Error::NoPack(_))
    ));
}

#[test]
fn a_pack_turns_on_and_off_its_categories_only() {
    let pack = Pack::parse("marketing").unwrap();
    let mut selection = Selection::default();
    selection.set_pack(pack, true);
    for category in pack.categories {
        assert_eq!(selection.share(*category), Share::All);
    }
    let outside = ENTRIES
        .iter()
        .find(|entry| !pack.categories.contains(&entry.category))
        .unwrap();
    assert!(!selection.is_on(outside.name));
    selection.set_pack(pack, false);
    assert!(
        pack.categories
            .iter()
            .all(|category| selection.share(*category) == Share::None)
    );
}
