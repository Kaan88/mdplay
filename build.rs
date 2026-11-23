use embed_manifest::{embed_manifest, new_manifest};
fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        embed_manifest(new_manifest("Tunebox")).expect("manifest");
    }
    let cfg = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", cfg).expect("slint");
    println!("cargo:rerun-if-changed=build.rs");
}
