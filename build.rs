fn main() {
    // Embed icon resource when building with windres/rc if present; fail gracefully only if tool absent.
    println!("cargo:rerun-if-changed=design-reference/icons/icon.ico");
}
