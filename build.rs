fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/rsfv.rc");
        println!("cargo:rerun-if-changed=assets/icon.ico");
        embed_resource::compile("assets/rsfv.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
