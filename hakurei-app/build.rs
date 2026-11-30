//! Build script for #207 box 3: Windows icon + version metadata.
//!
//! Runs `windres.exe` (mingw-winlibs) to compile hakurei.rc into a COFF
//! resource object, linked into the final EXE via `cargo:rustc-link-arg`
//! (#392: the previous `.res` + `--add-newer` link-arg pair never worked —
//! GNU ld has no `--add-newer`, and raw `.res` files cannot be linked;
//! `-O coff` + a plain object link-arg is the portable GNU path). The
//! toolchain already provides:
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
    // The windres COFF object is a GNU-ld artifact: link.exe (msvc) loads it
    // but the resulting exe fails to start (0xC0000139). Only GNU targets
    // get the embedded resource.
    if !target.contains("gnu") {
        return;
    }

    // Generate the resource OBJECT from hakurei.rc (#392: windres -O coff
    // produces a COFF object ld can link directly; the old `-O <file>` /
    // `--add-newer` combination never worked).
    let obj_path = PathBuf::from("build/hakurei_resource.o");
    std::fs::create_dir_all(obj_path.parent().unwrap()).ok();

    // Build-script cwd IS the package root (CARGO_MANIFEST_DIR), so
    // package-relative "build/..." paths land in hakurei-app/build/.
    let rc_path = PathBuf::from("build/hakurei.rc");
    std::fs::create_dir_all(rc_path.parent().unwrap()).ok();

    // Write the .rc file referencing the .ico. #392 rc notes (kept out of
    // the .rc string: GNU windres's parser is fragile — no `//` line
    // comments and `*/`-lookalikes break /* */ blocks): FILEFLAGSMASK /
    // FILEOS / FILETYPE use numeric literals because windres does not
    // resolve VS_FFI_*, VOS_* or VFT_* symbols (0x3fL, 0x40004L =
    // VOS_NT_WINDOWS32, 0x1L = VFT_APP).
    std::fs::write(
        &rc_path,
        r##"1 VERSIONINFO
 FILEVERSION 0,1,0,0
 PRODUCTVERSION 0,1,0,0
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x0L
 FILEOS 0x40004L
 FILETYPE 0x1L
 FILESUBTYPE 0x0L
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
        .arg("build")
        // #392: `-O` selects the output FORMAT (rc/res/coff); the output
        // FILE is `-o`. Passing the .res path to `-O` made windres reject
        // it as an unknown format type.
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&obj_path)
        .arg(&rc_path)
        .output()
        .expect("windres not found — install mingw-winlibs: scoop install mingw-winlibs");

    if !windres.status.success() {
        let stderr = String::from_utf8_lossy(&windres.stderr);
        panic!("windres failed: {stderr}");
    }

    // Embed the resources into the final link. #392: GNU ld has no
    // `--add-newer` option (the previous link-arg was rejected outright) —
    // the portable GNU-toolchain way to link compiled resources is to pass
    // the windres COFF OBJECT as a plain link argument. Absolute path: the
    // rustc link step runs from the workspace root, not the package root,
    // so a relative path would not resolve.
    let obj_abs =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set"))
            .join(obj_path);
    println!("cargo:rustc-link-arg={}", obj_abs.display());
}
