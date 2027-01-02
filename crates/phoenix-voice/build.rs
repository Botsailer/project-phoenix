fn main() {
    println!("cargo:rustc-check-cfg=cfg(bundled_ffmpeg)");
    println!("cargo:rerun-if-changed=../../packaging/ffmpeg.exe.gz");
    if std::path::Path::new("../../packaging/ffmpeg.exe.gz").is_file() {
        println!("cargo:rustc-cfg=bundled_ffmpeg");
    }
}
