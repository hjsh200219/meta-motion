use std::{path::Path, process::Command};

pub fn cli() -> Command {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_meta-motion"));
    command
        .env("META_MOTION_ROOT", root)
        .env("META_PLUGIN_ROOT", root);
    command
}
