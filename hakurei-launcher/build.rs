//! Gives the Windows executable its icon and version (#207 box 3).

fn main() {
    println!("cargo:rerun-if-changed=../hakurei-app/assets/hakurei.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("../hakurei-app/assets/hakurei.ico")
            .set("ProductName", "Hakurei")
            .set("FileDescription", "Hakurei Launcher")
            .compile()
            .expect("embed the icon, which takes rc.exe or windres");
    }
}
