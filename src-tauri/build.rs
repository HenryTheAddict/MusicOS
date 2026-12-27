fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new().file("src/trackpad_phase.m").file("src/artwork_sdr.m").file("src/haptics.m").file("src/visualizer_surface.m").file("src/player_shortcuts.m").flag("-fobjc-arc").compile("musicos_display_sdr");
        for framework in ["AppKit", "Foundation", "CoreGraphics", "ImageIO", "QuartzCore", "Metal", "WebKit"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
        println!("cargo:rerun-if-changed=src/artwork_sdr.m");
        println!("cargo:rerun-if-changed=src/haptics.m");
        println!("cargo:rerun-if-changed=src/visualizer_surface.m");
        println!("cargo:rerun-if-changed=src/player_shortcuts.m");
        println!("cargo:rerun-if-changed=src/trackpad_phase.m");
        build_translator();
    }
    tauri_build::build()
}

/// Apple's on-device translator only has a Swift interface.
fn build_translator() {
    println!("cargo:rerun-if-changed=src/translate.swift");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        _ => "x86_64",
    };
    let output = |args: &[&str]| {
        let output = std::process::Command::new("xcrun").args(args).output().expect("run xcrun");
        assert!(output.status.success(), "xcrun {args:?} failed");
        String::from_utf8(output.stdout).expect("xcrun output").trim().to_owned()
    };
    let sdk = output(&["--sdk", "macosx", "--show-sdk-path"]);
    let swiftc = output(&["--sdk", "macosx", "--find", "swiftc"]);
    let status = std::process::Command::new(&swiftc)
        .args(["-parse-as-library", "-emit-library", "-static", "-O", "-module-name", "MusicOSTranslate"])
        .args(["-target", &format!("{arch}-apple-macosx14.0"), "-sdk", &sdk, "-o"])
        .arg(out.join("libmusicos_translate.a"))
        .arg("src/translate.swift")
        .status()
        .expect("run swiftc");
    assert!(status.success(), "translate.swift did not compile");
    let toolchain = std::path::Path::new(&swiftc).parent().and_then(|bin| bin.parent()).expect("Swift toolchain");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-search=native={}", toolchain.join("lib/swift/macosx").display());
    println!("cargo:rustc-link-search=native={sdk}/usr/lib/swift");
    println!("cargo:rustc-link-lib=static=musicos_translate");
    println!("cargo:rustc-link-lib=framework=NaturalLanguage");
    // The Swift runtime has been part of macOS since 10.14.4.
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    // Translation is missing from macOS 14.0 to 14.3, where the app must still open.
    println!("cargo:rustc-link-arg=-Wl,-weak_framework,Translation");
}
