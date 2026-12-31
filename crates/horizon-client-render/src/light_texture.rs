//! 1.21.5 `LightTexture` and `lightmap.fsh`.
//!
//! Horizon evaluates the lightmap on the CPU into a 16x16 RGBA texture (vanilla renders a
//! quad through `RenderPipelines.LIGHTMAP` and `lightmap.fsh`). This module holds the
//! 1.21.5 uniform computation from `LightTexture.updateLightTexture` and the fragment
//! shader's per-(block, sky) level colour, plus the packed light-level helpers.

/// `LightTexture.FULL_BRIGHT`.
pub const FULL_BRIGHT: i32 = 15728880;
/// `LightTexture.FULL_SKY`.
pub const FULL_SKY: i32 = 15728640;
/// `LightTexture.FULL_BLOCK`.
pub const FULL_BLOCK: i32 = 240;
/// `LightTexture.TEXTURE_SIZE`.
pub const TEXTURE_SIZE: usize = 16;

/// `LightTexture.pack`.
pub fn pack(block: i32, sky: i32) -> i32 {
    block << 4 | sky << 20
}
/// `LightTexture.block`.
pub fn block(packed: i32) -> i32 {
    ((packed as u32) >> 4 & 15) as i32
}
/// `LightTexture.sky`.
pub fn sky(packed: i32) -> i32 {
    ((packed as u32) >> 20 & 15) as i32
}
/// `LightTexture.lightCoordsWithEmission`.
pub fn light_coords_with_emission(light: i32, emission: i32) -> i32 {
    if emission == 0 {
        return light;
    }
    pack(block(light).max(emission), sky(light).max(emission))
}

/// `LightTexture.getBrightness(float ambientLight, int level)`.
pub fn get_brightness(ambient_light: f32, level: i32) -> f32 {
    let f = level as f32 / 15.0;
    let curved = f / (4.0 - 3.0 * f);
    // Mth.lerp(ambientLight, curved, 1.0F)
    curved + ambient_light * (1.0 - curved)
}

/// Everything `LightTexture.updateLightTexture` reads for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightTextureInputs {
    /// `DimensionType.ambientLight()`.
    pub ambient_light: f32,
    /// `ClientLevel.getSkyDarken(1.0F)`.
    pub sky_darken: f32,
    /// `ClientLevel.getSkyFlashTime() > 0`.
    pub sky_flash: bool,
    /// `LightTexture.blockLightRedFlicker`.
    pub block_light_flicker: f32,
    /// `DimensionSpecialEffects.forceBrightLightmap()`.
    pub force_bright_lightmap: bool,
    /// Night vision or conduit-power water vision intensity.
    pub night_vision: f32,
    /// `calculateDarknessScale(player, darknessBlend, partial) * darknessEffectScale`.
    pub darkness_scale: f32,
    /// `GameRenderer.getDarkenWorldAmount(partial)`.
    pub darken_world: f32,
    /// `max(0, options.gamma - darknessBlend)`.
    pub brightness_factor: f32,
}

/// The nine uniforms of 1.21.5's `lightmap.fsh` pipeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightmapUniforms {
    pub ambient_light_factor: f32,
    pub sky_factor: f32,
    pub block_factor: f32,
    pub use_bright_lightmap: bool,
    pub sky_light_color: [f32; 3],
    pub night_vision_factor: f32,
    pub darkness_scale: f32,
    pub darken_world_factor: f32,
    pub brightness_factor: f32,
}

