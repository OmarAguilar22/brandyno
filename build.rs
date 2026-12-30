// Incrusta el logo en brandino.exe (icono del explorador, la barra de tareas y la ventana).
fn main() {
    println!("cargo:rerun-if-changed=brandino.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() == "windows" && std::path::Path::new("brandino.ico").exists() {
        let mut res = winres::WindowsResource::new();
        res.set_icon("brandino.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no se pudo incrustar el icono: {e}");
        }
    }
}
