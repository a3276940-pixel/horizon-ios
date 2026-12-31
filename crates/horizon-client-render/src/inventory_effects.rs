//! `EffectsInInventory`: active effect panels beside survival and creative
//! inventories, with compact icons when there is little room on the right.
use crate::{
    effects::EffectInstance,
    hud::{HudAtlas, HudBatch},
    hud_overlays::{EffectIcon, compare_effects, java_sort},
};

#[derive(Debug, PartialEq)]
pub struct EffectPanel {
    pub icon: EffectIcon,
    pub name: String,
    pub duration: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub spacing: i32,
}

/// Lay out panels using the container's actual origin (including recipe book
/// shifts). Vanilla hides them when fewer than 32 GUI pixels remain.
pub fn panels(
    screen_width: i32,
    origin: [i32; 2],
    image_width: i32,
    effects: &[EffectInstance],
    tick_rate: f32,
    translate: &dyn Fn(&str) -> Option<String>,
    _text_width: &dyn Fn(&str) -> i32,
) -> Vec<EffectPanel> {
    let x = origin[0] + image_width + 2;
    let available = screen_width - x;
    if effects.is_empty() || available < 32 {
        return Vec::new();
    }
    // `renderBackgrounds`: the large sprite is 120 wide, the small one 32.
    let width = if available >= 120 { 120 } else { 32 };
    let spacing = if effects.len() > 5 {
        132 / (effects.len() as i32 - 1)
    } else {
        33
    };
    let mut sorted: Vec<_> = effects.iter().map(|e| (e, EffectIcon::from(e))).collect();
    java_sort(&mut sorted, |a, b| compare_effects(&a.1, &b.1));
    sorted
        .into_iter()
        .enumerate()
        .map(|(i, (effect, icon))| {
            let mut name = translate(&horizon_client_core::potions::description_id(effect.id))
                .unwrap_or_else(|| effect.id.to_owned());
            if (1..=9).contains(&effect.amplifier) {
                let level = effect.amplifier + 1;
                let suffix = translate(&format!("enchantment.level.{level}"))
                    .unwrap_or_else(|| crate::enchant::level_name(level as u32));
                name = format!("{name} {suffix}");
            }
            let duration = if effect.duration == -1 {
                translate("effect.duration.infinite").unwrap_or_else(|| "∞".to_owned())
            } else {
                // StringUtil.formatTickDuration uses the level's current rate.
                crate::brewing::format_tick_duration(effect.duration, tick_rate)
            };
            EffectPanel {
                icon,
                name,
                duration,
                x,
                y: origin[1] + i as i32 * spacing,
                width,
                spacing,
            }
        })
        .collect()
}

/// `renderBackgrounds`: `container/inventory/effect_background_large` (120x32) or `_small` (32x32).
fn background(batch: &mut HudBatch, atlas: &HudAtlas, panel: &EffectPanel) {
    let name = if panel.width >= 120 {
        "gui/sprites/container/inventory/effect_background_large"
    } else {
        "gui/sprites/container/inventory/effect_background_small"
    };
    let Some(rect) = atlas.sprites.get(name).copied() else {
        return;
    };
    batch.rect_uv(
        panel.x as f32,
        panel.y as f32,
        panel.width as f32,
        32.0,
        rect,
        u32::MAX,
    );
}

