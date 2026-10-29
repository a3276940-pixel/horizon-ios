//! On iOS, compile the Amethyst app (Objective-C, `ios/amethyst`) into the game: it is the
//! launcher and the in-game controls, and it starts the game through `embed`. Needs Apple's
//! toolchain, so only on a Mac; elsewhere the game builds without it.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(horizon_amethyst)");
    println!("cargo::rerun-if-changed=build.rs");
}
