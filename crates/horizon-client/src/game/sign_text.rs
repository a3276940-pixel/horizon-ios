//! Sign text component resolution (`SignBlockEntity.loadLines` /
//! `loadLine`): a sign's stored message components resolve their selectors,
//! scores and nbt contents when the sign loads, with the null-entity command
//! source at the sign's centre (`ComponentUtils.updateForEntity`).
use super::{Game, commands::execute::Source};
use horizon_client::containers::BlockEntity;
use horizon_world::nbt::Tag;
use serde_json::Value;

/// The JSON component of a stored sign message. A string holds a literal
/// line, or a legacy JSON component object (what `SignData::decode` accepts
/// as one).
fn sign_message_value(tag: &Tag) -> Value {
    match tag {
        Tag::String(s) => {
            let raw = s.to_string_lossy();
            match serde_json::from_str::<Value>(&raw) {
                Ok(Value::String(text)) => Value::String(text),
                Ok(v @ Value::Object(_)) if component_object(&v) => v,
                _ => Value::String(raw),
            }
        }
        other => horizon_client::scoreboard::tag_to_json(other),
    }
}

/// Whether a legacy JSON object is a component `to_text_with` reads.
fn component_object(v: &Value) -> bool {
    v.as_object().is_some_and(|o| {
        [
            "text",
            "translate",
            "selector",
            "score",
            "keybind",
            "nbt",
            "extra",
            "object",
            "player",
            "sprite",
        ]
        .iter()
        .any(|k| o.contains_key(*k))
    })
}

