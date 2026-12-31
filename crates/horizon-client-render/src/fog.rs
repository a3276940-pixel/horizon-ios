//! `FogRenderer`: `computeFogColor` (sunrise tint by look direction, sky-colour mix by
//! render distance, weather, void darkness, effects, brightening) and `setupFog` (terrain
//! and sky fog ranges for fluid, effects, dim fog and the render distance); plus the
//! camera fog type (`Camera.getFluidInCamera`).
//!
use crate::{
    biome::Biomes,
    blocks::{BlockFacts, Fluid},
    camera::NearPlane,
    environment::Sky,
    world::World,
};
use horizon_core::geometry::trig;
use std::path::Path;

/// `FogType` of the camera position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FogType {
    Atmospheric,
    Water,
    Lava,
    PowderSnow,
}

/// The fog uniform (`FogData`).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FogData {
    pub color: [f32; 4],
    pub environmental_start: f32,
    pub environmental_end: f32,
    pub render_distance_start: f32,
    pub render_distance_end: f32,
    pub sky_end: f32,
    pub cloud_end: f32,
}

/// Per-biome water fog end multipliers: 0.85 for biomes in 1.21.5's
/// `minecraft:has_closer_water_fog` tag, else 1.0 (or 26.3's attribute when the tag is
/// absent).
#[derive(Default)]
pub struct FogTables {
    water_fog_end: Vec<f32>,
}
impl FogTables {
    pub fn load(root: &Path, biomes: &Biomes) -> Self {
        let mut water_fog_end = vec![1.0; biomes.list.len()];
        let tag = root.join("data/minecraft/tags/worldgen/biome/has_closer_water_fog.json");
        if let Ok(bytes) = std::fs::read(&tag)
            && let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes)
        {
            for name in json["values"].as_array().into_iter().flatten() {
                if let Some(name) = name.as_str()
                    && let Some(&id) = biomes.index.get(name)
                    && let Some(slot) = water_fog_end.get_mut(id as usize)
                {
                    *slot = 0.85;
                }
            }
        } else {
            // 26.3 resource fallback: visual/water_fog_end_distance modifiers.
            for (name, &id) in &biomes.index {
                let path = root.join(format!(
                    "data/minecraft/worldgen/biome/{}.json",
                    name.trim_start_matches("minecraft:")
                ));
                let Ok(bytes) = std::fs::read(path) else {
                    continue;
                };
                let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                    continue;
                };
                let v = &json["attributes"]["minecraft:visual/water_fog_end_distance"];
                if v["modifier"].as_str() == Some("multiply")
                    && let (Some(f), Some(slot)) =
                        (v["argument"].as_f64(), water_fog_end.get_mut(id as usize))
                {
                    *slot = f as f32;
                }
            }
        }
        Self { water_fog_end }
    }
}

