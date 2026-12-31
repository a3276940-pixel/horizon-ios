//! Glowing entities (`EntityRenderer.extractRenderState`'s outlineColor): which entities
//! appear glowing, in which team colour, and their silhouettes for the renderer's entity
//! outline (`OutlineBufferSource`).
use super::{Game, Vertex};
use horizon_client::{mobs::Mob, scoreboard as sb};

/// `Entity.getTeamColor`: the team's colour, else white.
pub(super) fn team_color(team: Option<&sb::Team>) -> u32 {
    team.and_then(|t| t.color.as_deref())
        .and_then(sb::team_color_rgb)
        .unwrap_or(0xFF_FFFF)
}

/// `Display.getTeamColor`: its glow colour override when one is set, else
/// the team's colour (`Entity.getTeamColor`).
pub(super) fn display_team_color(glow: i32, team: Option<&sb::Team>) -> u32 {
    if glow != -1 {
        glow as u32 & 0xFF_FFFF
    } else {
        team_color(team)
    }
}

impl Game<'_> {
    /// `Entity.isCurrentlyGlowing` of an entity that is not living (an item, a projectile):
    /// its `Glowing` tag, or shared flag 6 as a server sent it.
    pub(super) fn entity_glowing(&self, id: u32) -> bool {
        self.remote_glowing(id).unwrap_or_else(|| {
            self.persist_raw(id)
                .and_then(|t| horizon_client::save::number(t.get("Glowing")))
                .is_some_and(|b| b != 0)
        })
    }

    /// The outline an entity is drawn with: vanilla's (`Some` team colour when it glows),
    /// then what mods made of it (`native_entity_outline`).
    pub(super) fn entity_outline(&self, id: u32, kind: &str, vanilla: Option<u32>) -> Option<u32> {
        let mut outline = vanilla;
        self.native_entity_outline(id, kind, &mut outline);
        outline.map(|rgb| rgb & 0xFF_FFFF)
    }

    /// The outline of a dropped item or projectile: its `Glowing` flag, in its team's colour.
    pub(super) fn thing_outline(&self, id: u32, kind: &str) -> Option<u32> {
        let vanilla = self
            .entity_glowing(id)
            .then(|| team_color(self.mob_team(id)));
        self.entity_outline(id, kind, vanilla)
    }

    /// The outline of a display: `Display.getTeamColor` gives the glow colour
    /// override when set, else the team's colour.
    pub(super) fn display_outline(&self, id: u32, kind: &str, glow: i32) -> Option<u32> {
        let vanilla = self
            .entity_glowing(id)
            .then(|| display_team_color(glow, self.mob_team(id)));
        self.entity_outline(id, kind, vanilla)
    }

    /// `Minecraft.shouldEntityAppearGlowing` of a mob or another player, with its outline
    /// colour (`getTeamColor`; another player's team goes by name).
    pub(super) fn mob_outline(&self, m: &Mob) -> Option<u32> {
        let vanilla = m.is_currently_glowing().then(|| {
            let team = if &*m.kind.id == "minecraft:player" {
                let names = self.remote_player_names();
                let name = names.into_iter().find(|(id, _)| *id == m.id);
                name.and_then(|(_, name)| self.score.board.players_team(&name))
            } else {
                self.mob_team_of(m)
            };
            team_color(team)
        });
        self.entity_outline(m.id, &m.kind.id, vanilla)
    }

    /// Adds one glowing entity's geometry to the outline pass in `rgb`, the textures'
    /// alpha kept (`OutlineBufferSource`'s team-coloured copy of each draw).
    pub(super) fn mark_outline(&self, vertices: &[Vertex], rgb: u32) {
        let color = horizon_client::mobs::render::abgr(rgb);
        self.glowing_vertices
            .borrow_mut()
            .extend(vertices.iter().map(|v| Vertex {
                color,
                normal: [0; 4],
                ..*v
            }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Display.getTeamColor`: the glow colour override wins over the team
    /// colour; with none set (the -1 default) it falls back to the team or white.
    #[test]
    fn display_glow_colour_overrides_the_team_colour() {
        let mut board = sb::Scoreboard::default();
        board.add_team("red").color = Some("red".into());
        let red = board.team("red");
        assert_eq!(display_team_color(-1, red), 0xFF_5555);
        assert_eq!(display_team_color(-1, None), 0xFF_FFFF);
        assert_eq!(display_team_color(0x12_34_56, red), 0x12_34_56);
        assert_eq!(display_team_color(0xFF_12_34_56u32 as i32, red), 0x12_34_56);
    }
}
