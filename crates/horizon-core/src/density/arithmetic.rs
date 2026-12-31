use super::*;

pub(super) fn java_power(base: f64, exponent: f64) -> f64 {
    // Native libm can propagate a signaling NaN base even for exponent zero;
    // Java returns one for every base in this case.
    if exponent == 0.0 {
        1.0
    } else if exponent.is_nan() || (base.abs() == 1.0 && exponent.is_infinite()) {
        f64::NAN
    } else {
        crate::jmath::pow(base, exponent)
    }
}

pub(super) fn java_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == 0.0 && b == 0.0 {
        f64::from_bits(a.to_bits() | b.to_bits())
    } else if a <= b {
        a
    } else {
        b
    }
}
pub(super) fn java_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == 0.0 && b == 0.0 {
        f64::from_bits(a.to_bits() & b.to_bits())
    } else if a >= b {
        a
    } else {
        b
    }
}
fn clamp(value: f64, min: f64, max: f64) -> f64 {
    if value < min {
        min
    } else {
        java_min(value, max)
    }
}

/// Selected compiled unary samplers, including constant-operand specializations.
/// Graph compilation is implemented separately.
#[derive(Clone, Copy, Debug)]
pub enum UnaryOp {
    Abs,
    Negate,
    Square,
    Cube,
    Sqrt,
    Log,
    PowerBase(f64),
    PowerExponent(f64),
    Reciprocal,
    Sign,
    Squeeze,
    LeakyRelu(f64),
    Add(f64),
    SubtractFrom(f64),
    Multiply(f64),
    DivideInto(f64),
    Minimum(f64),
    Maximum(f64),
    ConstantRangeChoice {
        min_inclusive: f64,
        max_exclusive: f64,
        inside: f64,
        outside: f64,
    },
    Clamp {
        min: f64,
        max: f64,
    },
}
// One expression definition for scalar dispatch and specialized bulk loops.
macro_rules! unary_apply {
    ($operation:expr, $value:expr) => {{
        let value = $value;
        match $operation {
            Self::Abs => value.abs(),
            Self::Negate => -value,
            Self::Square => value * value,
            Self::Cube => value * value * value,
            Self::Sqrt => value.sqrt(),
            Self::Log => crate::jmath::log(value),
            Self::PowerBase(base) => java_power(base, value),
            Self::PowerExponent(exponent) => java_power(value, exponent),
            Self::Reciprocal => 1.0 / value,
            Self::Sign => {
                if value == 0.0 || value.is_nan() {
                    value
                } else {
                    value.signum()
                }
            }
            Self::Squeeze => {
                let v = clamp(value, -1.0, 1.0);
                v / 2.0 - v * v * v / 24.0
            }
            Self::LeakyRelu(factor) => {
                if value > 0.0 {
                    value
                } else {
                    value * factor
                }
            }
            Self::Add(right) => value + right,
            Self::SubtractFrom(left) => left - value,
            Self::Multiply(right) => value * right,
            Self::DivideInto(left) => left / value,
            Self::Minimum(right) => java_min(value, right),
            Self::Maximum(right) => java_max(value, right),
            Self::Clamp { min, max } => clamp(value, min, max),
            Self::ConstantRangeChoice {
                min_inclusive,
                max_exclusive,
                inside,
                outside,
            } => {
                if value >= min_inclusive && value < max_exclusive {
                    inside
                } else {
                    outside
                }
            }
        }
    }};
}
impl UnaryOp {
    pub(super) fn apply(self, value: f64) -> f64 {
        unary_apply!(self, value)
    }
    /// Dispatch once per volume so each loop has one fixed arithmetic operation.
    /// Keep the scalar expression shared, including the bulk min/max behavior.
    fn apply_bulk(self, buffer: &mut [f64]) {
        // Specialization can reverse which NaN operand supplies the payload.
        // Retain the original dispatch for non-finite constant operands.
        let non_finite = match self {
            Self::PowerBase(value) | Self::PowerExponent(value) => !value.is_finite(),
            Self::LeakyRelu(value)
            | Self::Add(value)
            | Self::SubtractFrom(value)
            | Self::Multiply(value)
            | Self::DivideInto(value)
            | Self::Minimum(value)
            | Self::Maximum(value) => !value.is_finite(),
            Self::Clamp { min, max } => !min.is_finite() || !max.is_finite(),
            Self::ConstantRangeChoice {
                min_inclusive,
                max_exclusive,
                inside,
                outside,
            } => {
                !min_inclusive.is_finite()
                    || !max_exclusive.is_finite()
                    || !inside.is_finite()
                    || !outside.is_finite()
            }
            _ => false,
        };
        if non_finite {
            for value in buffer {
                *value = self.apply(*value);
            }
            return;
        }
        macro_rules! apply {
            ($operation:expr) => {
                for value in buffer {
                    *value = unary_apply!($operation, *value);
                }
            };
        }
        match self {
            Self::Abs => apply!(Self::Abs),
            Self::Negate => apply!(Self::Negate),
            Self::Square => apply!(Self::Square),
            Self::Cube => apply!(Self::Cube),
            Self::Sqrt => apply!(Self::Sqrt),
            Self::Log => apply!(Self::Log),
            Self::PowerBase(base) => apply!(Self::PowerBase(base)),
            Self::PowerExponent(exponent) => apply!(Self::PowerExponent(exponent)),
            Self::Reciprocal => apply!(Self::Reciprocal),
            Self::Sign => apply!(Self::Sign),
            Self::Squeeze => apply!(Self::Squeeze),
            Self::LeakyRelu(factor) => apply!(Self::LeakyRelu(factor)),
            Self::Add(right) => apply!(Self::Add(right)),
            Self::SubtractFrom(left) => apply!(Self::SubtractFrom(left)),
            Self::Multiply(right) => apply!(Self::Multiply(right)),
            Self::DivideInto(left) => apply!(Self::DivideInto(left)),
            Self::Minimum(right) => apply!(Self::Minimum(right)),
            Self::Maximum(right) => apply!(Self::Maximum(right)),
            Self::ConstantRangeChoice {
                min_inclusive,
                max_exclusive,
                inside,
                outside,
            } => apply!(Self::ConstantRangeChoice {
                min_inclusive,
                max_exclusive,
                inside,
                outside
            }),
            Self::Clamp { min, max } => apply!(Self::Clamp { min, max }),
        }
    }
}
#[derive(Clone, Debug)]
pub struct UnarySampler {
    pub input: Arc<dyn DensitySampler>,
    pub operation: UnaryOp,
}
impl DensitySampler for UnarySampler {
    fn sample_value(
        &self,
        context: &mut SamplerContext,
        position: [i32; 3],
    ) -> Result<f64, SampleError> {
        Ok(self
            .operation
            .apply(self.input.sample_value(context, position)?))
    }
    fn sample_volume(
        &self,
        context: &mut SamplerContext,
        buffer: &mut [f64],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        check_buffer(buffer, volume)?;
        self.input.sample_volume(context, buffer, volume)?;
        self.operation.apply_bulk(buffer);
        Ok(())
    }
}

