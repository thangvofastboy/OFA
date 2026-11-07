use crate::backdrop::{decode, presets};

/// Every shipped picture installs, decodes as a backdrop does, and a second
/// install leaves the same file.
#[test]
fn every_preset_installs_and_decodes() {
    let folder = tempfile::tempdir().unwrap();
    for preset in presets::PRESETS {
        let path = presets::install(preset, folder.path()).unwrap();
        assert!(path.ends_with(preset.file));
        decode(&path).unwrap();
        let again = presets::install(preset, folder.path()).unwrap();
        assert_eq!(again, path);
        assert!(!preset.thumbnail.is_empty());
    }
}

#[test]
fn preset_files_and_labels_are_distinct() {
    let files: std::collections::HashSet<_> = presets::PRESETS.iter().map(|p| p.file).collect();
    let labels: std::collections::HashSet<_> = presets::PRESETS.iter().map(|p| p.label).collect();
    assert_eq!(files.len(), presets::PRESETS.len());
    assert_eq!(labels.len(), presets::PRESETS.len());
}
