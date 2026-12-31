//! Rewrites a prepared resource folder's world generation bundle (`<resources>/worldgen/*.json`)
//! from the jars, without the rest of a prepare: for working on `worldgen1215`.
//!
//! worldgen_bundles <resources> <server-game.jar> <client.jar>

use std::path::PathBuf;

fn main() -> Result<(), String> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [resources, server, client] = args.as_slice() else {
        return Err(
            "usage: worldgen_bundles <resources> <server-game.jar> <client.jar>".into(),
        );
    };
    horizon_prepare::write_worldgen_bundles(server, client, &resources.join("worldgen"))
}
