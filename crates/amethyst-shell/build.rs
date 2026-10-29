//! On iOS, compile Amethyst's Objective-C (`native/`) into a static library the game links
//! whole: it holds the app (`amethyst_main`), the launcher and the controls. Needs Apple's
//! toolchain, so only when building for iOS on a Mac; elsewhere the crate has no app
//! (`AVAILABLE` is false) and the game runs its own way.

use std::path::{Path, PathBuf};

/// Amethyst's frameworks (its CMakeLists), less the ones for Java, OpenGL and JIT.
const FRAMEWORKS: &[&str] = &[
    "AuthenticationServices",
    "AVFoundation",
    "CoreFoundation",
    "CoreGraphics",
    "CoreImage",
    "CoreMotion",
    "CoreServices",
    "Foundation",
    "GameController",
    "IOKit",
    "Metal",
    "QuartzCore",
    "SafariServices",
    "Security",
    "SystemConfiguration",
    "UIKit",
    "UniformTypeIdentifiers",
    "WebKit",
];

/// Folders with headers the sources include by bare name.
const INCLUDES: &[&str] = &[
    "",
    "external/AFNetworking",
    "external/AFNetworking/UIKit+AFNetworking",
    "external/DBNumberedSlider/Classes",
    "external/NRFileManager",
    "external/Apple",
    "external/ballpa1n",
    "external/ballpa1n/wrapped",
];

fn main() {
    println!("cargo::rustc-check-cfg=cfg(amethyst_shell)");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=native");
    let target_ios = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "ios");
    if !target_ios || !cfg!(target_os = "macos") {
        return;
    }
    let native = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("native");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    write_config(&out);

    let mut sources = Vec::new();
    collect(&native, &mut sources);
    sources.sort();

    let mut build = cc::Build::new();
    build
        .files(&sources)
        .include(&out)
        .flag("-fobjc-arc")
        .flag("-fmodules")
        // environ.h and friends define their globals in headers, as Amethyst builds them.
        .flag("-fcommon")
        .flag("-Wno-everything")
        .flag("-Wno-error=implicit-function-declaration")
        .flag("-Wno-error=incompatible-function-pointer-types")
        .flag("-Wno-error=int-conversion")
        .warnings(false)
        .cargo_metadata(false);
    for dir in INCLUDES {
        build.include(native.join(dir));
    }
    let compiler = build.get_compiler();
    build.compile("amethyst_shell");

    // `@available` calls `__isPlatformVersionAtLeast` in clang's runtime library, which
    // clang links into apps itself but rustc's link line (-nodefaultlibs) leaves out.
    let resource_dir = compiler
        .to_command()
        .arg("--print-resource-dir")
        .output()
        .expect("clang --print-resource-dir");
    let resource_dir = String::from_utf8(resource_dir.stdout).unwrap();
    println!(
        "cargo::rustc-link-search=native={}/lib/darwin",
        resource_dir.trim()
    );
    println!("cargo::rustc-link-lib=static:-bundle=clang_rt.ios");

    println!("cargo::rustc-link-search=native={}", out.display());
    // Whole: nothing names the classes UIKit looks up by name (SceneDelegate, from
    // Info.plist), so the linker would drop them.
    println!("cargo::rustc-link-lib=static:+whole-archive,-bundle=amethyst_shell");
    for framework in FRAMEWORKS {
        println!("cargo::rustc-link-lib=framework={framework}");
    }
    println!("cargo::rustc-cfg=amethyst_shell");
}

/// The sources Amethyst's CMakeLists builds into the app, minus the Linux-only ones.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path
                .file_name()
                .is_some_and(|n| n != "resources" && n != "Assets.xcassets")
            {
                collect(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "m" || e == "c")
            && path.file_name().is_some_and(|n| n != "non_darwin_utils.m")
        {
            out.push(path);
        }
    }
}

/// `config.h`, which CMake makes from `config.h.in`.
fn write_config(out: &Path) {
    let commit = std::env::var("GITHUB_SHA").unwrap_or_else(|_| "unknown".into());
    let branch = std::env::var("GITHUB_REF_NAME").unwrap_or_else(|_| "local".into());
    std::fs::write(
        out.join("config.h"),
        format!(
            "// Made by amethyst-shell's build.rs.\n\
             #define CONFIG_RELEASE 1\n\
             #define CONFIG_TYPE \"release\"\n\
             #define CONFIG_BRANCH \"{branch}\"\n\
             #define CONFIG_COMMIT \"{commit}\"\n\
             #define CONFIG_CURSEFORGE_API_KEY nil\n"
        ),
    )
    .unwrap();
}
