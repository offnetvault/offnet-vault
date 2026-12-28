use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};
fn main() {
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
