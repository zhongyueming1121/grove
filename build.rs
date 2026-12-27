fn main() {
    #[cfg(windows)]
    {
        // GPUI supplies the PerMonitorV2 manifest. Add Grove's icon and version.
        for path in ["grove.rc", "assets/Grove.ico"] {
            println!("cargo:rerun-if-changed={path}");
        }
        // The EXE in Explorer, the MSI and About must report the same Cargo version.
        let version = env!("CARGO_PKG_VERSION");
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        std::fs::write(
            out.join("grove-version.h"),
            format!(
                "#define GROVE_VERSION \"{version}\"\n#define GROVE_FILE_VERSION {},{},{},0\n",
                env!("CARGO_PKG_VERSION_MAJOR"),
                env!("CARGO_PKG_VERSION_MINOR"),
                env!("CARGO_PKG_VERSION_PATCH")
            ),
        )
        .expect("write version resource header");
        embed_resource::compile_for("grove.rc", ["grove"], embed_resource::NONE)
            .manifest_required()
            .expect("Windows SDK resource compiler required");
    }
}
