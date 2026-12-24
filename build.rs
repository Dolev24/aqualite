fn main() {
    println!("cargo:rerun-if-changed=assets");
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    // assets/aqualite.res is assets/aqualite.rc compiled with rc.exe (icon and name); the version is filled in here,
    // because some programs only read the name of a program that has one
    let mut res = std::fs::read(format!("{dir}\\assets\\aqualite.res")).unwrap();
    let mut fill = |find: &[u8], skip: usize, with: &[u8]| {
        let at = res.windows(find.len()).position(|w| w == find).unwrap() + skip;
        res[at..at + with.len()].copy_from_slice(with);
    };
    let wide = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let version = env!("CARGO_PKG_VERSION");
    fill(&wide("VERSION-HERE"), 0, &wide(&format!("{version:\0<12}")));
    fill(&wide("PRODUCT-HERE"), 0, &wide(&format!("{version:\0<12}")));
    let n: Vec<u16> = version.split('.').map(|p| p.parse().unwrap()).collect();
    let n = [n[1], n[0], 0, n[2]].map(u16::to_le_bytes).concat(); // the order VS_FIXEDFILEINFO has them in
    fill(&0xFEEF04BDu32.to_le_bytes(), 8, &[&n[..], &n].concat());
    let out = format!("{}\\aqualite.res", std::env::var("OUT_DIR").unwrap());
    std::fs::write(&out, res).unwrap();
    println!("cargo:rustc-link-arg-bins={out}");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    // only screen readers need it, so it isn't loaded before one asks
    println!("cargo:rustc-link-arg-bins=/DELAYLOAD:uiautomationcore.dll");
    // only text with emojis needs it
    println!("cargo:rustc-link-arg-bins=/DELAYLOAD:dwrite.dll");
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
    println!("cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
}
