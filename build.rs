//! Rebuild when the compiled-in schematic artwork changes.
fn main() {
    println!("cargo:rerun-if-changed=assets/schematics");
    println!("cargo:rerun-if-changed=assets/components");
}
