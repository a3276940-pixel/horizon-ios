//! Data-driven environment attributes sampled from the pinned timelines
//! (`KeyframeTrackSampler`, `EasingType`): sky/fog colours, sky light factor,
//! celestial angles and star brightness for the overworld day cycle.
use crate::Result;
use serde_json::Value;
use std::{collections::HashMap, fs, path::Path};

#[derive(Clone, Copy, Debug)]
enum Easing {
    Linear,
    Constant,
    Bezier([f32; 4]),
}
impl Easing {
    fn apply(self, x: f32) -> f32 {
        match self {
            Self::Linear => x,
            Self::Constant => 0.0,
            Self::Bezier([x1, y1, x2, y2]) => {
                let curve =
                    |c1: f32, c2: f32| (3.0 * c1 - 3.0 * c2 + 1.0, -6.0 * c1 + 3.0 * c2, 3.0 * c1);
                let (ax, bx, cx) = curve(x1, x2);
                let (ay, by, cy) = curve(y1, y2);
                let sample = |(a, b, c): (f32, f32, f32), t: f32| ((a * t + b) * t + c) * t;
                let gradient = |t: f32| (3.0 * ax * t + 2.0 * bx) * t + cx;
                let mut t = x;
                let mut solved = false;
                for _ in 0..4 {
                    let error = sample((ax, bx, cx), t) - x;
                    if error.abs() < 1e-5 {
                        solved = true;
                        break;
                    }
                    let g = gradient(t);
                    if g < 1e-5 {
                        break;
                    }
                    t -= (error / g).clamp(-0.25, 0.25);
                }
                if !solved {
                    let (mut t0, mut t1) = (0.0f32, 1.0f32);
                    while t0 < t1 {
                        let error = sample((ax, bx, cx), t) - x;
                        if error.abs() < 1e-5 {
                            break;
                        }
                        if error < 0.0 {
                            t0 = t;
                        } else {
                            t1 = t;
                        }
                        let next = (t0 + t1) / 2.0;
                        if next == t {
                            break;
                        }
                        t = next;
                    }
                }
                sample((ay, by, cy), t)
            }
        }
    }
}
#[derive(Clone, Debug)]
struct Track {
    keyframes: Vec<(i64, [f32; 4])>,
    easing: Easing,
    multiply: bool,
}
fn parse_value(v: &Value) -> Option<[f32; 4]> {
    match v {
        Value::Number(n) => n.as_f64().map(|f| [f as f32, 0.0, 0.0, 0.0]),
        Value::Bool(b) => Some([f32::from(u8::from(*b)), 0.0, 0.0, 0.0]),
        Value::String(s) => {
            let hex = s.trim_start_matches('#');
            let c = u32::from_str_radix(hex, 16).ok()?;
            let f = |shift: u32| (c >> shift & 255) as f32 / 255.0;
            Some(if hex.len() == 8 {
                [f(16), f(8), f(0), f(24)]
            } else {
                [f(16), f(8), f(0), 1.0]
            })
        }
        _ => None,
    }
}
impl Track {
    fn sample(&self, ticks: i64, period: i64) -> [f32; 4] {
        let k = &self.keyframes;
        if k.len() == 1 {
            return k[0].1;
        }
        let t = ticks.rem_euclid(period);
        let (first, last) = (k[0], k[k.len() - 1]);
        let mut segments = vec![(last.1, last.0 - period, first.1, first.0)];
        for pair in k.windows(2) {
            segments.push((pair[0].1, pair[0].0, pair[1].1, pair[1].0));
        }
        segments.push((last.1, last.0, first.1, first.0 + period));
        let segment = segments
            .iter()
            .find(|s| t < s.3)
            .copied()
            .unwrap_or(segments[segments.len() - 1]);
        let (from, from_t, to, to_t) = segment;
        if t <= from_t {
            return from;
        }
        if t >= to_t {
            return to;
        }
        let alpha = self
            .easing
            .apply((t - from_t) as f32 / (to_t - from_t) as f32);
        std::array::from_fn(|i| from[i] + (to[i] - from[i]) * alpha)
    }
}
pub struct Environment {
    period: i64,
    tracks: HashMap<String, Track>,
    base: HashMap<String, [f32; 4]>,
    /// 1.21.5 has no timelines: its sky is computed (see [`Legacy`]).
    legacy: Option<Legacy>,
    /// `DimensionType.ambient_light`.
    ambient_light: f32,
    /// `DimensionSpecialEffects.forceBrightLightmap()`.
    force_bright_lightmap: bool,
    /// `DimensionSpecialEffects.isFoggyAt(...)`.
    foggy: bool,
}

