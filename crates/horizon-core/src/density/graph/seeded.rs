use super::*;
use crate::{
    noise::v1215::{NoiseParameters, NormalNoise},
    random::{
        LegacyPositionalRandom, LegacyRandom, PositionalRandom, RandomSource,
        XoroshiroPositionalRandom, XoroshiroRandom,
    },
};
use std::sync::Mutex;

/// 1.21.5 NormalNoise maxValue depends only on the registered amplitudes and
/// octave layout, not on the world seed; compute it once at registration.
pub(super) fn noise_parameters_max_value(parameters: &NoiseParameters) -> f64 {
    NormalNoise::create(&mut LegacyRandom::new(0), parameters.clone()).max_value()
}

#[derive(Debug)]
enum Factory {
    Legacy(LegacyPositionalRandom),
    Xoroshiro(XoroshiroPositionalRandom),
}

/// The seed-dependent portion of vanilla's RandomState compile context.
#[derive(Debug)]
pub(super) struct SeededContext {
    seed: i64,
    legacy: bool,
    factory: Factory,
    instances: Mutex<HashMap<NoiseId, Arc<dyn NoiseSource>>>,
}
impl SeededContext {
    pub(super) fn end_islands(&self, mode: EndIslandMode) -> Arc<dyn DensitySampler> {
        Arc::new(EndIslandSampler::new(self.seed, mode))
    }
    pub(super) fn new(seed: i64, legacy: bool) -> Self {
        let factory = if legacy {
            Factory::Legacy(LegacyRandom::new(seed).fork_positional())
        } else {
            Factory::Xoroshiro(XoroshiroRandom::new(seed).fork_positional())
        };
        Self {
            seed,
            legacy,
            factory,
            instances: Mutex::new(HashMap::new()),
        }
    }
    /// 1.21.5 RandomState.NoiseWiringHelper substitutes legacy Nether biome
    /// noises and the SHIFT (`minecraft:offset`) noise only when the settings
    /// enable legacy random. Exposed for declared min/max metadata.
    pub(super) fn legacy_noise_max(&self, graph: &DensityGraph, id: NoiseId) -> Option<f64> {
        if !self.legacy {
            return None;
        }
        let entry = graph.noise_entry(id).ok()?;
        match entry.name.as_str() {
            "minecraft:temperature"
            | "minecraft:nether/temperature"
            | "minecraft:vegetation"
            | "minecraft:nether/vegetation" => {
                let parameters = NoiseParameters::new(-7, vec![1.0, 1.0]);
                Some(
                    NormalNoise::create_legacy_nether_biome(&mut LegacyRandom::new(0), parameters)
                        .map(|noise| noise.max_value())
                        .unwrap_or(f64::NAN),
                )
            }
            "minecraft:offset" => Some(0.0),
            _ => None,
        }
    }
    pub(super) fn noise(
        &self,
        graph: &DensityGraph,
        id: NoiseId,
    ) -> Result<Arc<dyn NoiseSource>, CompileError> {
        let entry = graph.noise_entry(id)?;
        // Nether biome compatibility samplers are recreated on every lookup;
        // vanilla bypasses its normal named-noise instance map for these keys.
        // 1.21.5 hardcodes (-7, 1.0, 1.0) for both legacy Nether noises.
        // 1.21.5 keys are `minecraft:temperature`/`minecraft:vegetation`;
        // the prepared 26.3 registry also names the Nether pair separately.
        let legacy_offset = match entry.name.as_str() {
            "minecraft:temperature" | "minecraft:nether/temperature" => Some(0),
            "minecraft:vegetation" | "minecraft:nether/vegetation" => Some(1),
            _ => None,
        };
        if let Factory::Legacy(factory) = &self.factory {
            // RandomState NoiseWiringHelper only substitutes these when
            // useLegacyRandomSource is set.
            if let Some(offset) = legacy_offset {
                let parameters = NoiseParameters::new(-7, vec![1.0, 1.0]);
                return Ok(Arc::new(NormalNoise::create_legacy_nether_biome(
                    &mut LegacyRandom::new(self.seed.wrapping_add(offset)),
                    parameters,
                )?));
            }
            if entry.name == "minecraft:offset" {
                // Legacy worlds replace the shift noise with
                // NormalNoise.create(fromHashOf(offset), (0, 0.0)).
                let noise = NormalNoise::create(
                    &mut factory.from_hash_of(&entry.name),
                    NoiseParameters::new(0, vec![0.0]),
                );
                return Ok(Arc::new(noise));
            }
        }
        let mut instances = self
            .instances
            .lock()
            .map_err(|_| CompileError::PoisonedNoiseCache)?;
        if let Some(noise) = instances.get(&id) {
            return Ok(noise.clone());
        }
        let noise: Arc<dyn NoiseSource> = match &self.factory {
            Factory::Legacy(factory) => Arc::new(NormalNoise::create(
                &mut factory.from_hash_of(&entry.name),
                entry.definition.clone(),
            )),
            Factory::Xoroshiro(factory) => Arc::new(NormalNoise::create(
                &mut factory.from_hash_of(&entry.name),
                entry.definition.clone(),
            )),
        };
        instances.insert(id, noise.clone());
        Ok(noise)
    }
    pub(super) fn blended(
        &self,
        definition: BlendedNoise,
    ) -> Result<Arc<dyn DensitySampler>, CompileError> {
        Ok(match &self.factory {
            Factory::Legacy(_) => definition.compile(&mut LegacyRandom::new(self.seed))?,
            Factory::Xoroshiro(factory) => {
                definition.compile(&mut factory.from_hash_of("minecraft:terrain"))?
            }
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct NoiseEntry {
    pub(super) name: String,
    pub(super) definition: NoiseParameters,
    pub(super) max_value: f64,
}
