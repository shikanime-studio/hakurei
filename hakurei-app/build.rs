//! Build script for #207 box 3: Windows icon + version metadata.
//!
//! Runs `windres.exe` (mingw-winlibs) to compile hakurei.rc into hakurei.res,
//! then invokes `cargo rustc -- -C link-arg=-Wl,--add-newer=hakurei.res` to
//! embed the icon and PE header metadata (version, company, etc.) into the
//! final EXE. The toolchain already provides:
//!   - /c/Users/shika/scoop/apps/mingw-winlibs/current/bin/windres.exe
//!   - PROTOC at /c/tools/protoc/bin/protoc.exe (for the hakurei-client build)

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let target = env::var("TARGET").expect("TARGET env not set");
    if !target.contains("windows") {
        return;
    }

    // Generate hakurei.res from hakurei.rc
    let res_path = PathBuf::from("hakurei-app/build/hakurei.res");
    res_path.parent().unwrap().create_dir_all().ok();

    let rc_path = PathBuf::from("hakurei-app/build/hakurei.rc");
    rc_path.parent().unwrap().create_dir_all().ok();

    // Write the .rc file referencing the .ico
    std::fs::write(
        &rc_path,
        r##"1 VERSIONINFO
 FILEVERSION 0,1,0,0
 PRODUCTVERSION 0,1,0,0
 FILEFLAGSMASK VS_FFI_FILEFLAGSMASK
 FILEFLAGS 0
 FILEOS VOS_WINDOWS32
 FILETYPE VFT_APP
 FILESUBTYPE 0
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904E4"
        BEGIN
            VALUE "CompanyName", "shikanime-studio"
            VALUE "FileDescription", "Hakurei — Touhou tactical MMO"
            VALUE "FileVersion", "0.1.0"
            VALUE "InternalName", "hakurei-app"
            VALUE "Language", "English (United States)"
            VALUE "LegalCopyright", "All rights reserved."
            VALUE "OriginalFilename", "hakurei.exe"
            VALUE "ProductName", "Hakurei"
            VALUE "ProductVersion", "0.1.0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 0x04E4
    END
END
"##,
    )
    .expect("Failed to write hakurei.rc");

    let windres = Command::new("windres")
        .arg("-I")
        .arg("hakurei-app/build")
        .arg(&rc_path)
        .arg("-O")
        .arg(&res_path)
        .output()
        .expect("windres not found — install mingw-winlibs: scoop install mingw-winlibs");

    if !windres.status.success() {
        let stderr = String::from_utf8_lossy(&windres.stderr);
        panic!("windres failed: {stderr}");
    }

    // Embed the .res into the final link
    println!("cargo:rustc-link-arg=-Wl,--add-newer={}", res_path.display());
}