/// Fog state that evolves over time.
#[derive(Clone, Copy, Debug, Default)]
pub struct FogState {
    /// `LocalPlayer.waterVisionTime` (0..600).
    pub water_vision_time: i32,
    /// `AtmosphericFogEnvironment.rainFogMultiplier` (26.3 path only; 1.21.5 darkens the
    /// fog colour in `computeFogColor` instead).
    pub rain_fog_multiplier: f32,
    /// `LightTexture.blockLightRedFlicker`.
    pub block_light_flicker: f32,
    flicker_seed: u64,
}
impl FogState {
    fn next_float(&mut self) -> f64 {
        // splitmix64: the vanilla source is unseeded `RandomSource.create()`.
        self.flicker_seed = self.flicker_seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.flicker_seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    /// `LightTexture.tick`: the torch light flickers.
    pub fn tick_flicker(&mut self) {
        let (a, b, c, d) = (
            self.next_float(),
            self.next_float(),
            self.next_float(),
            self.next_float(),
        );
        // Java: blockLightRedFlicker += (float)((Math.random() - Math.random()) * Math.random() * Math.random() * 0.1F)
        let delta = ((a - b) * c * d * 0.1) as f32;
        self.block_light_flicker += delta;
        self.block_light_flicker *= 0.9;
    }
    /// `LocalPlayer.aiStep`: water vision ramps up while the eye is in water.
    pub fn tick(&mut self, eye_in_water: bool) {
        self.water_vision_time = if eye_in_water {
            (self.water_vision_time + 1).min(600)
        } else {
            (self.water_vision_time - 10).max(0)
        };
    }
    /// `LocalPlayer.getWaterVision`.
    pub fn water_vision(&self, eye_in_water: bool) -> f32 {
        if !eye_in_water {
            return 0.0;
        }
        let t = self.water_vision_time as f32;
        if t >= 600.0 {
            return 1.0;
        }
        let a = (t / 100.0).clamp(0.0, 1.0);
        let b = if t < 100.0 {
            0.0
        } else {
            ((t - 100.0) / 500.0).clamp(0.0, 1.0)
        };
        a * 0.6 + b * 0.399_999_98
    }
}

/// `FluidState.getHeightForCamera`.
fn camera_fluid_height(world: &World, facts: &BlockFacts, b: [i32; 3]) -> Option<(Fluid, f64)> {
    let s = facts.get(world.block(b[0], b[1], b[2]));
    if s.fluid == Fluid::None {
        return None;
    }
    let above = facts.get(world.block(b[0], b[1] + 1, b[2]));
    let source = s.fluid_level >= 8 && !s.fluid_falling;
    let height = if (source && above.full_collision) || above.fluid == s.fluid {
        1.0
    } else {
        f64::from(s.fluid_level) / 9.0
    };
    Some((s.fluid, height))
}
/// `Camera.getFluidInCamera`: water at the camera, then lava or powder snow
/// at the near plane's centre and corners.
pub fn fog_type(world: &World, facts: &BlockFacts, camera: [f64; 3], near: &NearPlane) -> FogType {
    camera_fog_type(
        camera,
        near,
        |b| camera_fluid_height(world, facts, b),
        |b| &*facts.get(world.block(b[0], b[1], b[2])).name == "minecraft:powder_snow",
    )
}
/// `fog_type` over a block lookup: the fluid and its camera height, and
/// whether the block is powder snow.
fn camera_fog_type(
    camera: [f64; 3],
    near: &NearPlane,
    fluid: impl Fn([i32; 3]) -> Option<(Fluid, f64)>,
    powder_snow: impl Fn([i32; 3]) -> bool,
) -> FogType {
    let block = |p: [f64; 3]| {
        [
            p[0].floor() as i32,
            p[1].floor() as i32,
            p[2].floor() as i32,
        ]
    };
    let b = block(camera);
    if let Some((Fluid::Water, h)) = fluid(b)
        && camera[1] < f64::from(b[1]) + h
    {
        return FogType::Water;
    }
    for point in near.points() {
        let p: [f64; 3] = std::array::from_fn(|i| camera[i] + point[i]);
        let b = block(p);
        match fluid(b) {
            Some((Fluid::Lava, h)) if p[1] <= f64::from(b[1]) + h => return FogType::Lava,
            Some((Fluid::Lava, _)) => {}
            _ if powder_snow(b) => return FogType::PowderSnow,
            _ => {}
        }
    }
    FogType::Atmospheric
}

/// Everything `FogRenderer.setupFog` reads for one frame.
pub struct FogInputs<'a> {
    pub fog_type: FogType,
    pub sky: &'a Sky,
    /// Biome water fog colour (`visual/water_fog_color`).
    pub water_fog_color: [f32; 3],
    pub biome: u16,
    pub render_distance_chunks: i32,
    /// Extend ordinary Overworld atmosphere for terrain beyond vanilla's range.
    pub distant_terrain: bool,
    /// The Cloud Distance option, in chunks.
    pub cloud_range_chunks: i32,
    pub camera_y: f64,
    pub min_y: i32,
    /// Flat worlds use a 1-block void darkness range.
    pub flat: bool,
    pub forward: [f32; 3],
    pub rain: f32,
    pub thunder: f32,
    /// Dimensions with a sky disc (overworld): sunrise tint and sky mix apply.
    pub skybox: bool,
    /// Blindness: (remaining duration ticks, infinite).
    pub blindness: Option<(i32, bool)>,
    /// The darkness effect's blend factor, while the effect is on.
    pub darkness: Option<f32>,
    /// `GameRenderer.bossOverlayWorldDarkening`: a wither's bar dims the fog.
    pub darken_world: f32,
    /// `BossHealthOverlay.shouldCreateWorldFog`: a boss bar with
    /// `createWorldFog` is shown (the Ender Dragon's).
    pub boss_world_fog: bool,
    /// The camera entity is a spectator (`LavaFogEnvironment`).
    pub spectator: bool,
    /// The camera entity has Fire Resistance (`LavaFogEnvironment`), or PvP & HUD's clear lava
    /// asks for its fog.
    pub fire_resistance: bool,
    /// PvP & HUD's clear water: the water vision `FogState` reaches after 600 ticks under water.
    pub full_water_vision: bool,
    /// `GameRenderer.nightVisionScale` while Night Vision is on without
    /// Darkness, else 0 (`FogRenderer.computeFogColor`'s brightenFactor).
    pub night_vision: f32,
}

