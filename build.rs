use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};
/// Pictures in frontend/pictures are optional. Embed what is there, so a missing
/// one falls back to a drawn cover instead of breaking the build.
fn pictures() {
    println!("cargo:rerun-if-changed=frontend/pictures");
    let mut names: Vec<String> = fs::read_dir("frontend/pictures")
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| Some(name.strip_suffix(".webp")?.to_owned()))
        .collect();
    names.sort();
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut table = String::from("&[\n");
    for name in &names {
        assert!(
            name.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "Unexpected picture name {name}"
        );
        let file = root.join("frontend/pictures").join(format!("{name}.webp"));
        println!("cargo:rerun-if-changed={}", file.display());
        table += &format!("({name:?}, include_bytes!({:?})),\n", file);
    }
    fs::write(out.join("pictures.rs"), table + "]").unwrap();
    fs::write(out.join("pictures.json"), format!("{names:?}")).unwrap();
}
/// Linux links the reader into the program. maintenance/linux_reader.sh builds it.
fn linux_reader() -> bool {
    let base = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("local/libzim-linux");
    println!("cargo:rerun-if-changed={}", base.display());
    if !base.join("lib/libzim.a").exists() {
        return false;
    }
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .file("native/reader.cpp")
        .include(base.join("include"))
        .compile("reader");
    println!(
        "cargo:rustc-link-search=native={}",
        base.join("lib").display()
    );
    for name in [
        "zim", "xapian", "z", "lzma", "zstd", "icui18n", "icuuc", "icudata",
    ] {
        println!("cargo:rustc-link-lib=static={name}");
    }
    println!("cargo:rustc-cfg=has_zim");
    true
}
fn main() {
    pictures();
    println!("cargo:rustc-check-cfg=cfg(has_zim)");
    println!("cargo:rerun-if-changed=native");
    println!("cargo:rerun-if-changed=local/libzim");
    if env::var("TARGET").is_ok_and(|x| x.ends_with("windows-msvc")) {
        cc::Build::new()
            .cpp(true)
            .file("native/pc.cpp")
            .file("native/trust.cpp")
            .flags(["/std:c++17", "/EHsc", "/MD"])
            .compile("vault_pc");
        println!("cargo:rustc-link-lib=dxgi");
        println!("cargo:rustc-link-lib=wintrust");
        println!("cargo:rustc-link-lib=crypt32");
    }
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux") && linux_reader() {
        return;
    }
    if !cfg!(target_env = "msvc") || !std::path::Path::new("local/libzim/zim-9.dll").exists() {
        println!("cargo:warning=Native ZIM reader unavailable. See README.md.");
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let dest = out
        .ancestors()
        .find(|p| p.ends_with("debug") || p.ends_with("release"))
        .unwrap();
    for line in include_str!("native/runtime.sha256").lines() {
        let (hash, name) = line.split_once(' ').unwrap();
        let bytes = fs::read(format!("local/libzim/{name}")).unwrap();
        assert_eq!(
            format!("{:X}", Sha256::digest(&bytes)),
            hash,
            "libzim runtime mismatch"
        );
        for dir in [dest.to_owned(), dest.join("deps")] {
            fs::create_dir_all(&dir).unwrap();
            let p = dir.join(name);
            if fs::read(&p).ok().as_ref() != Some(&bytes) {
                fs::write(p, &bytes).unwrap();
            }
        }
    }
    let tool = |exe: &str| {
        cc::windows_registry::find(&env::var("TARGET").unwrap(), exe).expect("MSVC tools")
    };
    let symbols = tool("dumpbin.exe")
        .args(["/exports", "local/libzim/zim-9.dll"])
        .output()
        .unwrap();
    assert!(symbols.status.success());
    let mut def = String::from("LIBRARY zim-9.dll\nEXPORTS\n");
    for line in String::from_utf8_lossy(&symbols.stdout).lines() {
        if let Some(sym) = line
            .split_whitespace()
            .nth(3)
            .filter(|s| s.starts_with('?'))
        {
            def.push_str(sym);
            def.push('\n');
        }
    }
    fs::write(out.join("zim.def"), def).unwrap();
    assert!(
        tool("lib.exe")
            .current_dir(&out)
            .args([
                "/nologo",
                "/machine:x64",
                "/def:zim.def",
                "/out:zimport.lib"
            ])
            .status()
            .unwrap()
            .success()
    );
    cc::Build::new()
        .cpp(true)
        .file("native/reader.cpp")
        .include("native/libzim/include")
        .flags(["/std:c++17", "/EHsc", "/MD", "/D_ITERATOR_DEBUG_LEVEL=0"])
        .compile("reader");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=zimport");
    println!("cargo:rustc-cfg=has_zim");
}
