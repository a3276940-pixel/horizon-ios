//! Vertical terrain bounds and 1.21.5 NoiseSettings codec.
use super::{DecodeError, Object, int_range, required};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoiseSettings {
    pub min_y: i32,
    pub height: i32,
}
impl NoiseSettings {
    /// The record constructor itself does not check bounds or alignment.
    pub const fn new(min_y: i32, height: i32) -> Self {
        Self { min_y, height }
    }
    /// Vanilla's create helper checks the wrapped upper bound, then height
    /// alignment, then minimum alignment. JSON adds stricter field bounds.
    pub fn create(min_y: i32, height: i32) -> Result<Self, DecodeError> {
        if min_y.wrapping_add(height) > 2032 {
            return Err(DecodeError::Field("noise upper bound"));
        }
        if height % 16 != 0 {
            return Err(DecodeError::Field("noise height alignment"));
        }
        if min_y % 16 != 0 {
            return Err(DecodeError::Field("noise minimum alignment"));
        }
        Ok(Self::new(min_y, height))
    }
    pub fn from_json(json: &str) -> Result<Self, DecodeError> {
        let object: Object = serde_json::from_str(json)?;
        let min_y = int_range(required(&object, "min_y")?, "noise minimum", -2032, 2031)?;
        let height = int_range(required(&object, "height")?, "noise height", 0, 4064)?;
        // 1.21.5 NoiseSettings.CODEC also requires and bounds the horizontal and
        // vertical noise cell sizes (1..=4); the sampler itself only uses the
        // vertical range here.
        let _size_horizontal =
            int_range(required(&object, "size_horizontal")?, "size_horizontal", 1, 4)?;
        let _size_vertical =
            int_range(required(&object, "size_vertical")?, "size_vertical", 1, 4)?;
        Self::create(min_y, height)
    }
    /// Accessor maximum is minimum + height - 1 with Java integer wrapping.
    /// Disjoint ranges can produce negative heights; vanilla does not clamp
    /// those to zero or reapply codec alignment constraints to the result.
    pub fn clamp_to_height(self, accessor_minimum: i32, accessor_height: i32) -> Self {
        let min_y = self.min_y.max(accessor_minimum);
        let upper = self
            .min_y
            .wrapping_add(self.height)
            .min(accessor_minimum.wrapping_add(accessor_height));
        Self::new(min_y, upper.wrapping_sub(min_y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_1215_codec_requires_four_bounded_fields_and_guard_y() {
        let parsed = NoiseSettings::from_json(
            r#"{"min_y":-64,"height":384,"size_horizontal":1,"size_vertical":2}"#,
        )
        .unwrap();
        assert_eq!(parsed, NoiseSettings::new(-64, 384));
        let extra = NoiseSettings::from_json(
            r#"{"min_y":0,"height":16,"size_horizontal":4,"size_vertical":1,"ignored":0}"#,
        )
        .unwrap();
        assert_eq!(extra, NoiseSettings::new(0, 16));
        for bad in [
            r#"{"min_y":-64,"height":384}"#,
            r#"{"min_y":-64,"height":384,"size_horizontal":1}"#,
            r#"{"min_y":-64,"height":384,"size_vertical":2}"#,
            r#"{"min_y":-64,"height":384,"size_horizontal":0,"size_vertical":2}"#,
            r#"{"min_y":-64,"height":384,"size_horizontal":5,"size_vertical":2}"#,
            r#"{"min_y":-64,"height":384,"size_horizontal":1,"size_vertical":5}"#,
            r#"{"min_y":-64,"height":384,"size_horizontal":null,"size_vertical":2}"#,
            r#"{"min_y":-65,"height":384,"size_horizontal":1,"size_vertical":2}"#,
            r#"{"min_y":0,"height":15,"size_horizontal":1,"size_vertical":2}"#,
            r#"{"min_y":2031,"height":4064,"size_horizontal":1,"size_vertical":2}"#,
        ] {
            assert!(NoiseSettings::from_json(bad).is_err(), "{bad}");
        }
        assert_eq!(NoiseSettings::create(-2032, 4064).unwrap(), NoiseSettings::new(-2032, 4064));
        assert_eq!(NoiseSettings::create(0, 0).unwrap(), NoiseSettings::new(0, 0));
        assert!(NoiseSettings::create(-2033, 16).is_err());
    }
}
