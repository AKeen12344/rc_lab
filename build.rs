//! Rebuild when the compiled-in drawings change.
fn main() {
    println!("cargo:rerun-if-changed=assets/schematics");
}