impl Game<'_> {
    /// `SignBlockEntity.createCommandSourceStack(null, level, pos)`: the
    /// sign's centre, rotation zero, no entity.
    fn sign_load_source(&self, pos: [i32; 3]) -> Source {
        let mut source = self.player_source();
        source.entity = None;
        source.pos = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ];
        source.rot = [0.0, 0.0];
        source
    }

    /// `SignBlockEntity.loadLine`: `ComponentUtils.updateForEntity` for the
    /// sign's null-entity source, as plain text. A component the source
    /// cannot resolve keeps its literal text.
    pub(super) fn resolve_sign_line(&mut self, tag: &Tag) -> String {
        let value = sign_message_value(tag);
        match self.resolve_component_value(&value) {
            Ok(text) => text.plain(),
            Err(_) => horizon_client::signs::component_text(tag),
        }
    }

    /// Resolve the stored message components of the sign at `pos`
    /// (`SignBlockEntity.loadLines`): true when any line was waiting for
    /// resolution.
    pub(super) fn resolve_sign_at(&mut self, pos: [i32; 3]) -> bool {
        if self.remote.is_some() {
            // `SignBlockEntity.loadLine` resolves on a server only.
            return false;
        }
        let key = (pos[0], pos[1], pos[2]);
        let mut sign = match self.world.block_entities.get(&key) {
            Some(BlockEntity::Sign(sign)) if sign.has_unresolved() => sign.clone(),
            _ => return false,
        };
        let source = self.sign_load_source(pos);
        let outer = self.command_source.replace(source);
        sign.resolve_with(&mut |tag| Some(self.resolve_sign_line(tag)));
        self.command_source = outer;
        if let Some(BlockEntity::Sign(current)) = self.world.block_entities.get_mut(&key) {
            *current = sign;
        }
        true
    }

    /// Resolve the signs of chunks that have just loaded (`SignBlockEntity
    /// .loadAdditional` resolves its lines as a chunk's block entities load).
    pub(super) fn resolve_loaded_signs(&mut self) {
        if self.remote.is_some() || self.world.loaded_chunks.is_empty() {
            return;
        }
        let chunks: Vec<(i32, i32)> = self
            .world
            .loaded_chunks
            .iter()
            .map(|&(x, z, _)| (x, z))
            .collect();
        let mut positions: Vec<[i32; 3]> = self
            .world
            .block_entities
            .iter()
            .filter_map(|(&(x, y, z), entity)| {
                (matches!(entity, BlockEntity::Sign(sign) if sign.has_unresolved())
                    && chunks.contains(&(x >> 4, z >> 4)))
                .then_some([x, y, z])
            })
            .collect();
        positions.sort_unstable();
        for pos in positions {
            self.resolve_sign_at(pos);
        }
    }

    /// [`horizon_client::save::decode_block_entity`], resolving sign message
    /// components for the sign at `pos` before they decode
    /// (`SignBlockEntity.loadLines`), on a server.
    pub(super) fn decode_block_entity_at(
        &mut self,
        pos: [i32; 3],
        tag: &Tag,
    ) -> Option<((i32, i32, i32), BlockEntity)> {
        if self.remote.is_some() {
            return horizon_client::save::decode_block_entity(tag);
        }
        let source = self.sign_load_source(pos);
        let outer = self.command_source.replace(source);
        let decoded = horizon_client::save::decode_block_entity_with(tag, &mut |m| {
            Some(self.resolve_sign_line(m))
        });
        self.command_source = outer;
        decoded
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_client::{scoreboard::RenderType, signs::{ClickAction, click_action}};
    use horizon_core::geometry::Vec3;

    fn server_with_player_and_score() -> Game<'static> {
        let mut game = crate::game::native_machines::tests::server_game();
        game.player = Some(
            horizon_client::motion::PlayerMotion::new(game.motion, Vec3::new(8.5, 65.0, 8.5))
                .unwrap(),
        );
        game.score.board.add_objective(
            "obj",
            "dummy",
            serde_json::json!({"text": "obj"}),
            RenderType::Integer,
            false,
            None,
        );
        game.score.board.set("Alice", "obj", 7);
        game
    }

    fn oak_sign_at(game: &mut Game<'_>, pos: [i32; 3]) {
        let state = game
            .pack
            .assets
            .registry
            .default_state("minecraft:oak_sign")
            .expect("oak sign");
        game.world.set(pos[0], pos[1], pos[2], state).unwrap();
        game.world.block_entities.insert(
            (pos[0], pos[1], pos[2]),
            BlockEntity::for_block("minecraft:oak_sign").expect("sign block entity"),
        );
    }

    /// A sign's stored score and selector components resolve for the sign's
    /// null-entity source when its NBT loads (`SignBlockEntity.loadLines`).
    #[test]
    fn stored_score_and_selector_components_resolve_when_a_sign_loads() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = server_with_player_and_score();
        let pos = [8, 64, 8];
        oak_sign_at(&mut game, pos);
        let nbt = r#"{front_text:{messages:[{score:{name:"Alice",objective:"obj"},click_event:{action:"run_command",command:"/say hi"}},{selector:"@p"},"plain",""]},back_text:{messages:["back","","",""]},is_waxed:1b}"#;
        assert!(game.load_block_entity_nbt(pos, nbt));
        let Some(BlockEntity::Sign(sign)) = game.world.block_entities.get(&(pos[0], pos[1], pos[2]))
        else {
            panic!("the sign is loaded");
        };
        assert_eq!(sign.front.lines[0], "7");
        assert_eq!(sign.front.lines[1], "Player");
        assert_eq!(sign.front.lines[2], "plain");
        assert_eq!(sign.front.lines[3], "");
        assert_eq!(sign.back.lines[0], "back");
        assert!(sign.waxed);
        match sign.front.click[0].as_ref().and_then(click_action) {
            Some(ClickAction::RunCommand(command)) => assert_eq!(command, "/say hi"),
            other => panic!("expected the run_command click event, got {other:?}"),
        }
        assert!(!sign.has_unresolved());
    }

    /// The same NBT decoded off the game thread keeps its stored message
    /// components until the chunk loads, then `resolve_loaded_signs` resolves
    /// them.
    #[test]
    fn a_chunk_loaded_sign_resolves_its_stored_components() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = server_with_player_and_score();
        let pos = [8, 64, 8];
        oak_sign_at(&mut game, pos);
        let snbt = r#"{id:"minecraft:sign",x:8,y:64,z:8,front_text:{messages:[{score:{name:"Alice",objective:"obj"}},{selector:"@p"},"",""]}}"#;
        let (tag, _) = horizon_world::nbt::parse_snbt(snbt).unwrap();
        let Some((_, entity)) = horizon_client::save::decode_block_entity(&tag) else {
            panic!("the sign decodes");
        };
        assert!(matches!(&entity, BlockEntity::Sign(sign) if sign.has_unresolved()));
        game.world.block_entities.insert((pos[0], pos[1], pos[2]), entity);
        game.world.loaded_chunks.push((0, 0, false));
        game.resolve_loaded_signs();
        let Some(BlockEntity::Sign(sign)) = game.world.block_entities.get(&(pos[0], pos[1], pos[2]))
        else {
            panic!("the sign is loaded");
        };
        assert_eq!(sign.front.lines[0], "7");
        assert_eq!(sign.front.lines[1], "Player");
        assert!(!sign.has_unresolved());
    }
}
