//! Rebuild when the compiled-in drawings or the embedded font change.
fn main() {
    println!("cargo:rerun-if-changed=assets/schematics");
    println!("cargo:rerun-if-changed=assets/DejaVuSans.ttf");
}