/// Range bounds are the values baked into vanilla's compiled min/max samplers.
/// Computing those bounds from a density graph is a separate compiler step.
#[derive(Clone, Copy, Debug)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Minimum { right_min: f64 },
    Maximum { right_max: f64 },
}
impl BinaryOp {
    fn apply(self, left: f64, right: f64) -> f64 {
        match self {
            Self::Add => left + right,
            Self::Subtract => left - right,
            Self::Multiply => left * right,
            Self::Divide => left / right,
            Self::Minimum { .. } => java_min(left, right),
            Self::Maximum { .. } => java_max(left, right),
        }
    }
    fn apply_bulk(self, buffer: &mut [f64], right: &[f64]) {
        macro_rules! apply {
            ($operation:expr) => {
                for (left, &right) in buffer.iter_mut().zip(right) {
                    *left = ($operation)(*left, right);
                }
            };
        }
        match self {
            Self::Add => apply!(|left, right| left + right),
            Self::Subtract => apply!(|left, right| left - right),
            Self::Multiply => apply!(|left, right| left * right),
            Self::Divide => apply!(|left, right| left / right),
            Self::Minimum { .. } => apply!(java_min),
            Self::Maximum { .. } => apply!(java_max),
        }
    }
}
#[derive(Clone, Debug)]
pub struct BinarySampler {
    pub left: Arc<dyn DensitySampler>,
    pub right: Arc<dyn DensitySampler>,
    pub operation: BinaryOp,
}
impl DensitySampler for BinarySampler {
    fn sample_value(
        &self,
        context: &mut SamplerContext,
        position: [i32; 3],
    ) -> Result<f64, SampleError> {
        let left = self.left.sample_value(context, position)?;
        match self.operation {
            // 1.21.5 Ap2.compute: MUL returns +0.0 for a zero left operand
            // without computing the right side.
            BinaryOp::Multiply | BinaryOp::Divide if left == 0.0 => return Ok(0.0),
            // 1.21.5 Ap2.compute uses strict comparisons against the right
            // child's declared range; equality still evaluates the right side.
            BinaryOp::Minimum { right_min } if left < right_min => return Ok(left),
            BinaryOp::Maximum { right_max } if left > right_max => return Ok(left),
            _ => {}
        }
        Ok(self
            .operation
            .apply(left, self.right.sample_value(context, position)?))
    }
    fn sample_volume(
        &self,
        context: &mut SamplerContext,
        buffer: &mut [f64],
        volume: DensityVolume,
    ) -> Result<(), SampleError> {
        check_exact_buffer(buffer, volume)?;
        // Vanilla reads a volume-sized temporary through every output index.
        // Restrict this API to the valid equal-size case before invoking children.
        self.left.sample_volume(context, buffer, volume)?;
        match self.operation {
            BinaryOp::Add => context.with_buffer(volume.size(), |context, right| {
                self.right.sample_volume(context, right, volume)?;
                for (left, &right) in buffer.iter_mut().zip(&*right) {
                    *left += right;
                }
                Ok(())
            }),
            // 1.21.5 Ap2.fillArray computes MUL, MIN and MAX right operands
            // per index through compute(), after the left fillArray.
            BinaryOp::Multiply => visit(volume, |index, position| {
                let left = buffer[index];
                buffer[index] = if left == 0.0 {
                    0.0
                } else {
                    left * self.right.sample_value(context, position)?
                };
                Ok(())
            }),
            BinaryOp::Minimum { right_min } => visit(volume, |index, position| {
                let left = buffer[index];
                buffer[index] = if left < right_min {
                    left
                } else {
                    java_min(left, self.right.sample_value(context, position)?)
                };
                Ok(())
            }),
            BinaryOp::Maximum { right_max } => visit(volume, |index, position| {
                let left = buffer[index];
                buffer[index] = if left > right_max {
                    left
                } else {
                    java_max(left, self.right.sample_value(context, position)?)
                };
                Ok(())
            }),
            BinaryOp::Subtract | BinaryOp::Divide => {
                context.with_buffer(volume.size(), |context, right| {
                    self.right.sample_volume(context, right, volume)?;
                    self.operation.apply_bulk(buffer, right);
                    Ok(())
                })
            }
        }
    }
}