/// 1.21.5's DimensionSpecialEffects of a dimension type (`effects`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Effects {
    Overworld,
    Nether,
    End,
}

/// 1.21.5's sky: `DimensionType.timeOfDay`, ClientLevel's getSkyColor, getStarBrightness,
/// getCloudColor and getSkyDarken, DimensionSpecialEffects' sunrise and brightness-dependent
/// fog colour, FogRenderer's weather darkening.
#[derive(Clone, Copy, Debug)]
struct Legacy {
    effects: Effects,
    fixed_time: Option<i64>,
}

const TAU: f32 = (std::f64::consts::PI * 2.0) as f32;

impl Legacy {
    /// `DimensionType.timeOfDay`.
    fn time_of_day(&self, day_time: i64) -> f32 {
        let d = self.fixed_time.unwrap_or(day_time) as f64 / 24000.0 - 0.25;
        let d = d - d.floor();
        let e = 0.5 - (d * std::f64::consts::PI).cos() / 2.0;
        (d * 2.0 + e) as f32 / 3.0
    }
}

fn cos(f: f32) -> f32 {
    horizon_core::geometry::trig::float::cos(f)
}

/// ARGB in 8-bit channels, as 1.21.5 keeps sky and cloud colours.
fn channel(v: f32) -> i32 {
    (v * 255.0).floor() as i32
}
fn rgb8(c: [f32; 3]) -> [i32; 3] {
    c.map(|v| (v * 255.0).round() as i32)
}
fn float3(c: [i32; 3]) -> [f32; 3] {
    c.map(|v| v as f32 / 255.0)
}
/// `ARGB.greyscale`.
fn greyscale(c: [i32; 3]) -> [i32; 3] {
    let g = (c[0] as f32 * 0.3 + c[1] as f32 * 0.59 + c[2] as f32 * 0.11) as i32;
    [g; 3]
}
/// `ARGB.scaleRGB`.
fn scale_rgb(c: [i32; 3], f: f32) -> [i32; 3] {
    c.map(|v| ((v as f32 * f) as i32).clamp(0, 255))
}
/// `ARGB.lerp` (`Mth.lerpInt` per channel).
fn lerp_rgb(t: f32, a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    std::array::from_fn(|i| a[i] + (t * (b[i] - a[i]) as f32).floor() as i32)
}
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Sky {
    pub sky_color: [f32; 3],
    pub fog_color: [f32; 3],
    pub sky_light_factor: f32,
    /// 1.21.5 `ClientLevel.getSkyDarken(1.0F)` (the legacy sky path); zero when not
    /// computed, in which case the lightmap falls back to `sky_light_factor`.
    #[serde(default)]
    pub sky_darken: f32,
    /// 1.21.5 `ClientLevel.getSkyFlashTime() > 0`.
    #[serde(default)]
    pub sky_flash: bool,
    /// `DimensionType.ambient_light`.
    #[serde(default)]
    pub ambient_light: f32,
    /// `DimensionSpecialEffects.forceBrightLightmap()` (the End).
    #[serde(default)]
    pub force_bright_lightmap: bool,
    /// `DimensionSpecialEffects.isFoggyAt(...)` (the Nether).
    #[serde(default)]
    pub foggy: bool,
    /// 1.21.5's biome fog colour before `FogRenderer.computeFogColor` applies rain and
    /// thunder; `fog_color` carries the weather-darkened result.
    #[serde(default)]
    pub fog_color_clear: [f32; 3],
    pub sky_light_color: [f32; 3],
    pub block_light_tint: [f32; 3],
    pub ambient_light_color: [f32; 3],
    pub sun_angle: f32,
    /// `Level.getSunAngle(1.0F)`: 1.21.5's sun angle in radians, `timeOfDay * 6.2831855F` in float
    /// (`sun_angle` is degrees, which would round twice).
    #[serde(default)]
    pub sun_angle_radians: f32,
    pub moon_angle: f32,
    pub star_angle: f32,
    pub star_brightness: f32,
    pub sunrise_color: [f32; 4],
    pub cloud_color: [f32; 4],
    /// `gameplay/sky_light_level`, the server-side sky darkening.
    pub sky_light_level: f32,
    /// 1.21.5: (the daylight factor, getSkyDarken before weather), for [`apply_weather`].
    pub legacy: Option<(f32, f32)>,
    /// Environmental fog (`visual/fog_start_distance` / `fog_end_distance`).
    pub fog_start: f32,
    pub fog_end: f32,
    /// `visual/cloud_fog_end_distance`.
    pub cloud_fog_end: f32,
    /// `visual/cloud_height`.
    pub cloud_height: f32,
}
impl Sky {
    /// `ClientLevel.getSkyDarken(1.0F)` for 1.21.5's lightmap. Falls back to the timeline
    /// attribute (or a fixture's `sky_light_factor`) when `sky_darken` was not sampled.
    pub fn lightmap_sky_darken(&self) -> f32 {
        if self.sky_darken > 0.0 {
            self.sky_darken
        } else {
            self.sky_light_factor
        }
    }
    /// `ClientLevel.getSkyFlashTime() > 0` for 1.21.5's lightmap. Horizon's lightning
    /// flash raises `sky_light_factor` to 1 without changing the sky darken.
    pub fn lightmap_sky_flash(&self) -> bool {
        self.sky_flash || (self.sky_darken > 0.0 && self.sky_light_factor > self.sky_darken)
    }
}
impl Environment {
    pub fn load(root: &Path) -> Result<Self> {
        Self::load_dimension(root, "overworld", true)
    }
    /// A dimension's base attributes, optionally driven by the day timeline.
    pub fn load_dimension(root: &Path, dimension: &str, day_cycle: bool) -> Result<Self> {
        let dimension: Value = serde_json::from_slice(&fs::read(
            root.join(format!("data/minecraft/dimension_type/{dimension}.json")),
        )?)?;
        let day = root.join("data/minecraft/timeline/day.json");
        let effects = match dimension["effects"].as_str() {
            Some("minecraft:the_nether") => Effects::Nether,
            Some("minecraft:the_end") => Effects::End,
            _ => Effects::Overworld,
        };
        let legacy = (!day.exists() && dimension.get("attributes").is_none()).then(|| Legacy {
            effects,
            fixed_time: dimension["fixed_time"].as_i64(),
        });
        let timeline: Value = if day_cycle && legacy.is_none() {
            serde_json::from_slice(&fs::read(day)?)?
        } else {
            serde_json::json!({"period_ticks": 24000, "tracks": {}})
        };
        let mut tracks = HashMap::new();
        for (name, track) in timeline["tracks"].as_object().ok_or("invalid timeline")? {
            let easing = match &track["ease"] {
                Value::String(s) if s == "constant" => Easing::Constant,
                Value::Object(o) => match o.get("cubic_bezier").and_then(Value::as_array) {
                    Some(a) if a.len() == 4 => {
                        Easing::Bezier(std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0) as f32))
                    }
                    _ => Easing::Linear,
                },
                _ => Easing::Linear,
            };
            let keyframes: Vec<_> = track["keyframes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|k| Some((k["ticks"].as_i64()?, parse_value(&k["value"])?)))
                .collect();
            if keyframes.is_empty() {
                continue;
            }
            tracks.insert(
                name.clone(),
                Track {
                    keyframes,
                    easing,
                    multiply: track["modifier"].as_str() == Some("multiply"),
                },
            );
        }
        let mut base: HashMap<String, [f32; 4]> = [
            ("minecraft:visual/block_light_tint", "#ffd88c"),
            ("minecraft:visual/sky_light_color", "#ffffff"),
            ("minecraft:visual/ambient_light_color", "#000000"),
        ]
        .into_iter()
        .filter_map(|(k, v)| Some((k.to_owned(), parse_value(&Value::String(v.into()))?)))
        .collect();
        base.insert(
            "minecraft:visual/sky_light_factor".into(),
            [1.0, 0.0, 0.0, 0.0],
        );
        // Sky light level in light levels (the timeline multiplies it).
        base.insert(
            "minecraft:gameplay/sky_light_level".into(),
            [15.0, 0.0, 0.0, 0.0],
        );
        for (k, v) in dimension["attributes"].as_object().into_iter().flatten() {
            if let Some(v) = parse_value(v) {
                base.insert(k.clone(), v);
            }
        }
        Ok(Self {
            period: timeline["period_ticks"].as_i64().unwrap_or(24000),
            tracks,
            base,
            legacy,
            ambient_light: dimension["ambient_light"].as_f64().unwrap_or(0.0) as f32,
            force_bright_lightmap: effects == Effects::End,
            foggy: effects == Effects::Nether,
        })
    }
    /// 1.21.5's clear-weather sky (rain and thunder: [`apply_weather`]).
    fn sample_legacy(
        &self,
        legacy: &Legacy,
        ticks: i64,
        biome_sky: Option<[f32; 3]>,
        biome_fog: Option<[f32; 3]>,
    ) -> Sky {
        let t = legacy.time_of_day(ticks);
        let c = cos(t * TAU);
        let day = (c * 2.0 + 0.5).clamp(0.0, 1.0);
        let sky = biome_sky.unwrap_or_else(|| self.base_rgb("minecraft:visual/sky_color"));
        let sky = sky.map(|v| channel(v * day) as f32 / 255.0);
        let fog = biome_fog.unwrap_or_else(|| self.base_rgb("minecraft:visual/fog_color"));
        let fog = match legacy.effects {
            Effects::Overworld => [
                fog[0] * (day * 0.94 + 0.06),
                fog[1] * (day * 0.94 + 0.06),
                fog[2] * (day * 0.91 + 0.09),
            ],
            Effects::Nether => fog,
            Effects::End => fog.map(|v| v * 0.15),
        };
        let star = (1.0 - (c * 2.0 + 0.25)).clamp(0.0, 1.0);
        let darken = 1.0 - (1.0 - (c * 2.0 + 0.2)).clamp(0.0, 1.0);
        let sunrise = if legacy.effects == Effects::Overworld && (-0.4..=0.4).contains(&c) {
            let f = c / 0.4 * 0.5 + 0.5;
            let a = 1.0
                - (1.0 - horizon_core::geometry::trig::float::sin(f * std::f32::consts::PI)) * 0.99;
            let q = |v: f32| channel(v) as f32 / 255.0;
            [q(f * 0.3 + 0.7), q(f * f * 0.7 + 0.2), q(0.2), q(a * a)]
        } else {
            [0.0; 4]
        };
        let cloud = [day * 0.9 + 0.1, day * 0.9 + 0.1, day * 0.85 + 0.15]
            .map(|v| channel(v) as f32 / 255.0);
        Sky {
            sky_color: sky,
            fog_color: fog,
            sky_light_factor: darken * 0.8 + 0.2,
            sky_darken: darken * 0.8 + 0.2,
            sky_flash: false,
            ambient_light: self.ambient_light,
            force_bright_lightmap: self.force_bright_lightmap,
            foggy: self.foggy,
            fog_color_clear: fog,
            sky_light_color: [1.0; 3],
            block_light_tint: [1.0, 0.847, 0.549],
            ambient_light_color: [0.0; 3],
            sun_angle: t * 360.0,
            sun_angle_radians: t * TAU,
            moon_angle: t * 360.0,
            star_angle: t * 360.0,
            star_brightness: star * star * 0.5,
            sunrise_color: sunrise,
            cloud_color: [cloud[0], cloud[1], cloud[2], 1.0],
            // CloudRenderer: the effects' cloud level 192 and its 0.33 offset.
            cloud_height: 192.33,
            sky_light_level: 1.0,
            legacy: Some((day, darken)),
            fog_start: 0.0,
            fog_end: 1024.0,
            cloud_fog_end: 2048.0,
        }
    }
    fn value(&self, name: &str, base: [f32; 4], ticks: i64) -> [f32; 4] {
        match self.tracks.get(name) {
            Some(track) => {
                let v = track.sample(ticks, self.period);
                if track.multiply {
                    std::array::from_fn(|i| base[i] * v[i])
                } else {
                    v
                }
            }
            None => base,
        }
    }
    fn base(&self, name: &str) -> [f32; 4] {
        self.base.get(name).copied().unwrap_or([0.0, 0.0, 0.0, 1.0])
    }
    /// The dimension's value of an RGB attribute (what biomes without it keep).
    pub fn base_rgb(&self, name: &str) -> [f32; 3] {
        let b = self.base(name);
        [b[0], b[1], b[2]]
    }
    /// Sky state for a time of day, with the biomes' (blended) sky and fog
    /// colours as base values.
    pub fn sample(
        &self,
        ticks: i64,
        biome_sky: Option<[f32; 3]>,
        biome_fog: Option<[f32; 3]>,
    ) -> Sky {
        if let Some(legacy) = &self.legacy {
            return self.sample_legacy(legacy, ticks, biome_sky, biome_fog);
        }
        let rgb = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
        let v = |name: &str, base: [f32; 4]| self.value(name, base, ticks);
        let three = |a: [f32; 4]| [a[0], a[1], a[2]];
        let scalar = |name: &str| {
            let b = self.base(name);
            let b = if self.base.contains_key(name) {
                b
            } else {
                [1.0, 0.0, 0.0, 0.0]
            };
            let t = self.tracks.get(name);
            match t {
                Some(t) if t.multiply => b[0] * t.sample(ticks, self.period)[0],
                Some(t) => t.sample(ticks, self.period)[0],
                None => b[0],
            }
        };
        let angle = |name: &str| {
            self.tracks
                .get(name)
                .map_or(0.0, |t| t.sample(ticks, self.period)[0])
        };
        Sky {
            sky_color: three(v(
                "minecraft:visual/sky_color",
                biome_sky.map_or_else(|| self.base("minecraft:visual/sky_color"), rgb),
            )),
            fog_color: three(v(
                "minecraft:visual/fog_color",
                biome_fog.map_or_else(|| self.base("minecraft:visual/fog_color"), rgb),
            )),
            sky_light_factor: scalar("minecraft:visual/sky_light_factor"),
            sky_darken: 0.0,
            sky_flash: false,
            ambient_light: self.ambient_light,
            force_bright_lightmap: self.force_bright_lightmap,
            foggy: self.foggy,
            fog_color_clear: three(v(
                "minecraft:visual/fog_color",
                biome_fog.map_or_else(|| self.base("minecraft:visual/fog_color"), rgb),
            )),
            sky_light_color: three(v(
                "minecraft:visual/sky_light_color",
                self.base("minecraft:visual/sky_light_color"),
            )),
            block_light_tint: three(self.base("minecraft:visual/block_light_tint")),
            ambient_light_color: three(self.base("minecraft:visual/ambient_light_color")),
            sun_angle: angle("minecraft:visual/sun_angle"),
            sun_angle_radians: angle("minecraft:visual/sun_angle")
                * horizon_core::geometry::trig::DEG_TO_RAD,
            moon_angle: angle("minecraft:visual/moon_angle"),
            star_angle: angle("minecraft:visual/star_angle"),
            star_brightness: angle("minecraft:visual/star_brightness"),
            sunrise_color: self
                .tracks
                .get("minecraft:visual/sunrise_sunset_color")
                .map_or([0.0; 4], |t| t.sample(ticks, self.period)),
            cloud_color: v(
                "minecraft:visual/cloud_color",
                self.base
                    .get("minecraft:visual/cloud_color")
                    .copied()
                    .unwrap_or([0.0; 4]),
            ),
            sky_light_level: scalar("minecraft:gameplay/sky_light_level") / 15.0,
            legacy: None,
            fog_start: self
                .base
                .get("minecraft:visual/fog_start_distance")
                .map_or(0.0, |v| v[0]),
            fog_end: self
                .base
                .get("minecraft:visual/fog_end_distance")
                .map_or(1024.0, |v| v[0]),
            cloud_fog_end: self
                .base
                .get("minecraft:visual/cloud_fog_end_distance")
                .map_or(2048.0, |v| v[0]),
            cloud_height: self
                .base
                .get("minecraft:visual/cloud_height")
                .map_or(crate::clouds::CLOUD_HEIGHT as f32, |v| v[0]),
        }
    }
}
/// WeatherAttributes: rain then thunder layers lerped by their levels
/// (rain counts only the part not covered by thunder).
pub fn apply_weather(sky: &mut Sky, rain: f32, thunder: f32) {
    if let Some((day, darken)) = sky.legacy {
        return apply_weather_legacy(sky, day, darken, rain, thunder);
    }
    let grey = |c: [f32; 3]| c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
    let lerp3 = |t: f32, a: [f32; 3], b: [f32; 3]| -> [f32; 3] {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
    };
    let lerp4 = |t: f32, a: [f32; 4], b: [f32; 4]| -> [f32; 4] {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
    };
    let lerp = |t: f32, a: f32, b: f32| a + (b - a) * t;
    // Vanilla stores these colours as 8-bit ARGB (`ARGB.colorFromFloat` floors).
    let q = |v: f32| (v * 255.0).floor() / 255.0;
    let night = [q(0.48), q(0.48), 1.0];
    // (level, sky gray (brightness, factor), fog multiplier, cloud gray, alpha, sunrise multiplier)
    let layers = [
        (
            rain - thunder,
            (0.6, 0.75),
            [q(0.5), q(0.5), q(0.6)],
            (0.24, 0.5),
            0.3125,
            [q(0.5), q(0.5), q(0.6)],
        ),
        (
            thunder,
            (0.24, 0.94),
            [q(0.25), q(0.25), q(0.3)],
            (0.095, 0.94),
            0.527_343_75,
            [q(0.25), q(0.25), q(0.3)],
        ),
    ];
    for (level, (sb, sf), fog, (cb, cf), alpha, sunrise) in layers {
        if level <= 0.0 {
            continue;
        }
        let g = grey(sky.sky_color) * sb;
        let target = lerp3(sf, sky.sky_color, [g; 3]);
        sky.sky_color = lerp3(level, sky.sky_color, target);
        let fogged = std::array::from_fn(|i| sky.fog_color[i] * fog[i]);
        sky.fog_color = lerp3(level, sky.fog_color, fogged);
        let cloud3 = [sky.cloud_color[0], sky.cloud_color[1], sky.cloud_color[2]];
        let g = grey(cloud3) * cb;
        let c = lerp3(cf, cloud3, [g; 3]);
        sky.cloud_color = lerp4(
            level,
            sky.cloud_color,
            [c[0], c[1], c[2], sky.cloud_color[3]],
        );
        // sky_light_level is a fraction of 15 here; the layer blends towards level 4.
        let target_level = lerp(alpha, sky.sky_light_level * 15.0, 4.0) / 15.0;
        sky.sky_light_level = lerp(level, sky.sky_light_level, target_level);
        sky.sky_light_color = lerp3(
            level,
            sky.sky_light_color,
            lerp3(q(alpha), sky.sky_light_color, night),
        );
        sky.sky_light_factor = lerp(
            level,
            sky.sky_light_factor,
            lerp(alpha, sky.sky_light_factor, 0.24),
        );
        sky.star_brightness = lerp(level, sky.star_brightness, 0.0);
        let s = sky.sunrise_color;
        sky.sunrise_color = lerp4(
            level,
            s,
            [
                s[0] * sunrise[0],
                s[1] * sunrise[1],
                s[2] * sunrise[2],
                s[3],
            ],
        );
    }
}

