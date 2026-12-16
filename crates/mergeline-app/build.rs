// The Windows program carries the app's icon and version, so File
// Explorer, the taskbar and the installer's Start-menu shortcut all show
// it. The resource script is written fresh, to keep the numbers in step
// with Cargo.toml. Windows builds happen on Windows, so cfg(windows) here
// matches the cfg-gated embed-resource build-dependency.
#[cfg(windows)]
fn main() {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let numbers: Vec<&str> = version.split('.').collect();
    let quad = format!(
        "{},{},{},0",
        numbers.first().unwrap_or(&"0"),
        numbers.get(1).unwrap_or(&"0"),
        numbers.get(2).unwrap_or(&"0")
    );
    let rc = format!(
        r#"icon ICON "assets/icon.ico"
1 VERSIONINFO
FILEVERSION {quad}
PRODUCTVERSION {quad}
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "doanthaibao"
            VALUE "FileDescription", "Universal Git Desktop"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "mergeline"
            VALUE "OriginalFilename", "mergeline.exe"
            VALUE "ProductName", "Universal Git Desktop"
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
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("icon.rc");
    std::fs::write(&out, rc).unwrap();
    let _ = embed_resource::compile(&out, embed_resource::NONE);
}

#[cfg(not(windows))]
fn main() {}