/// `FogRenderer.setupFog` + `computeFogColor`.
pub fn setup_fog(tables: &FogTables, state: &FogState, input: &FogInputs) -> FogData {
    let chunks = input.render_distance_chunks;
    let rd = chunks as f32 * 16.0;
    let sky = input.sky;
    let eye_in_water = input.fog_type == FogType::Water;
    let water_vision = if input.full_water_vision && eye_in_water {
        1.0
    } else {
        state.water_vision(eye_in_water)
    };
    // FogRenderer.computeFogColor: base colour of the applicable fog type.
    let mut color = match input.fog_type {
        FogType::Lava => [0.6, 0.1, 0.0],
        FogType::PowderSnow => [0.623, 0.734, 0.785],
        FogType::Water => input.water_fog_color,
        FogType::Atmospheric => {
            // The clear biome fog colour, then the sunrise tint along the look vector.
            let mut fog = if sky.legacy.is_some() {
                sky.fog_color_clear
            } else {
                sky.fog_color
            };
            if chunks >= 4 {
                // Mth.sin(level.getSunAngle(partialTick)) > 0 ? -1 : 1
                let sun_x = if trig::sin(f64::from(sky.sun_angle_radians)) > 0.0 {
                    -1.0
                } else {
                    1.0
                };
                let mut looking = input.forward[0] * sun_x;
                if looking < 0.0 {
                    looking = 0.0;
                }
                let sunrise = sky.sunrise_color;
                let alpha = sunrise[3];
                if looking > 0.0 && alpha > 0.0 {
                    let t = looking * alpha;
                    fog = std::array::from_fn(|i| fog[i] * (1.0 - t) + sunrise[i] * t);
                }
            }
            // Blend to the sky colour by render distance:
            // 1 - (0.25 + 0.75 * renderDistance / 32)^0.25.
            let blend = 0.25 + 0.75 * chunks.min(32) as f32 / 32.0;
            let mix = 1.0 - f64::from(blend).powf(0.25) as f32;
            fog = std::array::from_fn(|i| fog[i] + (sky.sky_color[i] - fog[i]) * mix);
            if input.rain > 0.0 {
                let a = 1.0 - input.rain * 0.5;
                let b = 1.0 - input.rain * 0.4;
                fog[0] *= a;
                fog[1] *= a;
                fog[2] *= b;
            }
            if input.thunder > 0.0 {
                let a = 1.0 - input.thunder * 0.5;
                fog = fog.map(|c| c * a);
            }
            fog
        }
    };
    // Void darkness, overridden by the priority mob-effect fog function (blindness,
    // then darkness).
    let clear_color_scale = if input.flat { 1.0 } else { 1.0 / 32.0 };
    let mut void_darkness = (input.camera_y as f32 - input.min_y as f32) * clear_color_scale;
    if let Some((duration, infinite)) = input.blindness {
        // BlindnessFogFunction inherits MobEffectFogFunction.getModifiedVoidDarkness:
        // 1 - duration/20 while endsWithin(19), else 0 (infinite duration included).
        void_darkness = if !infinite && duration <= 19 {
            1.0 - duration as f32 / 20.0
        } else {
            0.0
        };
    } else if let Some(blend) = input.darkness {
        // DarknessFogFunction.getModifiedVoidDarkness: 1 - blendFactor.
        void_darkness = 1.0 - blend;
    }
    if void_darkness < 1.0 && !matches!(input.fog_type, FogType::Lava | FogType::PowderSnow) {
        let f = void_darkness.max(0.0);
        let brightness = f * f;
        color = color.map(|c| c * brightness);
    }
    // A boss bar's world darkening.
    if input.darken_world > 0.0 {
        let t = input.darken_world;
        color[0] = color[0] * (1.0 - t) + color[0] * 0.7 * t;
        color[1] = color[1] * (1.0 - t) + color[1] * 0.6 * t;
        color[2] = color[2] * (1.0 - t) + color[2] * 0.6 * t;
    }
    // Water vision or night vision brightening: scale so the brightest channel is 1.
    let brighten = if eye_in_water {
        water_vision
    } else {
        input.night_vision
    };
    if color[0] != 0.0 && color[1] != 0.0 && color[2] != 0.0 {
        let scale = (1.0 / color[0]).min((1.0 / color[1]).min(1.0 / color[2]));
        color = std::array::from_fn(|i| color[i] * (1.0 - brighten) + color[i] * scale * brighten);
    }
    // FogRenderer.setupFog. Horizon's shader takes the stronger of the environmental
    // (spherical) and render-distance (cylindrical) fogs, so `environmental_*` is the
    // FOG_TERRAIN range and `render_distance_*` the render-distance bound.
    let span = (rd / 10.0).clamp(4.0, 64.0);
    let foggy = input.boss_world_fog || sky.foggy;
    let mut fog = FogData {
        color: [color[0], color[1], color[2], 1.0],
        environmental_start: rd - span,
        environmental_end: rd,
        render_distance_start: rd - span,
        render_distance_end: rd,
        sky_end: rd.min(512.0),
        cloud_end: 2048.0,
    };
    if input.fog_type == FogType::Lava {
        let (start, end) = if input.spectator {
            (-8.0, rd * 0.5)
        } else if input.fire_resistance {
            (0.0, 5.0)
        } else {
            (0.25, 1.0)
        };
        fog.environmental_start = start;
        fog.environmental_end = end;
        fog.sky_end = end;
        fog.cloud_end = end;
    } else if input.fog_type == FogType::PowderSnow {
        let (start, end) = if input.spectator {
            (-8.0, rd * 0.5)
        } else {
            (0.0, 2.0)
        };
        fog.environmental_start = start;
        fog.environmental_end = end;
        fog.sky_end = end;
        fog.cloud_end = end;
    } else if let Some((duration, infinite)) = input.blindness {
        let distance = if infinite {
            5.0
        } else {
            rd + (5.0 - rd) * (duration as f32 / 20.0).min(1.0)
        };
        fog.environmental_start = distance * 0.25;
        fog.environmental_end = distance;
        fog.sky_end = distance * 0.8;
        fog.cloud_end = distance * 0.8;
    } else if let Some(blend) = input.darkness {
        let distance = rd + (15.0 - rd) * blend;
        fog.environmental_start = distance * 0.75;
        fog.environmental_end = distance;
        fog.sky_end = distance;
        fog.cloud_end = distance;
    } else if input.fog_type == FogType::Water {
        let factor = tables
            .water_fog_end
            .get(input.biome as usize)
            .copied()
            .unwrap_or(1.0);
        let mut end = 96.0 * water_vision.max(0.25) * factor;
        if end > rd {
            end = rd;
        }
        fog.environmental_start = -8.0;
        fog.environmental_end = end;
        fog.sky_end = end;
        fog.cloud_end = end;
    } else if foggy {
        // DimensionSpecialEffects.isFoggyAt (the Nether) or a createWorldFog boss bar.
        let start = rd * 0.05;
        let end = rd.min(192.0) * 0.5;
        fog.environmental_start = start;
        fog.environmental_end = end;
        fog.sky_end = end;
        fog.cloud_end = end;
    } else {
        // FOG_TERRAIN is the render-distance range; FOG_SKY ends at the render distance.
        fog.sky_end = rd.min(512.0);
        fog.cloud_end = ((input.cloud_range_chunks * 16) as f32).min(sky.cloud_fog_end);
    }
    fog
}
/// Horizon's Fog option turned off (`horizon-graphics.txt` `fog:false`):
/// no distance fog, in any dimension: the dimension's and biome's own fog
/// (`visual/fog_start_distance`, `fog_end_distance`: the Nether's ends at 96
/// blocks) and the render-distance fog. The fog of the fluid or powder snow
/// the camera is in, blindness, darkness and a boss's world fog keep their
/// limits. Vanilla has no such option.
pub fn clear_distance_fog(fog: &mut FogData, input: &FogInputs) {
    if input.fog_type == FogType::Atmospheric
        && input.darkness.is_none()
        && !input.boss_world_fog
        && input.blindness.is_none()
    {
        (fog.render_distance_start, fog.render_distance_end) = (1e9, 2e9);
        (fog.environmental_start, fog.environmental_end) = (1e9, 2e9);
    }
}
/// `AtmosphericFogEnvironment.updateRainFogState` (26.3 resources only).
pub fn update_rain_fog(
    state: &mut FogState,
    rain: f32,
    sky_light: u8,
    biome_rains: bool,
    delta_ticks: f32,
) {
    let sky = ((f32::from(sky_light) - 8.0) / 7.0).clamp(0.0, 1.0);
    let target = rain * sky * if biome_rains { 1.0 } else { 0.5 };
    state.rain_fog_multiplier += (target - state.rain_fog_multiplier) * delta_ticks * 0.2;
}