/// 1.21.5: getSkyColor's and getCloudColor's rain and thunder layers, FogRenderer's fog
/// darkening, getSkyDarken, and the stars fading with rain (SkyRenderer).
fn apply_weather_legacy(sky: &mut Sky, day: f32, darken: f32, rain: f32, thunder: f32) {
    let mut c = rgb8(sky.sky_color);
    if rain > 0.0 {
        c = lerp_rgb(rain * 0.75, c, scale_rgb(greyscale(c), 0.6));
    }
    if thunder > 0.0 {
        c = lerp_rgb(thunder * 0.75, c, scale_rgb(greyscale(c), 0.2));
    }
    sky.sky_color = float3(c);
    if rain > 0.0 {
        let (a, b) = (1.0 - rain * 0.5, 1.0 - rain * 0.4);
        sky.fog_color = [
            sky.fog_color[0] * a,
            sky.fog_color[1] * a,
            sky.fog_color[2] * b,
        ];
    }
    if thunder > 0.0 {
        let a = 1.0 - thunder * 0.5;
        sky.fog_color = sky.fog_color.map(|v| v * a);
    }
    let mut cloud = [255; 3];
    if rain > 0.0 {
        cloud = lerp_rgb(rain * 0.95, cloud, scale_rgb(greyscale(cloud), 0.6));
    }
    let m = [day * 0.9 + 0.1, day * 0.9 + 0.1, day * 0.85 + 0.15].map(channel);
    cloud = std::array::from_fn(|i| cloud[i] * m[i] / 255);
    if thunder > 0.0 {
        cloud = lerp_rgb(thunder * 0.95, cloud, scale_rgb(greyscale(cloud), 0.2));
    }
    let cloud = float3(cloud);
    sky.cloud_color = [cloud[0], cloud[1], cloud[2], 1.0];
    let darken = darken * (1.0 - rain * 5.0 / 16.0) * (1.0 - thunder * 5.0 / 16.0);
    sky.sky_light_factor = darken * 0.8 + 0.2;
    sky.sky_darken = sky.sky_light_factor;
    sky.star_brightness *= 1.0 - rain;
}

