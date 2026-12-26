fn main() {
    println!("cargo:rerun-if-changed=src/vulkan.c");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os != "macos") {
        cc::Build::new().file("src/vulkan.c").cargo_metadata(false).compile("batch_stt_vulkan");
        println!("cargo:rustc-link-search=native={}", std::env::var("OUT_DIR").unwrap());
        // All of it, so that the linker finds these functions before those of the real loader.
        println!("cargo:rustc-link-lib=static:+whole-archive,-bundle=batch_stt_vulkan");
    }
}
