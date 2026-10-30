//! Custom Skins: player skins from TLauncher and Ely.by, as CustomSkinLoader
//! loads them, for every player the server gives no skin of its own (an
//! offline-mode server, single player). The game asks the sites in this
//! order for each player's name and shows the first skin found, with its
//! cape; a name neither site knows keeps its default skin.
use horizon_mod_sdk::{
    Mod, Registration,
    skins::{self, Source},
};

/// The sites, first to last. Both answer `{"SKIN": {"url": ...}, "CAPE": ...}`
/// for a name, `{}` or nothing when they have no skin for it.
const SITES: [(&str, &str); 2] = [
    (
        "TLauncher",
        "https://auth.tlauncher.org/skin/v1/profile/texture/login/{name}",
    ),
    ("Ely.by", "http://skinsystem.ely.by/textures/{name}"),
];

struct CustomSkins;

impl Mod for CustomSkins {
    fn init() -> Result<(Self, Registration), String> {
        let sources: Vec<Source> = SITES
            .iter()
            .map(|(name, profile)| Source {
                name: (*name).to_owned(),
                profile: (*profile).to_owned(),
            })
            .collect();
        skins::set_sources(&sources)?;
        Ok((CustomSkins, Registration::new()))
    }
}

horizon_mod_sdk::export_mod!(CustomSkins);