pub fn sky_darken(environment: &Environment, day_time: i64, rain: f32, thunder: f32) -> i32 {
    if let Some(legacy) = &environment.legacy {
        // 1.21.5 Level.updateSkyBrightness.
        let d0 = 1.0 - f64::from(rain * 5.0) / 16.0;
        let d1 = 1.0 - f64::from(thunder * 5.0) / 16.0;
        let c = f64::from(cos(legacy.time_of_day(day_time) * TAU));
        let d2 = 0.5 + 2.0 * c.clamp(-0.25, 0.25);
        return ((1.0 - d2 * d0 * d1) * 11.0) as i32;
    }
    let mut sky = environment.sample(day_time, None, None);
    apply_weather(&mut sky, rain, thunder);
    // Level.updateSkyBrightness: darkening from the sky light level.
    (15.0 - 15.0 * sky.sky_light_level).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overworld() -> Option<Environment> {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client/1.21.5");
        root.join("data/minecraft/timeline/day.json")
            .exists()
            .then(|| Environment::load(&root).unwrap())
    }

    #[test]
    fn dark_outside_follows_time_and_weather_levels() {
        let Some(env) = overworld() else {
            return;
        };
        let dark = |time, rain, thunder| sky_darken(&env, time, rain, thunder) >= 4;
        assert!(!dark(6000, 0.0, 0.0), "clear noon");
        assert!(!dark(6000, 1.0, 0.0), "rainy noon");
        assert!(dark(6000, 1.0, 1.0), "thunderstorm at noon");
        assert!(dark(18000, 0.0, 0.0), "clear midnight");
        assert!(!dark(1000, 0.0, 0.0), "clear morning");
    }
    #[test]
    fn dimension_flags_and_lightmap_sky_darken_match_1_21_5() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../.local/horizon-client/1.21.5");
        if !root
            .join("data/minecraft/dimension_type/the_end.json")
            .exists()
        {
            return;
        }
        let overworld = Environment::load_dimension(&root, "overworld", true).unwrap();
        let nether = Environment::load_dimension(&root, "the_nether", false).unwrap();
        let end = Environment::load_dimension(&root, "the_end", false).unwrap();

        let mut sky = overworld.sample(18000, Some([0.5; 3]), Some([0.4; 3]));
        assert_eq!(sky.ambient_light, 0.0);
        assert!(!sky.force_bright_lightmap);
        assert!(!sky.foggy);
        assert!(!sky.lightmap_sky_flash());
        assert_eq!(sky.sky_darken, sky.sky_light_factor);
        assert_eq!(sky.lightmap_sky_darken(), sky.sky_darken);
        // Lightning raises sky_light_factor to 1 in Horizon's sky; the lightmap sees the
        // flash flag while keeping the actual sky darken for SkyLightColor.
        let darken = sky.sky_darken;
        sky.sky_light_factor = 1.0;
        assert!(sky.lightmap_sky_flash());
        assert_eq!(sky.lightmap_sky_darken(), darken);

        // The fallback samples the clear fog colour separately from the weather-darkened one.
        let mut weathered = overworld.sample(6000, Some([0.5; 3]), Some([0.4; 3]));
        let clear = weathered.fog_color_clear;
        apply_weather(&mut weathered, 1.0, 0.0);
        assert_eq!(weathered.fog_color_clear, clear);
        assert_eq!(weathered.fog_color[0], clear[0] * 0.5);
        assert_eq!(weathered.fog_color[2], clear[2] * 0.6);
        assert_eq!(weathered.sky_darken, weathered.sky_light_factor);

        let nether_sky = nether.sample(18000, None, None);
        assert_eq!(nether_sky.ambient_light, 0.1);
        assert!(nether_sky.foggy);
        assert!(!nether_sky.force_bright_lightmap);
        let end_sky = end.sample(6000, None, None);
        assert_eq!(end_sky.ambient_light, 0.0);
        assert!(end_sky.force_bright_lightmap);
        assert!(!end_sky.foggy);
    }
}
