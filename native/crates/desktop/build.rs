use std::{env, fs, path::Path};

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    strings(Path::new(&out));
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into()).with_include_paths(vec![out.into()]);
    slint_build::compile_with_config("ui/app.slint", config).unwrap();
    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        winresource::WindowsResource::new()
            .set_icon("ui/assets/images/icon.ico")
            .set("FileDescription", "Passtuck")
            .set("ProductName", "Passtuck")
            .set("CompanyName", "Passtuck")
            .compile()
            .unwrap();
    }
}

fn markup(dir: &Path) -> String {
    let mut all = String::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all += &markup(&path);
        } else if path.extension().is_some_and(|e| e == "slint") {
            all += &fs::read_to_string(path).unwrap();
        }
    }
    all
}

fn strings(out: &Path) {
    println!("cargo:rerun-if-changed=locales/strings.json");
    println!("cargo:rerun-if-changed=ui");
    let all: serde_json::Value = serde_json::from_str(&fs::read_to_string("locales/strings.json").unwrap()).unwrap();
    let ui: String = markup(Path::new("ui"));
    let mut slint = String::from("export global S {\n");
    let mut apply = String::from("pub fn apply(s: &crate::S) {\n");
    for (key, value) in all["en"].as_object().unwrap() {
        let id = key.replace('.', "_");
        if ui.contains(&format!("S.{id}")) {
            slint += &format!("    in property <string> {id}: {value};\n");
            apply += &format!("    s.set_{id}(crate::i18n::t({key:?}).into());\n");
        }
    }
    let mut tables = String::new();
    for lang in ["en", "uk", "ru"] {
        tables += &format!("pub const {}: &[(&str, &str)] = &[\n", lang.to_uppercase());
        for (key, value) in all[lang].as_object().unwrap() {
            tables += &format!("    ({key:?}, {:?}),\n", value.as_str().unwrap());
        }
        tables += "];\n";
    }
    fs::write(out.join("strings.slint"), slint + "}\n").unwrap();
    fs::write(out.join("strings.rs"), tables + &apply + "}\n").unwrap();
}