#[cfg(test)]
mod tests {
    use super::*;
    fn inputs(sky: &Sky) -> FogInputs<'_> {
        FogInputs {
            fog_type: FogType::Atmospheric,
            sky,
            water_fog_color: [0.0, 0.0, 0.2],
            biome: 0,
            render_distance_chunks: 12,
            distant_terrain: false,
            cloud_range_chunks: 128,
            camera_y: 70.0,
            min_y: -64,
            flat: false,
            forward: [0.0, 0.0, 1.0],
            rain: 0.0,
            thunder: 0.0,
            skybox: true,
            blindness: None,
            darkness: None,
            darken_world: 0.0,
            boss_world_fog: false,
            spectator: false,
            fire_resistance: false,
            full_water_vision: false,
            night_vision: 0.0,
        }
    }
    #[test]
    fn lava_fog_starts_when_a_near_plane_corner_dips_under_the_surface() {
        // Flowing lava (amount 4) on y 64: the camera sees its surface at 64 + 4/9.
        let surface = 64.0 + 4.0 / 9.0;
        let fluid = |b: [i32; 3]| (b[1] == 64).then_some((Fluid::Lava, 4.0 / 9.0));
        let fog = |y: f64, pitch: f32| {
            let mut camera = crate::camera::Camera::default();
            camera.set_rotation(0.0, pitch);
            let near = camera.near_plane(70.0, 1600.0, 900.0);
            camera_fog_type([0.5, y, 0.5], &near, fluid, |_| false)
        };
        // Looking level, the near plane reaches tan(35 degrees) * 0.05 = 0.035 below the eye.
        assert_eq!(fog(surface + 0.02, 0.0), FogType::Lava);
        assert_eq!(fog(surface + 0.05, 0.0), FogType::Atmospheric);
        // The eye itself is not tested: looking up, the whole plane is above it.
        assert_eq!(fog(surface - 0.01, -90.0), FogType::Atmospheric);
    }
    #[test]
    fn boss_world_fog_closes_in() {
        // FogRenderer.setupFog under a createWorldFog boss bar (render distance 12 chunks):
        // start = rd * 0.05, end = min(rd, 192) * 0.5.
        let sky = Sky::default();
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let mut input = inputs(&sky);
        input.boss_world_fog = true;
        let fog = setup_fog(&tables, &FogState::default(), &input);
        assert!((fog.environmental_start - 9.6).abs() < 1e-4);
        assert_eq!(fog.environmental_end, 96.0);
        assert_eq!((fog.sky_end, fog.cloud_end), (96.0, 96.0));
        // Under water the water fog applies instead.
        input.fog_type = FogType::Water;
        let water = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(water.environmental_start, -8.0);
    }
    #[test]
    fn fog_off_clears_the_nether_fog_too() {
        // The Nether's DimensionSpecialEffects.isFoggyAt gives 9.6..96 at 12 chunks;
        // the Fog option still clears it.
        let nether = Sky {
            foggy: true,
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let mut input = inputs(&nether);
        input.skybox = false;
        let mut fog = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(fog.environmental_start, 9.6);
        assert_eq!(fog.environmental_end, 96.0);
        clear_distance_fog(&mut fog, &input);
        assert!(fog.environmental_start >= 1e9 && fog.render_distance_start >= 1e9);
    }
    #[test]
    fn fog_off_keeps_fluid_and_effect_fog() {
        let sky = Sky {
            fog_start: 10.0,
            fog_end: 96.0,
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let kept = |input: &FogInputs| {
            let mut fog = setup_fog(&tables, &FogState::default(), input);
            let before = fog;
            clear_distance_fog(&mut fog, input);
            fog == before
        };
        for fog_type in [FogType::Lava, FogType::PowderSnow, FogType::Water] {
            let mut input = inputs(&sky);
            input.fog_type = fog_type;
            assert!(kept(&input), "{fog_type:?}");
        }
        let mut input = inputs(&sky);
        input.blindness = Some((100, false));
        assert!(kept(&input));
        let mut input = inputs(&sky);
        input.darkness = Some(0.5);
        assert!(kept(&input));
        let mut input = inputs(&sky);
        input.boss_world_fog = true;
        assert!(kept(&input));
    }
    #[test]
    fn boss_darkening_dims_fog_color() {
        // FogRenderer.computeFogColor: lerp toward 70/60/60% of each channel.
        let sky = Sky {
            fog_color: [1.0, 1.0, 1.0],
            sky_color: [1.0, 1.0, 1.0],
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let mut input = inputs(&sky);
        input.skybox = false;
        input.darken_world = 1.0;
        let fog = setup_fog(&tables, &FogState::default(), &input);
        assert!((fog.color[0] - 0.7).abs() < 1.0e-5);
        assert!((fog.color[1] - 0.6).abs() < 1.0e-5);
        assert!((fog.color[2] - 0.6).abs() < 1.0e-5);
    }
    #[test]
    fn void_darkness_starts_32_above_the_floor() {
        let sky = Sky {
            fog_end: 1024.0,
            fog_color: [0.5; 3],
            sky_color: [0.5; 3],
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let mut input = inputs(&sky);
        // The End's floor is y 0: y 16 is halfway into the darkness.
        input.min_y = 0;
        input.camera_y = 16.0;
        let fog = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(fog.color[0], 0.5 * 0.25);
        input.camera_y = 32.0;
        assert_eq!(
            setup_fog(&tables, &FogState::default(), &input).color[0],
            0.5
        );
    }
    #[test]
    fn render_distance_fog_span() {
        let sky = Sky {
            fog_end: 1024.0,
            fog_color: [0.5; 3],
            sky_color: [0.5; 3],
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let fog = setup_fog(&tables, &FogState::default(), &inputs(&sky));
        // 12 chunks = 192 blocks, span clamp(19.2, 4, 64); FOG_TERRAIN and FOG_SKY.
        assert!((fog.render_distance_start - (192.0 - 19.2)).abs() < 1e-4);
        assert_eq!(fog.render_distance_end, 192.0);
        assert_eq!(fog.environmental_start, 192.0 - 19.2);
        assert_eq!(fog.environmental_end, 192.0);
        assert_eq!(fog.sky_end, 192.0);
    }
    #[test]
    fn distant_atmosphere_extends_without_extending_environmental_overrides() {
        let sky = Sky {
            fog_end: 1024.,
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.],
        };
        let mut input = inputs(&sky);
        input.render_distance_chunks = 1024;
        input.distant_terrain = true;
        let fog = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(fog.environmental_end, 16384.);
        input.fog_type = FogType::Water;
        assert_eq!(
            setup_fog(&tables, &FogState::default(), &input).environmental_end,
            24.
        );
        input.fog_type = FogType::Atmospheric;
        input.darkness = Some(1.);
        assert_eq!(
            setup_fog(&tables, &FogState::default(), &input).environmental_end,
            15.
        );
        input.darkness = None;
        input.boss_world_fog = true;
        assert_eq!(
            setup_fog(&tables, &FogState::default(), &input).environmental_end,
            96.
        );
    }
    #[test]
    fn cloud_fog_ends_at_the_cloud_distance() {
        let sky = Sky {
            fog_end: 1024.0,
            cloud_fog_end: 2048.0,
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let mut input = inputs(&sky);
        input.render_distance_chunks = 2;
        input.cloud_range_chunks = 64;
        assert_eq!(
            setup_fog(&tables, &FogState::default(), &input).cloud_end,
            1024.0
        );
        input.cloud_range_chunks = 128;
        assert_eq!(
            setup_fog(&tables, &FogState::default(), &input).cloud_end,
            2048.0
        );
    }
    #[test]
    fn water_vision_ramps() {
        let mut s = FogState::default();
        for _ in 0..100 {
            s.tick(true);
        }
        assert!((s.water_vision(true) - 0.6).abs() < 1e-6);
        for _ in 0..500 {
            s.tick(true);
        }
        assert_eq!(s.water_vision(true), 1.0);
        assert_eq!(s.water_vision(false), 0.0);
    }
    #[test]
    fn clear_water_sees_as_far_as_after_thirty_seconds_under_water() {
        let sky = Sky::default();
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let mut input = inputs(&sky);
        input.fog_type = FogType::Water;
        // Just in: vanilla's water vision is 0, so the fog ends at a quarter of 96 blocks.
        let mut state = FogState::default();
        state.tick(true);
        let first = setup_fog(&tables, &state, &input);
        assert_eq!(first.environmental_end, 24.0);
        for _ in 0..600 {
            state.tick(true);
        }
        let settled = setup_fog(&tables, &state, &input);
        assert_eq!(settled.environmental_end, 96.0);
        input.full_water_vision = true;
        let mut fresh = FogState::default();
        fresh.tick(true);
        let clear = setup_fog(&tables, &fresh, &input);
        assert_eq!(clear.environmental_end, settled.environmental_end);
        assert_eq!(clear.color, settled.color);
    }
    #[test]
    fn rain_fog_pulls_fog_in() {
        let sky = Sky {
            fog_end: 1024.0,
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let state = FogState {
            rain_fog_multiplier: 1.0,
            ..FogState::default()
        };
        let fog = setup_fog(&tables, &state, &inputs(&sky));
        // 1.21.5 has no rain fog distances: the range is unchanged, the colour darkens.
        assert_eq!(
            (fog.environmental_start, fog.environmental_end),
            (172.8, 192.0)
        );
    }
    #[test]
    fn fog_type_colors_match_compute_fog_color() {
        let sky = Sky::default();
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let mut input = inputs(&sky);
        input.fog_type = FogType::Lava;
        let lava = setup_fog(&tables, &FogState::default(), &input).color;
        assert_eq!(&lava[..3], &[0.6, 0.1, 0.0]);
        input.fog_type = FogType::PowderSnow;
        let snow = setup_fog(&tables, &FogState::default(), &input).color;
        assert_eq!(&snow[..3], &[0.623, 0.734, 0.785]);
        // Lava under Fire Resistance / spectator and powder snow in spectator mode.
        input.fog_type = FogType::Lava;
        input.fire_resistance = true;
        let fire = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(
            (fire.environmental_start, fire.environmental_end),
            (0.0, 5.0)
        );
        input.fire_resistance = false;
        input.spectator = true;
        let spectator = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(
            (spectator.environmental_start, spectator.environmental_end),
            (-8.0, 96.0)
        );
        input.fog_type = FogType::PowderSnow;
        let snow_spectator = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(
            (
                snow_spectator.environmental_start,
                snow_spectator.environmental_end
            ),
            (-8.0, 96.0)
        );
    }
    #[test]
    fn render_distance_blend_and_weather_order_match_compute_fog_color() {
        // Clear biome fog is black, sky colour white, 8 chunks: mix = 1 - (0.4375)^0.25.
        let sky = Sky {
            fog_color: [0.0; 3],
            sky_color: [1.0; 3],
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let mut input = inputs(&sky);
        input.render_distance_chunks = 8;
        let mix = 1.0 - 0.4375f64.powf(0.25) as f32;
        let clear = setup_fog(&tables, &FogState::default(), &input);
        for c in &clear.color[..3] {
            assert!((*c - mix).abs() < 1e-5, "{:?}", clear.color);
        }
        // Weather multiplies the fog colour after the sky mix; the sky colour
        // (from ClientLevel.getSkyColor) is not darkened a second time.
        input.rain = 1.0;
        let rain = setup_fog(&tables, &FogState::default(), &input);
        assert!((rain.color[0] - mix * 0.5).abs() < 1e-5, "{:?}", rain.color);
        assert!((rain.color[1] - mix * 0.5).abs() < 1e-5);
        assert!((rain.color[2] - mix * 0.6).abs() < 1e-5);
        input.thunder = 0.4;
        let storm = setup_fog(&tables, &FogState::default(), &input);
        let m = 1.0 - 0.4 * 0.5;
        assert!((storm.color[0] - mix * 0.5 * m).abs() < 1e-5);
        assert!((storm.color[2] - mix * 0.6 * m).abs() < 1e-5);
        // The fog range is the 1.21.5 render-distance span, unchanged by weather.
        assert_eq!(
            (storm.environmental_start, storm.environmental_end),
            (128.0 - 12.8, 128.0)
        );
    }
    #[test]
    fn sunrise_tint_is_by_view_direction_before_sky_mix_and_weather() {
        // Mth.sin(0) = 0 -> sun_x = 1; looking +X (0.5) with alpha 0.5 -> t = 0.25.
        let sky = Sky {
            fog_color: [0.0; 3],
            sky_color: [0.0; 3],
            sunrise_color: [1.0, 0.0, 0.0, 0.5],
            sun_angle_radians: 0.0,
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let mut input = inputs(&sky);
        input.render_distance_chunks = 32; // mix = 0, isolate the sunrise tint
        input.forward = [0.5, 0.0, 0.0];
        let fog = setup_fog(&tables, &FogState::default(), &input);
        assert!((fog.color[0] - 0.25).abs() < 1e-6, "{:?}", fog.color);
        assert_eq!(fog.color[1], 0.0);
        input.forward = [-0.5, 0.0, 0.0];
        let away = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(away.color[0], 0.0);
        input.forward = [0.5, 0.0, 0.0];
        input.rain = 1.0;
        let rainy = setup_fog(&tables, &FogState::default(), &input);
        assert!((rainy.color[0] - 0.125).abs() < 1e-6, "{:?}", rainy.color);
    }
    #[test]
    fn blindness_and_darkness_void_darkness_and_ranges_match() {
        let sky = Sky {
            fog_color: [1.0; 3],
            sky_color: [1.0; 3],
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        // Blindness for more than 19 ticks: void darkness 0 (black fog), terrain 1.25..5,
        // sky 0..4.
        let mut input = inputs(&sky);
        input.blindness = Some((100, false));
        let fog = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(&fog.color[..3], &[0.0, 0.0, 0.0]);
        assert_eq!(
            (fog.environmental_start, fog.environmental_end, fog.sky_end),
            (1.25, 5.0, 4.0)
        );
        // Near the end (duration 10): distance lerps (5-rd) by 10/20 around rd=192 -> 98.5;
        // void darkness 1 - 10/20 = 0.5, squared into the colour.
        input.blindness = Some((10, false));
        let ending = setup_fog(&tables, &FogState::default(), &input);
        assert!((ending.environmental_end - 98.5).abs() < 1e-4);
        assert!((ending.environmental_start - 98.5 * 0.25).abs() < 1e-4);
        assert!((ending.sky_end - 98.5 * 0.8).abs() < 1e-4);
        assert!((ending.color[0] - 0.25).abs() < 1e-5, "{:?}", ending.color);
        // Infinite blindness behaves like duration >= 19: distance 5, colour black.
        input.blindness = Some((-1, true));
        let infinite = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(infinite.environmental_end, 5.0);
        assert_eq!(infinite.color[0], 0.0);
        // Darkness: distance lerp(blend, rd, 15); void darkness 1 - blend.
        input.blindness = None;
        input.darkness = Some(0.5);
        let dark = setup_fog(&tables, &FogState::default(), &input);
        assert!((dark.environmental_end - 103.5).abs() < 1e-4);
        assert!((dark.environmental_start - 103.5 * 0.75).abs() < 1e-4);
        assert!((dark.sky_end - 103.5).abs() < 1e-4);
        assert!((dark.color[0] - 0.25).abs() < 1e-5, "{:?}", dark.color);
        input.darkness = Some(1.0);
        let full = setup_fog(&tables, &FogState::default(), &input);
        assert_eq!(full.environmental_end, 15.0);
        assert_eq!(full.color[0], 0.0);
    }
    #[test]
    fn water_fog_clamps_to_render_distance_and_closer_tag_scales() {
        let sky = Sky::default();
        let tables = FogTables {
            water_fog_end: vec![1.0, 0.85],
        };
        let mut input = inputs(&sky);
        input.fog_type = FogType::Water;
        input.water_fog_color = [0.1, 0.2, 0.4];
        let mut state = FogState::default();
        for _ in 0..600 {
            state.tick(true);
        }
        let normal = setup_fog(&tables, &state, &input);
        assert_eq!(normal.environmental_end, 96.0);
        assert_eq!(normal.sky_end, 96.0);
        input.biome = 1;
        let closer = setup_fog(&tables, &state, &input);
        assert!((closer.environmental_end - 81.6).abs() < 1e-4);
        // Render distance 4 chunks = 64 blocks clamps both.
        input.render_distance_chunks = 4;
        let clamped = setup_fog(&tables, &state, &input);
        assert_eq!(clamped.environmental_end, 64.0);
        assert_eq!(clamped.sky_end, 64.0);
    }
    #[test]
    fn fog_tables_load_the_closer_water_fog_tag() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client/1.21.5");
        if !root
            .join("data/minecraft/tags/worldgen/biome/has_closer_water_fog.json")
            .exists()
        {
            return;
        }
        let biomes = Biomes::load(&root).unwrap();
        let tables = FogTables::load(&root, &biomes);
        let factor = |id: &str| tables.water_fog_end[biomes.id(id) as usize];
        assert_eq!(factor("minecraft:swamp"), 0.85);
        assert_eq!(factor("minecraft:mangrove_swamp"), 0.85);
        assert_eq!(factor("minecraft:plains"), 1.0);
    }
    #[test]
    fn flicker_decays_like_light_texture_tick() {
        let mut state = FogState {
            block_light_flicker: 1.0,
            ..FogState::default()
        };
        state.tick_flicker();
        // (1 + delta) * 0.9, with delta in (-0.1, 0.1).
        assert!(state.block_light_flicker > 0.81 && state.block_light_flicker < 0.99);
        assert!(state.block_light_flicker.is_finite());
    }
    /// At half a day `Level.getSunAngle` is `0.5F * TAU` = pi, where
    /// 1.21.5's `Mth.sin` (sine table) is +1.2e-16 (positive), while
    /// `f32::sin(PI)` is negative. `FogRenderer.computeFogColor` picks the
    /// sunrise side with that sign, so looking toward -X gets the sunrise tint.
    #[test]
    fn sunrise_fog_uses_mth_sin_at_pi() {
        let sky = Sky {
            fog_color: [0.0, 0.0, 0.0],
            sky_color: [0.0, 0.0, 0.0],
            sunrise_color: [1.0, 0.0, 0.0, 1.0],
            sun_angle: 180.0,
            sun_angle_radians: std::f32::consts::PI,
            ..Sky::default()
        };
        let tables = FogTables {
            water_fog_end: vec![1.0],
        };
        let mut input = inputs(&sky);
        input.forward = [-1.0, 0.0, 0.0];
        let toward = setup_fog(&tables, &FogState::default(), &input);
        input.forward = [1.0, 0.0, 0.0];
        let away = setup_fog(&tables, &FogState::default(), &input);
        assert!(toward.color[0] > 0.0, "{:?}", toward.color);
        assert_eq!(away.color[0], 0.0, "{:?}", away.color);
    }
}
