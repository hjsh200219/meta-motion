#[path = "support/guidance.rs"]
mod guidance;
use std::{fs, path::Path};

#[test]
#[ignore = "requires the baseline Git objects"]
fn stored_guidance_changes_only_the_plugin_command() {
    let skill = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("skills/meta-motion");
    for (file, count) in guidance::FILES.into_iter().zip([3, 1, 1, 1]) {
        let original = String::from_utf8(guidance::baseline(file)).unwrap();
        let old = if file.contains("herk") {
            "python3 build_herk.py card "
        } else if file == "preview.html" {
            "python3 motion.py "
        } else {
            "python3 motion.py check"
        };
        assert_eq!(original.matches(old).count(), count, "{file}");
        assert_eq!(
            fs::read(skill.join(file)).unwrap(),
            guidance::update(file, &original).into_bytes(),
            "{file} changed beyond its displayed command"
        );
    }
    // This file was extracted from the Python KIT constant during the Rust port.
    // The same insertion-ordered object is present in the committed paper catalog.
    let paper: serde_json::Value =
        serde_json::from_slice(&guidance::baseline("data/anim_herk_paper.json")).unwrap();
    let old = meta_common::jev::python_json(&paper["kits"]["herk-edit-kit"]);
    assert_eq!(old.matches("python3 build_herk.py card ").count(), 1);
    assert_eq!(
        fs::read(skill.join("data/herk/kit.json")).unwrap(),
        guidance::update("data/herk/kit.json", &old).into_bytes(),
        "extracted KIT changed beyond its displayed command"
    );
}