/// Paint panels (`renderBackgrounds`, `renderIcons`, then `renderLabels` when large) and return
/// the name and duration tooltip for the compact panel under the cursor.
pub fn paint(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    panels: &[EffectPanel],
    cursor: [i32; 2],
) -> Option<[(String, u32); 2]> {
    let mut tooltip = None;
    let mut icon = String::new();
    for panel in panels {
        background(batch, atlas, panel);
    }
    for panel in panels {
        let large = panel.width >= 120;
        icon.clear();
        horizon_client_core::potions::push_sprite(&mut icon, &panel.icon.id);
        if let Some(r) = atlas.sprite_or_missing(&icon) {
            let (x, y) = (
                (panel.x + if large { 6 } else { 7 }) as f32,
                (panel.y + 7) as f32,
            );
            batch.rect_uv(x, y, 18.0, 18.0, r, u32::MAX);
        }
    }
    for panel in panels {
        if panel.width >= 120 {
            batch.text(
                atlas,
                &panel.name,
                (panel.x + 28) as f32,
                (panel.y + 6) as f32,
                u32::MAX,
                true,
            );
            batch.text(
                atlas,
                &panel.duration,
                (panel.x + 28) as f32,
                (panel.y + 16) as f32,
                0xff7f7f7f,
                true,
            );
        } else if cursor[0] >= panel.x
            && cursor[0] <= panel.x + 33
            && cursor[1] >= panel.y
            && cursor[1] <= panel.y + panel.spacing
        {
            // The last panel the cursor is within wins, as vanilla's loop.
            tooltip = Some([
                (panel.name.clone(), u32::MAX),
                (panel.duration.clone(), u32::MAX),
            ]);
        }
    }
    tooltip
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(width: i32, effects: &[EffectInstance]) -> Vec<EffectPanel> {
        panels(
            width,
            [72, 37],
            176,
            effects,
            20.0,
            &|key| match key {
                "effect.minecraft.levitation" => Some("Levitation".into()),
                "effect.minecraft.speed" => Some("Speed".into()),
                _ => None,
            },
            &|text| text.chars().count() as i32 * 6,
        )
    }

    #[test]
    fn inventory_labels_levels_and_durations() {
        let effects = [
            EffectInstance::new("levitation", -1, 0),
            EffectInstance::new("speed", 450, 1),
        ];
        let p = layout(480, &effects);
        assert_eq!(p.len(), 2);
        // Natural order puts shorter durations before infinite effects.
        assert_eq!(
            (&p[0].name, &p[0].duration),
            (&"Speed II".into(), &"00:22".into())
        );
        assert_eq!(
            (&p[1].name, &p[1].duration),
            (&"Levitation".into(), &"∞".into())
        );
        assert_eq!((p[0].x, p[0].y, p[0].width), (250, 37, 120));
        assert_eq!((p[1].x, p[1].y, p[1].width), (250, 70, 120));
    }

    #[test]
    fn narrow_windows_hide_or_compact_the_panels() {
        let effects = [EffectInstance::new("levitation", -1, 0)];
        assert!(layout(281, &effects).is_empty());
        assert_eq!(layout(282, &effects)[0].width, 32);
        assert_eq!(layout(369, &effects)[0].width, 32);
        assert_eq!(layout(370, &effects)[0].width, 120);
        assert!(layout(480, &[]).is_empty());
    }

    #[test]
    fn crowded_effects_overlap_and_preserve_ambient_order() {
        let mut effects: Vec<_> = (0..7)
            .map(|i| EffectInstance::new("speed", (i + 1) * 100, 0))
            .collect();
        effects[0].ambient = true;
        let p = layout(480, &effects);
        assert_eq!(p[0].icon.duration, 200);
        assert!(p.last().unwrap().icon.ambient);
        assert_eq!(
            p.iter().map(|p| p.y).collect::<Vec<_>>(),
            [37, 59, 81, 103, 125, 147, 169]
        );
    }

    #[test]
    fn creative_origin_recipe_book_shift_and_tick_rate() {
        let effects = [EffectInstance::new("speed", 72000, 10)];
        let p = panels(640, [222, 43], 195, &effects, 10.0, &|_| None, &|_| 60);
        assert_eq!((p[0].x, p[0].y), (419, 43));
        assert_eq!(p[0].name, "speed");
        assert_eq!(p[0].duration, "02:00:00");
        let p = panels(480, [149, 37], 176, &effects, 20.0, &|_| None, &|_| 150);
        assert_eq!((p[0].x, p[0].width), (327, 120));
    }
}
