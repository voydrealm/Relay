fn main() {
    println!("cargo:rerun-if-changed=dist-work");
    tauri_build::build()
}
