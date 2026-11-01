// Embeds the icon, manifest (administrator, per-monitor DPI) and version information.
// The .rc is written to OUT_DIR so it can carry the package version and absolute paths.

fn main() {
    let dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let path = |p: std::path::PathBuf| p.to_string_lossy().replace('\\', "/");
    let icon = path(dir.join("..").join("favicon.ico"));
    let manifest = path(dir.join("app.manifest"));
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let numbers: Vec<&str> = version.split('.').collect();
    let comma = format!("{},{},{},0", numbers[0], numbers[1], numbers[2]);

    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "G-Helper Acer"
      VALUE "FileDescription", "G-Helper Acer"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "GHelperAcer"
      VALUE "LegalCopyright", "GPL-3.0"
      VALUE "OriginalFilename", "GHelperAcer.exe"
      VALUE "ProductName", "G-Helper Acer"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("app.rc");
    std::fs::write(&out, rc).unwrap();
    // Only for the app: the ghacer client (`cli` feature) has no manifest, so it runs in the calling console without a UAC prompt
    embed_resource::compile_for(&out, ["GHelperAcer"], embed_resource::NONE).manifest_required().unwrap();

    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../favicon.ico");
    println!("cargo:rerun-if-changed=build.rs");
}