#[cfg(test)]
mod bulk_tests {
    use super::*;

    #[inline(never)]
    fn dispatched_reference(operation: UnaryOp, value: f64) -> f64 {
        operation.apply(value)
    }

    #[test]
    fn fixed_operation_loops_preserve_float_bits() {
        let mut operations = vec![
            UnaryOp::Abs,
            UnaryOp::Negate,
            UnaryOp::Square,
            UnaryOp::Cube,
            UnaryOp::Sqrt,
            UnaryOp::Log,
            UnaryOp::Reciprocal,
            UnaryOp::Sign,
            UnaryOp::Squeeze,
        ];
        for factor in [0.0, -0.0, 0.5, -1.0, f64::INFINITY, f64::NAN] {
            operations.extend([
                UnaryOp::LeakyRelu(factor),
                UnaryOp::Add(factor),
                UnaryOp::SubtractFrom(factor),
                UnaryOp::Multiply(factor),
                UnaryOp::DivideInto(factor),
                UnaryOp::Minimum(factor),
                UnaryOp::Maximum(factor),
                UnaryOp::Clamp {
                    min: -factor,
                    max: factor,
                },
                UnaryOp::ConstantRangeChoice {
                    min_inclusive: -factor,
                    max_exclusive: factor,
                    inside: -0.0,
                    outside: 17.0,
                },
            ]);
        }
        for exponent in [0.0, -0.0, 0.5, -1.0, 2.0, 3.0, f64::INFINITY, f64::NAN] {
            operations.extend([
                UnaryOp::PowerBase(exponent),
                UnaryOp::PowerExponent(exponent),
            ]);
        }
        let mut values: Vec<f64> = [
            0,
            0x8000_0000_0000_0000,
            1,
            0x8000_0000_0000_0001,
            0x000f_ffff_ffff_ffff,
            0x0010_0000_0000_0000,
            0x3fe0_0000_0000_0000,
            0xbfe0_0000_0000_0000,
            0x3ff0_0000_0000_0000,
            0xbff0_0000_0000_0000,
            0x7fef_ffff_ffff_ffff,
            0xffef_ffff_ffff_ffff,
            0x7ff0_0000_0000_0000,
            0xfff0_0000_0000_0000,
            0x7ff8_0000_0000_0000,
            0x7ff4_0000_0000_0001,
            0xfff8_0000_0000_1234,
        ]
        .into_iter()
        .map(f64::from_bits)
        .collect();
        let mut bits = 0x484f_5249_5f464c54u64;
        for _ in 0..4096 {
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            values.push(f64::from_bits(bits));
        }
        for operation in operations {
            for length in [0, 1, 3, 16, 257, values.len()] {
                let mut actual = values[..length].to_vec();
                operation.apply_bulk(&mut actual);
                for (i, (&input, actual)) in values.iter().zip(actual).enumerate() {
                    let expected = dispatched_reference(operation, input);
                    assert_eq!(
                        actual.to_bits(),
                        expected.to_bits(),
                        "{operation:?}, index {i}, input {input:?}"
                    );
                }
            }
        }
    }

