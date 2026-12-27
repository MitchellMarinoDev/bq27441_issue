fn main() {
    // Supplies the Espressif bootloader's linker script and keeps it last.
    println!("cargo:rustc-link-arg=-Tlinkall.x");
}
