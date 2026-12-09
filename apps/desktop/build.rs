fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=packaging/windows/BiliMusic.rc");
        println!("cargo:rerun-if-changed=packaging/windows/BiliMusic.ico");
        std::env::set_current_dir("packaging/windows")
            .expect("could not open the BiliMusic Windows resource directory");
        embed_resource::compile_for("BiliMusic.rc", ["bilimusic-desktop"], embed_resource::NONE)
            .manifest_required()
            .expect("could not embed the BiliMusic Windows icon");
    }
}
