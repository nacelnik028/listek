#[path = "src/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-env-changed=LISTEK_VERZE");

    let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
    for size in [16, 20, 24, 32, 48, 64, 128, 256] {
        let image = ico::IconImage::from_rgba_data(size, size, icon::pixels(size));
        dir.add_entry(ico::IconDirEntry::encode(&image).unwrap());
    }
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("listek.ico");
    dir.write(std::fs::File::create(&path).unwrap()).unwrap();

    let mut res = winresource::WindowsResource::new();
    res.set_icon(path.to_str().unwrap());
    res.set("ProductName", "Lístek");
    res.set("FileDescription", "Lístek");
    res.set_language(0x0405);
    if let Ok(version) = std::env::var("LISTEK_VERZE") {
        res.set("FileVersion", &version);
        res.set("ProductVersion", &version);
    }
    res.compile().unwrap();
}
