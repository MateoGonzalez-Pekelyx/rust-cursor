fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.rc");
    println!("cargo:rerun-if-changed=../../assets/rustcursor.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if let Err(e) = embed_resource::compile("../../assets/icon.rc", embed_resource::NONE).manifest_optional() {
            println!("cargo:warning=no se pudo incrustar el ícono: {e}");
        }
    }
}