impl LightmapUniforms {
    /// `LightTexture.updateLightTexture`: derives the shader uniforms.
    pub fn new(inputs: &LightTextureInputs) -> Self {
        let sky_darken = inputs.sky_darken;
        let sky_factor = if inputs.sky_flash {
            1.0
        } else {
            sky_darken * 0.95 + 0.05
        };
        // new Vector3f(skyDarken, skyDarken, 1.0F).lerp(new Vector3f(1.0F), 0.35F)
        let lerp_channel = |v: f32| v + (1.0 - v) * 0.35;
        Self {
            ambient_light_factor: inputs.ambient_light,
            sky_factor,
            block_factor: inputs.block_light_flicker + 1.5,
            use_bright_lightmap: inputs.force_bright_lightmap,
            sky_light_color: [lerp_channel(sky_darken), lerp_channel(sky_darken), 1.0],
            night_vision_factor: inputs.night_vision,
            darkness_scale: inputs.darkness_scale,
            darken_world_factor: inputs.darken_world,
            brightness_factor: inputs.brightness_factor,
        }
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a * (1.0 - t) + b * t
}

fn shader_brightness(level: f32, ambient_light_factor: f32) -> f32 {
    let curved = level / (4.0 - 3.0 * level);
    mix(curved, 1.0, ambient_light_factor)
}

fn not_gamma(x: f32) -> f32 {
    let nx = 1.0 - x;
    1.0 - nx * nx * nx * nx
}

/// One texel of the lightmap as `lightmap.fsh` writes it.
///
/// `block` and `sky` are the 0..=15 light levels; texture layout is
/// `(sky * 16 + block) * 4`.
pub fn pixel(uniforms: &LightmapUniforms, block: u8, sky: u8) -> [f32; 3] {
    let block_level = f32::from(block) / 15.0;
    let sky_level = f32::from(sky) / 15.0;
    let block_brightness =
        shader_brightness(block_level, uniforms.ambient_light_factor) * uniforms.block_factor;
    let sky_brightness =
        shader_brightness(sky_level, uniforms.ambient_light_factor) * uniforms.sky_factor;

    let b = block_brightness;
    // lightmap.fsh's block-light cubic: warm, saturating to white.
    let mut color = [
        b,
        b * ((b * 0.6 + 0.4) * 0.6 + 0.4),
        b * (b * b * 0.6 + 0.4),
    ];
    if uniforms.use_bright_lightmap {
        color = [
            mix(color[0], 0.99, 0.25),
            mix(color[1], 1.12, 0.25),
            mix(color[2], 1.0, 0.25),
        ];
        color = color.map(|c| c.clamp(0.0, 1.0));
    } else {
        for (c, sky_light) in color.iter_mut().zip(uniforms.sky_light_color) {
            *c += sky_light * sky_brightness;
        }
        color = color.map(|c| mix(c, 0.75, 0.04));
        let darkened = [color[0] * 0.7, color[1] * 0.6, color[2] * 0.6];
        color = std::array::from_fn(|i| mix(color[i], darkened[i], uniforms.darken_world_factor));
    }
    if uniforms.night_vision_factor > 0.0 {
        let max_component = color[0].max(color[1]).max(color[2]);
        if max_component < 1.0 && max_component > 0.0 {
            let bright = color.map(|c| c / max_component);
            color = std::array::from_fn(|i| mix(color[i], bright[i], uniforms.night_vision_factor));
        }
    }
    if !uniforms.use_bright_lightmap {
        color = color.map(|c| (c - uniforms.darkness_scale).clamp(0.0, 1.0));
    }
    let gamma = color.map(not_gamma);
    color = std::array::from_fn(|i| mix(color[i], gamma[i], uniforms.brightness_factor));
    color = color.map(|c| mix(c, 0.75, 0.04));
    color.map(|c| c.clamp(0.0, 1.0))
}

/// The full 16x16 RGBA8 lightmap texture (`LightTexture.getTarget`).
pub fn texture_pixels(uniforms: &LightmapUniforms) -> [u8; TEXTURE_SIZE * TEXTURE_SIZE * 4] {
    let mut pixels = [0u8; TEXTURE_SIZE * TEXTURE_SIZE * 4];
    for sky in 0..16u8 {
        for block in 0..16u8 {
            let color = pixel(uniforms, block, sky);
            let i = (usize::from(sky) * TEXTURE_SIZE + usize::from(block)) * 4;
            pixels[i] = (color[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels[i + 1] = (color[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels[i + 2] = (color[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels[i + 3] = 255;
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uniforms(ambient_light: f32, sky_darken: f32) -> LightmapUniforms {
        LightmapUniforms::new(&LightTextureInputs {
            ambient_light,
            sky_darken,
            sky_flash: false,
            block_light_flicker: 0.0,
            force_bright_lightmap: false,
            night_vision: 0.0,
            darkness_scale: 0.0,
            darken_world: 0.0,
            brightness_factor: 0.0,
        })
    }

    fn assert_rgb(actual: [f32; 3], expected: [f32; 3], what: &str) {
        for i in 0..3 {
            assert!(
                (actual[i] - expected[i]).abs() < 5e-5,
                "{what}: channel {i}: got {:?}, expected {:?}",
                actual,
                expected
            );
        }
    }

    #[test]
    fn packed_light_helpers_match_light_texture() {
        assert_eq!(FULL_BRIGHT, pack(15, 15));
        assert_eq!(FULL_SKY, pack(0, 15));
        assert_eq!(FULL_BLOCK, pack(15, 0));
        for block in 0..16 {
            for sky in 0..16 {
                let packed = pack(block, sky);
                assert_eq!(super::block(packed), block);
                assert_eq!(super::sky(packed), sky);
                assert_eq!(light_coords_with_emission(packed, 0), packed);
                assert_eq!(
                    light_coords_with_emission(packed, 9),
                    pack(block.max(9), sky.max(9))
                );
            }
        }
    }

    #[test]
    fn brightness_curve_matches_get_brightness() {
        assert_eq!(get_brightness(0.0, 0), 0.0);
        assert_eq!(get_brightness(0.0, 15), 1.0);
        assert!((get_brightness(0.1, 0) - 0.1).abs() < 1e-6);
        // Level 8: v = 8/15, curved = v / (4 - 3v) = 8 / 36 = 2/9.
        let curved = 8.0 / 36.0;
        assert!(
            (get_brightness(0.0, 8) - curved).abs() < 1e-6,
            "{}",
            get_brightness(0.0, 8)
        );
        assert!((get_brightness(0.25, 8) - (curved + 0.25 * (1.0 - curved))).abs() < 1e-6);
    }

    #[test]
    fn uniforms_follow_update_light_texture() {
        let u = LightmapUniforms::new(&LightTextureInputs {
            ambient_light: 0.1,
            sky_darken: 0.6,
            sky_flash: false,
            block_light_flicker: -0.05,
            force_bright_lightmap: false,
            night_vision: 0.75,
            darkness_scale: 0.2,
            darken_world: 0.4,
            brightness_factor: 0.3,
        });
        assert_eq!(u.ambient_light_factor, 0.1);
        assert!((u.sky_factor - (0.6 * 0.95 + 0.05)).abs() < 1e-6);
        assert!((u.block_factor - 1.45).abs() < 1e-6);
        assert!(!u.use_bright_lightmap);
        // (skyDarken, skyDarken, 1) lerped 0.35 to white: 0.6 + 0.4*0.35 = 0.74.
        assert_rgb(u.sky_light_color, [0.74, 0.74, 1.0], "sky light color");
        assert_eq!(u.night_vision_factor, 0.75);
        assert_eq!(u.darkness_scale, 0.2);
        assert_eq!(u.darken_world_factor, 0.4);
        assert_eq!(u.brightness_factor, 0.3);

        let flash = LightmapUniforms::new(&LightTextureInputs {
            ambient_light: 0.0,
            sky_darken: 0.3,
            sky_flash: true,
            block_light_flicker: 0.0,
            force_bright_lightmap: false,
            night_vision: 0.0,
            darkness_scale: 0.0,
            darken_world: 0.0,
            brightness_factor: 0.0,
        });
        assert_eq!(flash.sky_factor, 1.0);
        assert!((flash.sky_light_color[0] - (0.3 + 0.7 * 0.35)).abs() < 1e-6);
    }

    #[test]
    fn dark_texel_has_the_shaders_four_percent_floor() {
        let u = uniforms(0.0, 0.2);
        // block 0, sky 0: black -> mix 0.75 at 4% = 0.03; final mix again = 0.03*0.96 + 0.03 = 0.0588.
        assert_rgb(pixel(&u, 0, 0), [0.0588; 3], "dark texel");
    }

    #[test]
    fn sky_level_mixes_skylightcolor_and_one_blue() {
        let u = uniforms(0.0, 0.2);
        // sky 15 -> brightness 1 * sky_factor(.24); SkyLightColor = (.48, .48, 1).
        // color = (.1152, .1152, .24); mix(.75,.04) -> (.140592,.140592,.2604);
        // final mix(.75,.04) -> (.16496832,.16496832,.28).
        assert_rgb(
            pixel(&u, 0, 15),
            [0.164_968_32, 0.164_968_32, 0.28],
            "full sky",
        );
    }

    #[test]
    fn bright_lightmap_ignores_sky_light_and_is_forced_bright() {
        let u = LightmapUniforms {
            use_bright_lightmap: true,
            ..uniforms(0.0, 0.2)
        };
        // block 0: mix(black, (.99,1.12,1), .25) = (.2475,.28,.25), then final mix(.75,.04).
        assert_rgb(
            pixel(&u, 0, 0),
            [0.2475 * 0.96 + 0.03, 0.28 * 0.96 + 0.03, 0.25 * 0.96 + 0.03],
            "bright map",
        );
        assert_rgb(pixel(&u, 0, 15), pixel(&u, 0, 0), "sky ignored");
    }

    #[test]
    fn block_light_is_warm_and_turns_white_at_full_brightness() {
        let u = uniforms(0.0, 0.2);
        let mid = pixel(&u, 8, 0);
        // At block 15 the block factor 1.5 pushes every channel past 1; the darkness
        // clamp makes it white and the final 4% mix toward 0.75 leaves 0.99.
        assert_rgb(pixel(&u, 15, 0), [0.99; 3], "full block");
        assert!(
            mid[0] > mid[1] && mid[1] > mid[2],
            "warm block-light ramp (red, green, blue): {mid:?}"
        );
    }

    #[test]
    fn gamma_brightness_and_darkness_match_the_shader_order() {
        let dark = pixel(&uniforms(0.0, 0.2), 0, 0);
        // gamma 1: notGamma(0.03) = 1 - 0.97^4, then final mix(.75,.04).
        let v = 1.0 - 0.97f32.powi(4);
        let expected = v * 0.96 + 0.03;
        let g = pixel(
            &LightmapUniforms {
                brightness_factor: 1.0,
                ..uniforms(0.0, 0.2)
            },
            0,
            0,
        );
        assert_rgb(g, [expected; 3], "gamma");
        assert!(g[0] > dark[0]);

        // Darkness subtracts after night vision and before gamma; 0.03 - 0.05 clamps to 0,
        // then the final mix restores 0.03.
        let d = pixel(
            &LightmapUniforms {
                darkness_scale: 0.05,
                ..uniforms(0.0, 0.2)
            },
            0,
            0,
        );
        assert_rgb(d, [0.03; 3], "darkness");
    }

    #[test]
    fn night_vision_lifts_a_dark_texel_to_its_own_hue() {
        let u = LightmapUniforms {
            night_vision_factor: 1.0,
            ..uniforms(0.0, 0.2)
        };
        // Pre-night-vision colour is 0.03 grey; scaling to max 1 makes it white -> 0.99 final.
        assert_rgb(pixel(&u, 0, 0), [0.99; 3], "night vision");
        let half = LightmapUniforms {
            night_vision_factor: 0.5,
            ..uniforms(0.0, 0.2)
        };
        let expected = 0.515 * 0.96 + 0.03;
        assert_rgb(pixel(&half, 0, 0), [expected; 3], "half night vision");
    }

    #[test]
    fn darken_world_mixes_toward_70_60_60_percent() {
        let u = LightmapUniforms {
            darken_world_factor: 1.0,
            ..uniforms(0.0, 0.2)
        };
        // Same sky 15 colour before darken: (.140592, .140592, .2604).
        let expected = [
            0.140592 * 0.7 * 0.96 + 0.03,
            0.140592 * 0.6 * 0.96 + 0.03,
            0.2604 * 0.6 * 0.96 + 0.03,
        ];
        assert_rgb(pixel(&u, 0, 15), expected, "darken world");
    }

    #[test]
    fn ambient_light_raises_the_dark_end() {
        let dark = uniforms(0.0, 0.2);
        let ambient = uniforms(0.1, 0.2);
        assert!(pixel(&ambient, 0, 0)[0] > pixel(&dark, 0, 0)[0]);
        assert!(pixel(&ambient, 0, 15)[0] > pixel(&dark, 0, 15)[0]);
    }

    #[test]
    fn texture_layout_is_block_x_sky_y_rgba() {
        let u = uniforms(0.0, 0.2);
        let pixels = texture_pixels(&u);
        let idx = |block: usize, sky: usize| (sky * 16 + block) * 4;
        let full_sky = pixel(&u, 0, 15);
        let i = idx(0, 15);
        assert_eq!(pixels[i], (full_sky[0] * 255.0).round() as u8);
        assert_eq!(pixels[i + 1], (full_sky[1] * 255.0).round() as u8);
        assert_eq!(pixels[i + 2], (full_sky[2] * 255.0).round() as u8);
        assert_eq!(pixels[i + 3], 255);
        let dark = idx(0, 0);
        assert_eq!(pixels[dark], 15);
        assert_eq!(pixels[dark + 1], 15);
        assert_eq!(pixels[dark + 2], 15);
        assert_eq!(pixels[dark + 3], 255);
        assert!(pixels.chunks_exact(4).all(|p| p[3] == 255));
    }
}
