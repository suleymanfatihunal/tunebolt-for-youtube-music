fn main() -> Result<(), Box<dyn std::error::Error>> {
    slint_build::compile("ui/app.slint")?;
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set("ProductName", "TuneBolt for YouTube Music");
        resource.set("FileDescription", "TuneBolt");
        resource.set("CompanyName", "unalsoftware");
        resource.set("LegalCopyright", "© 2026 unalsoftware, GPL-3.0");
        resource.compile()?;
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            link_cpp_library()?;
        }
    }
    Ok(())
}

/// Klip çözücünün gerektirdiği C++ kitaplığını exe'nin içine koyar; yerini derleyici bilir.
fn link_cpp_library() -> Result<(), Box<dyn std::error::Error>> {
    let compiler = std::process::Command::new("x86_64-w64-mingw32-g++").arg("-print-file-name=libstdc++.a").output()?;
    let library = String::from_utf8(compiler.stdout)?;
    for argument in [
        "-Wl,--start-group",
        library.trim(),
        "-lgcc",
        "-lgcc_eh",
        "-lmingw32",
        "-lmingwex",
        "-lmsvcrt",
        "-lkernel32",
        "-Wl,--end-group",
    ] {
        println!("cargo:rustc-link-arg-bins={argument}");
    }
    Ok(())
}
