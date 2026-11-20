//! Boots the Java mod host for a game folder without the game and drives it like Horizon does: join a world,
//! tick with a snapshot, render HUD frames, open the inventory and scroll over a slot. Prints what the mods drew
//! and sent, and the timings.
//!
//!   cargo run -p horizon-java-host --example java_host_smoke -- <gameDir>
use horizon_java_host::wire::{self, DrawOp, Snapshot, Stack};
use std::time::{Duration, Instant};

fn main() {
    let dir = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("usage: java_host_smoke <gameDir>"),
    );
    let cfg = match horizon_java_host::discover(&dir) {
        None => return println!("no javamods/ in {}: the host stays off", dir.display()),
        Some(Err(e)) => return println!("{e}"),
        Some(Ok(c)) => c,
    };
    println!("JDK {}", cfg.jdk.display());
    let mut booting = horizon_java_host::start(cfg);
    let mut host = loop {
        if let Some(r) = booting.poll() {
            break r.expect("boot");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    println!("booted in {:?}", host.boot_time);
    host.attach().expect("attach");
    host.set_items(&["minecraft:cobblestone", "minecraft:dirt"], &[64, 64])
        .unwrap();
    host.set_font(&[6.0; 256]).unwrap();
    host.join_world(
        "minecraft:overworld",
        "Tester",
        "8667ba71-b85a-4004-af54-457a9734eed7",
    )
    .unwrap();
    let mut slots = vec![Stack::EMPTY; 41];
    slots[0] = Stack {
        item: 0,
        count: 10,
        ..Stack::EMPTY
    };
    slots[9] = Stack {
        item: 0,
        count: 64,
        ..Stack::EMPTY
    };
    let mut s = Snapshot {
        pos: [100.5, 64.0, -200.25],
        old: [100.5, 64.0, -200.25],
        slots,
        carried: Stack::EMPTY,
        ..Default::default()
    };
    for i in 0..400 {
        s.old = s.pos;
        s.pos[0] += 0.2;
        s.game_time += 1;
        assert!(host.write_snapshot(&s));
        host.tick().unwrap();
        let ops = wire::draw_ops(
            host.render_hud(1.0, [854, 480], 2.0, [1708, 960], 60)
                .unwrap(),
        )
        .unwrap();
        if i == 399 {
            for op in &ops {
                if let DrawOp::Text { text, .. } = op {
                    println!("  text {text}");
                }
            }
        }
        if i % 20 == 0 {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let (tm, tp) = horizon_java_host::Timings::summary(&host.timings.tick);
    let (fm, fp) = horizon_java_host::Timings::summary(&host.timings.frame);
    println!("tick median {tm:.1} us p99 {tp:.1} us; frame median {fm:.1} us p99 {fp:.1} us");
    host.open_screen(1).unwrap();
    host.mouse_move(355.0 * 2.0, 249.0 * 2.0).unwrap();
    host.render_hud(1.0, [854, 480], 2.0, [1708, 960], 60)
        .unwrap();
    let t = Instant::now();
    let consumed = host.scroll(0.0, 1.0).unwrap();
    println!("scroll consumed={consumed} in {:?}", t.elapsed());
    for op in host.take_outbox().unwrap() {
        println!("  {op:?}");
    }
    println!("{}", host.stats().unwrap());
    println!("missing:\n{}", host.miss_report().unwrap());
}
