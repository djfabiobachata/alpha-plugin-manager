fn main() {
    // Rebuild when the license signing key provided by CI changes.
    println!("cargo:rerun-if-env-changed=ALPHA_LICENSE_SIGNING_KEY");
    tauri_build::build()
}