    #[inline(never)]
    fn dispatched_binary_reference(operation: BinaryOp, left: f64, right: f64) -> f64 {
        operation.apply(left, right)
    }

    #[test]
    fn unary_min_max_use_java_math_semantics_in_scalar_and_bulk() {
        let values = [
            0.0_f64,
            -0.0,
            1.0,
            -1.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for constant in values {
            for operation in [UnaryOp::Minimum(constant), UnaryOp::Maximum(constant)] {
                for value in values {
                    let expected = match operation {
                        UnaryOp::Minimum(_) => java_min(value, constant),
                        UnaryOp::Maximum(_) => java_max(value, constant),
                        _ => unreachable!(),
                    };
                    assert_eq!(operation.apply(value).to_bits(), expected.to_bits());
                    let mut bulk = [value];
                    operation.apply_bulk(&mut bulk);
                    assert_eq!(bulk[0].to_bits(), expected.to_bits());
                }
            }
        }
    }

    #[test]
    fn strict_binary_shortcuts_skip_or_evaluate_the_right_side() {
        #[derive(Debug)]
        struct Counted {
            value: f64,
            calls: std::sync::atomic::AtomicUsize,
        }
        impl DensitySampler for Counted {
            fn sample_value(
                &self,
                _: &mut SamplerContext,
                _: [i32; 3],
            ) -> Result<f64, SampleError> {
                self.calls
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Ok(self.value)
            }
        }
        let mut context = SamplerContext::default();
        let multiply = |left: f64, right: f64| {
            let counted = Arc::new(Counted {
                value: right,
                calls: std::sync::atomic::AtomicUsize::new(0),
            });
            let sampler = BinarySampler {
                left: Arc::new(ConstantSampler(left)),
                right: counted.clone(),
                operation: BinaryOp::Multiply,
            };
            (sampler, counted)
        };
        let (sampler, right) = multiply(-0.0, f64::NAN);
        assert_eq!(
            sampler
                .sample_value(&mut context, [0; 3])
                .unwrap()
                .to_bits(),
            0
        );
        assert_eq!(right.calls.load(std::sync::atomic::Ordering::Relaxed), 0);
        let (sampler, right) = multiply(2.0, 3.0);
        assert_eq!(sampler.sample_value(&mut context, [0; 3]), Ok(6.0));
        assert_eq!(right.calls.load(std::sync::atomic::Ordering::Relaxed), 1);
        for (kind, right_bound, left, evaluate) in [
            (0, 1.0, 0.0, false),
            (0, 1.0, 1.0, true),
            (0, 1.0, 0.5, false),
            (1, 1.0, 2.0, false),
            (1, 1.0, 1.0, true),
            (1, 1.0, 1.5, false),
        ] {
            let counted = Arc::new(Counted {
                value: -0.0,
                calls: std::sync::atomic::AtomicUsize::new(0),
            });
            let operation = if kind == 0 {
                BinaryOp::Minimum {
                    right_min: right_bound,
                }
            } else {
                BinaryOp::Maximum {
                    right_max: right_bound,
                }
            };
            let sampler = BinarySampler {
                left: Arc::new(ConstantSampler(left)),
                right: counted.clone(),
                operation,
            };
            sampler.sample_value(&mut context, [0; 3]).unwrap();
            assert_eq!(
                counted.calls.load(std::sync::atomic::Ordering::Relaxed),
                usize::from(evaluate),
                "kind {kind}, left {left}, bound {right_bound}"
            );
        }
    }

    #[test]
    fn fixed_binary_loops_preserve_float_bits() {
        let edges = [
            0,
            0x8000_0000_0000_0000,
            1,
            0x8000_0000_0000_0001,
            0x000f_ffff_ffff_ffff,
            0x0010_0000_0000_0000,
            0x3ff0_0000_0000_0000,
            0xbff0_0000_0000_0000,
            0x7fef_ffff_ffff_ffff,
            0xffef_ffff_ffff_ffff,
            0x7ff0_0000_0000_0000,
            0xfff0_0000_0000_0000,
            0x7ff8_0000_0000_0000,
            0x7ff4_0000_0000_0001,
            0xfff8_0000_0000_1234,
        ];
        let mut left = Vec::new();
        let mut right = Vec::new();
        for a in edges {
            for b in edges {
                left.push(f64::from_bits(a));
                right.push(f64::from_bits(b));
            }
        }
        let mut bits = 0x484f_5249_5f464c54u64;
        for _ in 0..8192 {
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            left.push(f64::from_bits(bits));
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            right.push(f64::from_bits(bits));
        }
        for operation in [
            BinaryOp::Add,
            BinaryOp::Subtract,
            BinaryOp::Multiply,
            BinaryOp::Divide,
            BinaryOp::Minimum {
                right_min: f64::NEG_INFINITY,
            },
            BinaryOp::Maximum {
                right_max: f64::INFINITY,
            },
        ] {
            for length in [0, 1, 3, 16, 257, left.len()] {
                let mut actual = left[..length].to_vec();
                operation.apply_bulk(&mut actual, &right[..length]);
                for (i, actual) in actual.into_iter().enumerate() {
                    let expected = dispatched_binary_reference(operation, left[i], right[i]);
                    assert_eq!(
                        actual.to_bits(),
                        expected.to_bits(),
                        "{operation:?}, index {i}"
                    );
                }
            }
        }
    }
}
