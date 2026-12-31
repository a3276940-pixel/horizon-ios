//! HotSpot's x86-64 `Math.sin` / `Math.cos` stubs (`StubRoutines::_dsin` /
//! `_dcos`): the Intel LIBM implementations in
//! `stubGenerator_x86_64_{sin,cos}.cpp`, ported operation by operation from
//! the SSE2 code so the results are bit-identical to Java 21 on x86-64.
//!
//! The stub's main path (range reduction to a multiple of pi/32 with a table
//! of `Ctable` entries, then a small polynomial) handles |x| in the range the
//! stub's exponent check admits; tiny inputs take the two special branches,
//! and NaN/Infinity propagate through `x * -0.0` as the stub does. Finite
//! arguments outside the main path use the stub's Payne-Hanek slow path,
//! which is not ported here: they keep the platform implementation.
//!
//! The instructions are translated one for one, so `x = x + y` here mirrors
//! an `addsd`; the assign-operation lint would only obscure that.
#![allow(clippy::assign_op_pattern)]

#[rustfmt::skip]
const CTABLE: [[u64; 4]; 64] = [
    [0x0000000000000000, 0x0000000000000000, 0x0000000000000000, 0x3ff0000000000000],
    [0xbf73b92e176d6d31, 0x3fb917a6bc29b42c, 0xbc3e2718e0000000, 0x3ff0000000000000],
    [0xbf93ad06011469fb, 0x3fc8f8b83c69a60b, 0xbc626d19c0000000, 0x3ff0000000000000],
    [0xbfa60bea939d225a, 0x3fd294062ed59f06, 0xbc75d28da0000000, 0x3ff0000000000000],
    [0xbfb37ca1866b95cf, 0x3fd87de2a6aea963, 0xbc672cede0000000, 0x3ff0000000000000],
    [0xbfbe3a6873fa1279, 0x3fde2b5d3806f63b, 0x3c5e0d8920000000, 0x3ff0000000000000],
    [0xbfc592675bc57974, 0x3fe1c73b39ae68c8, 0x3c8b25dd20000000, 0x3ff0000000000000],
    [0xbfcd0dfe53aba2fd, 0x3fe44cf325091dd6, 0x3c68076a20000000, 0x3ff0000000000000],
    [0x3fca827999fcef32, 0x3fe6a09e667f3bcd, 0xbc8bdd3420000000, 0x3fe0000000000000],
    [0x3fc133cc94247758, 0x3fe8bc806b151741, 0xbc82c5e120000000, 0x3fe0000000000000],
    [0x3fac73b39ae68c87, 0x3fea9b66290ea1a3, 0x3c39f630e0000000, 0x3fe0000000000000],
    [0xbf9d4a2c7f909c4e, 0x3fec38b2f180bdb1, 0xbc76e0b180000000, 0x3fe0000000000000],
    [0xbfbe087565455a75, 0x3fed906bcf328d46, 0x3c7457e620000000, 0x3fe0000000000000],
    [0x3fa4a03176acf82d, 0x3fee9f4156c62dda, 0x3c8760b1e0000000, 0x3fd0000000000000],
    [0xbfac1d1f0e5967d5, 0x3fef6297cff75cb0, 0x3c75621720000000, 0x3fd0000000000000],
    [0xbf9ba1650f592f50, 0x3fefd88da3d12526, 0xbc887df640000000, 0x3fc0000000000000],
    [0x0000000000000000, 0x3ff0000000000000, 0x0000000000000000, 0x0000000000000000],
    [0x3f9ba1650f592f50, 0x3fefd88da3d12526, 0xbc887df640000000, 0xbfc0000000000000],
    [0x3fac1d1f0e5967d5, 0x3fef6297cff75cb0, 0x3c75621720000000, 0xbfd0000000000000],
    [0xbfa4a03176acf82d, 0x3fee9f4156c62dda, 0x3c8760b1e0000000, 0xbfd0000000000000],
    [0x3fbe087565455a75, 0x3fed906bcf328d46, 0x3c7457e620000000, 0xbfe0000000000000],
    [0x3f9d4a2c7f909c4e, 0x3fec38b2f180bdb1, 0xbc76e0b180000000, 0xbfe0000000000000],
    [0xbfac73b39ae68c87, 0x3fea9b66290ea1a3, 0x3c39f630e0000000, 0xbfe0000000000000],
    [0xbfc133cc94247758, 0x3fe8bc806b151741, 0xbc82c5e120000000, 0xbfe0000000000000],
    [0xbfca827999fcef32, 0x3fe6a09e667f3bcd, 0xbc8bdd3420000000, 0xbfe0000000000000],
    [0x3fcd0dfe53aba2fd, 0x3fe44cf325091dd6, 0x3c68076a20000000, 0xbff0000000000000],
    [0x3fc592675bc57974, 0x3fe1c73b39ae68c8, 0x3c8b25dd20000000, 0xbff0000000000000],
    [0x3fbe3a6873fa1279, 0x3fde2b5d3806f63b, 0x3c5e0d8920000000, 0xbff0000000000000],
    [0x3fb37ca1866b95cf, 0x3fd87de2a6aea963, 0xbc672cede0000000, 0xbff0000000000000],
    [0x3fa60bea939d225a, 0x3fd294062ed59f06, 0xbc75d28da0000000, 0xbff0000000000000],
    [0x3f93ad06011469fb, 0x3fc8f8b83c69a60b, 0xbc626d19c0000000, 0xbff0000000000000],
    [0x3f73b92e176d6d31, 0x3fb917a6bc29b42c, 0xbc3e2718e0000000, 0xbff0000000000000],
    [0x0000000000000000, 0x0000000000000000, 0x0000000000000000, 0xbff0000000000000],
    [0x3f73b92e176d6d31, 0xbfb917a6bc29b42c, 0x3c3e2718e0000000, 0xbff0000000000000],
    [0x3f93ad06011469fb, 0xbfc8f8b83c69a60b, 0x3c626d19c0000000, 0xbff0000000000000],
    [0x3fa60bea939d225a, 0xbfd294062ed59f06, 0x3c75d28da0000000, 0xbff0000000000000],
    [0x3fb37ca1866b95cf, 0xbfd87de2a6aea963, 0x3c672cede0000000, 0xbff0000000000000],
    [0x3fbe3a6873fa1279, 0xbfde2b5d3806f63b, 0xbc5e0d8920000000, 0xbff0000000000000],
    [0x3fc592675bc57974, 0xbfe1c73b39ae68c8, 0xbc8b25dd20000000, 0xbff0000000000000],
    [0x3fcd0dfe53aba2fd, 0xbfe44cf325091dd6, 0xbc68076a20000000, 0xbff0000000000000],
    [0xbfca827999fcef32, 0xbfe6a09e667f3bcd, 0x3c8bdd3420000000, 0xbfe0000000000000],
    [0xbfc133cc94247758, 0xbfe8bc806b151741, 0x3c82c5e120000000, 0xbfe0000000000000],
    [0xbfac73b39ae68c87, 0xbfea9b66290ea1a3, 0xbc39f630e0000000, 0xbfe0000000000000],
    [0x3f9d4a2c7f909c4e, 0xbfec38b2f180bdb1, 0x3c76e0b180000000, 0xbfe0000000000000],
    [0x3fbe087565455a75, 0xbfed906bcf328d46, 0xbc7457e620000000, 0xbfe0000000000000],
    [0xbfa4a03176acf82d, 0xbfee9f4156c62dda, 0xbc8760b1e0000000, 0xbfd0000000000000],
    [0x3fac1d1f0e5967d5, 0xbfef6297cff75cb0, 0xbc75621720000000, 0xbfd0000000000000],
    [0x3f9ba1650f592f50, 0xbfefd88da3d12526, 0x3c887df640000000, 0xbfc0000000000000],
    [0x0000000000000000, 0xbff0000000000000, 0x0000000000000000, 0x0000000000000000],
    [0xbf9ba1650f592f50, 0xbfefd88da3d12526, 0x3c887df640000000, 0x3fc0000000000000],
    [0xbfac1d1f0e5967d5, 0xbfef6297cff75cb0, 0xbc75621720000000, 0x3fd0000000000000],
    [0x3fa4a03176acf82d, 0xbfee9f4156c62dda, 0xbc8760b1e0000000, 0x3fd0000000000000],
    [0xbfbe087565455a75, 0xbfed906bcf328d46, 0xbc7457e620000000, 0x3fe0000000000000],
    [0xbf9d4a2c7f909c4e, 0xbfec38b2f180bdb1, 0x3c76e0b180000000, 0x3fe0000000000000],
    [0x3fac73b39ae68c87, 0xbfea9b66290ea1a3, 0xbc39f630e0000000, 0x3fe0000000000000],
    [0x3fc133cc94247758, 0xbfe8bc806b151741, 0x3c82c5e120000000, 0x3fe0000000000000],
    [0x3fca827999fcef32, 0xbfe6a09e667f3bcd, 0x3c8bdd3420000000, 0x3fe0000000000000],
    [0xbfcd0dfe53aba2fd, 0xbfe44cf325091dd6, 0xbc68076a20000000, 0x3ff0000000000000],
    [0xbfc592675bc57974, 0xbfe1c73b39ae68c8, 0xbc8b25dd20000000, 0x3ff0000000000000],
    [0xbfbe3a6873fa1279, 0xbfde2b5d3806f63b, 0xbc5e0d8920000000, 0x3ff0000000000000],
    [0xbfb37ca1866b95cf, 0xbfd87de2a6aea963, 0x3c672cede0000000, 0x3ff0000000000000],
    [0xbfa60bea939d225a, 0xbfd294062ed59f06, 0x3c75d28da0000000, 0x3ff0000000000000],
    [0xbf93ad06011469fb, 0xbfc8f8b83c69a60b, 0x3c626d19c0000000, 0x3ff0000000000000],
    [0xbf73b92e176d6d31, 0xbfb917a6bc29b42c, 0x3c3e2718e0000000, 0x3ff0000000000000],
];

const PI32INV: f64 = f64::from_bits(0x40245f306dc9c883);
const ONEHALF: f64 = f64::from_bits(0x3fe0000000000000);
const SIGN_MASK_BITS: u64 = 0x8000_0000_0000_0000;
const P_1: f64 = f64::from_bits(0x3fb921fb54400000);
const P_2: f64 = f64::from_bits(0x3d90b4611a600000);
const P_3: f64 = f64::from_bits(0x3b63198a2e037073);
const SC_1: [f64; 2] = [
    f64::from_bits(0xbfc5555555555555),
    f64::from_bits(0xbfe0000000000000),
];
const SC_2: [f64; 2] = [
    f64::from_bits(0x3f81111111111111),
    f64::from_bits(0x3fa5555555555555),
];
const SC_3: [f64; 2] = [
    f64::from_bits(0xbf2a01a01a01a01a),
    f64::from_bits(0xbf56c16c16c16c17),
];
const SC_4: [f64; 2] = [
    f64::from_bits(0x3ec71de3a556c734),
    f64::from_bits(0x3efa01a01a01a01a),
];
const ALL_ONES: f64 = f64::from_bits(0x3fefffffffffffff);
const TWO_POW_55: f64 = f64::from_bits(0x4360000000000000);
const TWO_POW_M55: f64 = f64::from_bits(0x3c80000000000000);

/// `cvttsd2sil`: truncate toward zero, out of range or NaN becomes `INT_MIN`.
fn cvttsd2si32(v: f64) -> i32 {
    if v.is_nan() || v >= 2_147_483_648.0 || v < -2_147_483_648.0 {
        i32::MIN
    } else {
        v as i32
    }
}

/// `x * -0.0` as the stub's final `mulsd`: infinity gives the x86 indefinite
/// NaN, and a NaN is quieted with its sign and payload kept.
fn nan_or_inf(x: f64) -> f64 {
    let b = x.to_bits();
    if b & 0x000f_ffff_ffff_ffff == 0 {
        f64::from_bits(0xfff8_0000_0000_0000)
    } else {
        f64::from_bits(b | 0x0008_0000_0000_0000)
    }
}

fn slow_sin(x: f64) -> f64 {
    if cfg!(windows) {
        super::exact::sin(x)
    } else {
        x.sin()
    }
}

fn slow_cos(x: f64) -> f64 {
    if cfg!(windows) {
        super::exact::cos(x)
    } else {
        x.cos()
    }
}

// The main path below follows the stub's xmm registers as `[low, high]`
// lanes. Scalar instructions (`addsd`, `mulsd`, `subsd`) write the low lane
// only; packed ones (`addpd`, `mulpd`, `subpd`) act on both. `movq` loads
// zero the high lane, `movddup`/`unpcklpd` duplicate the low lane, and
// `unpckhpd` duplicates the high lane.
#[allow(clippy::too_many_lines)]
fn sin_main(x: f64) -> f64 {
    let mut xmm1 = [PI32INV, 0.0];
    let mut xmm5 = [ONEHALF, ONEHALF];
    let xmm4 = [f64::from_bits(x.to_bits() & SIGN_MASK_BITS), 0.0];
    xmm5 = [
        f64::from_bits(xmm5[0].to_bits() | xmm4[0].to_bits()),
        f64::from_bits(xmm5[1].to_bits() | xmm4[1].to_bits()),
    ];
    xmm1[0] = PI32INV * x;
    xmm1 = [xmm1[0] + xmm5[0], xmm1[1] + xmm5[1]];
    let rdx = cvttsd2si32(xmm1[0]);
    xmm1 = [f64::from(rdx), 0.0];
    let mut xmm3 = [P_1, 0.0];
    let mut xmm5 = [SC_4[0], SC_4[1]];
    let mut xmm4 = [x, x];
    xmm3[0] = P_1 * xmm1[0];
    xmm1 = [xmm1[0], xmm1[0]];
    let e = CTABLE[(rdx & 63) as usize];
    let (e0, e1, e2, e3) = (
        f64::from_bits(e[0]),
        f64::from_bits(e[1]),
        f64::from_bits(e[2]),
        f64::from_bits(e[3]),
    );
    let mut xmm6 = [P_2 * xmm1[0], P_2 * xmm1[1]];
    xmm1[0] = xmm1[0] * P_3;
    xmm4[0] = xmm4[0] - xmm3[0];
    let mut xmm7 = [e1, 0.0];
    let mut xmm0 = [x, 0.0];
    xmm0[0] = x - xmm3[0];
    xmm3 = [xmm4[0], xmm4[0]];
    xmm4[0] = xmm4[0] - xmm6[0];
    xmm0 = [xmm0[0], xmm0[0]];
    let mut xmm2 = [e0, e1];
    xmm5 = [xmm5[0] * xmm0[0], xmm5[1] * xmm0[1]];
    xmm0 = [xmm0[0] - xmm6[0], xmm0[1] - xmm6[1]];
    xmm7[0] = xmm7[0] * xmm4[0];
    xmm3[0] = xmm3[0] - xmm4[0];
    xmm5 = [xmm5[0] * xmm0[0], xmm5[1] * xmm0[1]];
    xmm0 = [xmm0[0] * xmm0[0], xmm0[1] * xmm0[1]];
    xmm3[0] = xmm3[0] - xmm6[0];
    xmm6 = [SC_2[0], SC_2[1]];
    xmm1[0] = xmm1[0] - xmm3[0];
    xmm3 = [e3, 0.0];
    xmm2[0] = xmm2[0] + xmm3[0];
    xmm7[0] = xmm7[0] - xmm2[0];
    xmm2[0] = xmm2[0] * xmm4[0];
    xmm6 = [xmm6[0] * xmm0[0], xmm6[1] * xmm0[1]];
    xmm3[0] = xmm3[0] * xmm4[0];
    xmm2 = [xmm2[0] * xmm0[0], xmm2[1] * xmm0[1]];
    xmm0 = [xmm0[0] * xmm0[0], xmm0[1] * xmm0[1]];
    xmm5 = [xmm5[0] + SC_3[0], xmm5[1] + SC_3[1]];
    xmm4[0] = xmm4[0] * e0;
    xmm6 = [xmm6[0] + SC_1[0], xmm6[1] + SC_1[1]];
    xmm5 = [xmm5[0] * xmm0[0], xmm5[1] * xmm0[1]];
    xmm0 = [xmm3[0], xmm3[1]];
    xmm3[0] = xmm3[0] + e1;
    xmm1 = [xmm1[0] * xmm7[0], xmm1[1] * xmm7[1]];
    xmm7 = [xmm4[0], xmm4[1]];
    xmm4[0] = xmm4[0] + xmm3[0];
    xmm6 = [xmm6[0] + xmm5[0], xmm6[1] + xmm5[1]];
    let mut xmm5 = [e1, 0.0];
    xmm5[0] = xmm5[0] - xmm3[0];
    xmm3[0] = xmm3[0] - xmm4[0];
    xmm1[0] = xmm1[0] + e2;
    xmm6 = [xmm6[0] * xmm2[0], xmm6[1] * xmm2[1]];
    xmm5[0] = xmm5[0] + xmm0[0];
    xmm3[0] = xmm3[0] + xmm7[0];
    xmm1[0] = xmm1[0] + xmm5[0];
    xmm1[0] = xmm1[0] + xmm3[0];
    xmm1[0] = xmm1[0] + xmm6[0];
    xmm6 = [xmm6[1], xmm6[1]];
    xmm0 = [xmm4[0], xmm4[1]];
    xmm1[0] = xmm1[0] + xmm6[0];
    xmm0[0] = xmm0[0] + xmm1[0];
    xmm0[0]
}

#[allow(clippy::too_many_lines)]
fn cos_main(x: f64) -> f64 {
    let mut xmm1 = [PI32INV, 0.0];
    let mut xmm5 = [ONEHALF, ONEHALF];
    let xmm4 = [f64::from_bits(x.to_bits() & SIGN_MASK_BITS), 0.0];
    xmm5 = [
        f64::from_bits(xmm5[0].to_bits() | xmm4[0].to_bits()),
        f64::from_bits(xmm5[1].to_bits() | xmm4[1].to_bits()),
    ];
    xmm1[0] = PI32INV * x;
    xmm1 = [xmm1[0] + xmm5[0], xmm1[1] + xmm5[1]];
    let rdx = cvttsd2si32(xmm1[0]);
    xmm1 = [f64::from(rdx), 0.0];
    let mut xmm3 = [P_1, 0.0];
    xmm3[0] = P_1 * xmm1[0];
    xmm1 = [xmm1[0], xmm1[0]];
    let e = CTABLE[((rdx.wrapping_add(1_865_232)) & 63) as usize];
    let (e0, e1, e2, e3) = (
        f64::from_bits(e[0]),
        f64::from_bits(e[1]),
        f64::from_bits(e[2]),
        f64::from_bits(e[3]),
    );
    let mut xmm4 = [x, 0.0];
    let mut xmm5 = [SC_4[0], SC_4[1]];
    let mut xmm2 = [P_2 * xmm1[0], P_2 * xmm1[1]];
    let mut xmm0 = [x, 0.0];
    xmm0[0] = x - xmm3[0];
    xmm1[0] = xmm1[0] * P_3;
    xmm4[0] = x - xmm3[0];
    let mut xmm7 = [e1, 0.0];
    xmm0 = [xmm0[0], xmm0[0]];
    xmm3 = [xmm4[0], xmm4[1]];
    xmm4[0] = xmm4[0] - xmm2[0];
    xmm5 = [xmm5[0] * xmm0[0], xmm5[1] * xmm0[1]];
    xmm0 = [xmm0[0] - xmm2[0], xmm0[1] - xmm2[1]];
    let mut xmm6 = [SC_2[0], SC_2[1]];
    xmm7[0] = xmm7[0] * xmm4[0];
    xmm3[0] = xmm3[0] - xmm4[0];
    xmm5 = [xmm5[0] * xmm0[0], xmm5[1] * xmm0[1]];
    xmm0 = [xmm0[0] * xmm0[0], xmm0[1] * xmm0[1]];
    xmm3[0] = xmm3[0] - xmm2[0];
    xmm2 = [e0, e1];
    xmm1[0] = xmm1[0] - xmm3[0];
    xmm3 = [e3, 0.0];
    xmm2[0] = xmm2[0] + xmm3[0];
    xmm7[0] = xmm7[0] - xmm2[0];
    xmm2[0] = xmm2[0] * xmm4[0];
    xmm6 = [xmm6[0] * xmm0[0], xmm6[1] * xmm0[1]];
    xmm3[0] = xmm3[0] * xmm4[0];
    xmm2 = [xmm2[0] * xmm0[0], xmm2[1] * xmm0[1]];
    xmm0 = [xmm0[0] * xmm0[0], xmm0[1] * xmm0[1]];
    xmm5 = [xmm5[0] + SC_3[0], xmm5[1] + SC_3[1]];
    xmm4[0] = xmm4[0] * e0;
    xmm6 = [xmm6[0] + SC_1[0], xmm6[1] + SC_1[1]];
    xmm5 = [xmm5[0] * xmm0[0], xmm5[1] * xmm0[1]];
    xmm0 = [xmm3[0], xmm3[1]];
    xmm3[0] = xmm3[0] + e1;
    xmm1 = [xmm1[0] * xmm7[0], xmm1[1] * xmm7[1]];
    xmm7 = [xmm4[0], xmm4[1]];
    xmm4[0] = xmm4[0] + xmm3[0];
    xmm6 = [xmm6[0] + xmm5[0], xmm6[1] + xmm5[1]];
    let mut xmm5 = [e1, 0.0];
    xmm5[0] = xmm5[0] - xmm3[0];
    xmm3[0] = xmm3[0] - xmm4[0];
    xmm1[0] = xmm1[0] + e2;
    xmm6 = [xmm6[0] * xmm2[0], xmm6[1] * xmm2[1]];
    xmm0[0] = xmm0[0] + xmm5[0];
    xmm3[0] = xmm3[0] + xmm7[0];
    xmm0[0] = xmm0[0] + xmm1[0];
    xmm0[0] = xmm0[0] + xmm3[0];
    xmm0[0] = xmm0[0] + xmm6[0];
    xmm6 = [xmm6[1], xmm6[1]];
    xmm0[0] = xmm0[0] + xmm6[0];
    xmm0[0] = xmm0[0] + xmm4[0];
    xmm0[0]
}

/// `Math.sin` on x86-64 HotSpot.
pub fn sin(x: f64) -> f64 {
    let bits = x.to_bits();
    let hi = (bits >> 32) as u32;
    let rax = (hi & 0x7fff_0000).wrapping_sub(0x3030_0000);
    if rax <= 0x10c5_0000 {
        return sin_main(x);
    }
    if (rax as i32) > 0x10c5_0000 {
        if ((hi >> 16) & 0x7ff0) == 0x7ff0 {
            return nan_or_inf(x);
        }
        return slow_sin(x);
    }
    if (rax >> 20) == 3325 {
        x * ALL_ONES
    } else {
        let t = TWO_POW_55 * x;
        (t - x) * TWO_POW_M55
    }
}

/// `Math.cos` on x86-64 HotSpot.
pub fn cos(x: f64) -> f64 {
    let bits = x.to_bits();
    let hi = (bits >> 32) as u32;
    let rax = (hi & 0x7fff_0000).wrapping_sub(0x3030_0000);
    if rax <= 0x10c5_0000 {
        return cos_main(x);
    }
    if (rax as i32) > 0x10c5_0000 {
        if ((hi >> 16) & 0x7ff0) == 0x7ff0 {
            return nan_or_inf(x);
        }
        return slow_cos(x);
    }
    // The stub clears the sign bit of the high word, then returns 1 - |x|.
    1.0 - f64::from_bits(bits & 0x7fff_ffff_ffff_ffff)
}

/// (x bits, Math.sin bits, Math.cos bits) from OpenJDK 21.0.13.1 x86-64
/// HotSpot, covering the main path's table entries, quadrants and edges.
#[allow(dead_code)]
pub(crate) const X86_64_VECTORS: [(u64, u64, u64); 37] = [
    (0x3ff0000000000000, 0x3feaed548f090cee, 0x3fe14a280fb5068c),
    (0xbff0000000000000, 0xbfeaed548f090cee, 0x3fe14a280fb5068c),
    (0x3ff921fb54442d18, 0x3ff0000000000000, 0x3c91a62633145c07),
    (0x400921fb54442d18, 0x3ca1a62633145c07, 0xbff0000000000000),
    (0x401921fb54442d18, 0xbcb1a62633145c07, 0x3ff0000000000000),
    (0xc01921fb54442d18, 0x3cb1a62633145c07, 0x3ff0000000000000),
    (0x3ddb7cdfd9d7bdbb, 0x3ddb7cdfd9d7bdbb, 0x3ff0000000000000),
    (0xbddb7cdfd9d7bdbb, 0xbddb7cdfd9d7bdbb, 0x3ff0000000000000),
    (0x3fe0000000000000, 0x3fdeaee8744b05f0, 0x3fec1528065b7d50),
    (0xbfe0000000000000, 0xbfdeaee8744b05f0, 0x3fec1528065b7d50),
    (0x4059000000000000, 0xbfe03425b78c4db8, 0x3feb981dbf665fdf),
    (0xc059000000000000, 0x3fe03425b78c4db8, 0x3feb981dbf665fdf),
    (0x40ea6d7000000000, 0x3fc215c702e71a19, 0x3fefadd2045fbfdf),
    (0xc0e4225800000000, 0x3fef32a795d1c61d, 0xbfcc7ac635578a58),
    (0x4015832f5eaab5b5, 0xbfe92ac6212cd9bb, 0x3fe3c398fc8c6fd7),
    (0x4004f10ca00b51b3, 0x3fe00215f16399a6, 0xbfebb54687e4fce3),
    (0x3fb05b6875d0d7e3, 0x3fb0588f35fb49ac, 0x3fefef4899a6fb58),
    (0x4014bd5d167b05a4, 0xbfec7e4b2ca667a9, 0x3fdd211da768919f),
    (0x3ffe05c60548fec9, 0x3fee84677bf8e294, 0xbfd34195f796be6a),
    (0x400284b54b10dfe4, 0x3fe78b606db0fce4, 0xbfe5abefa113e2a7),
    (0x3ff3780de9925c75, 0x3fee0415383f27bc, 0x3fd62f57ccfc2f9f),
    (0x400c735f599b9da3, 0xbfd9c9fd19ff7d0e, 0xbfed497c7c36ab09),
    (0x3ff0412fa01483c0, 0x3feb32e50d6db848, 0x3fe0dbe574134ae4),
    (0x3fe8fc3f36c3e9d6, 0x3fe685dff598b246, 0x3fe6bb3d60854bc9),
    (0x4005c30212be9b04, 0x3fda2d4b3cd929be, 0xbfed336da863737d),
    (0x400c40ce33882117, 0xbfd855c641349ded, 0xbfed98b280c20643),
    (0x3ff186e4a5cc5999, 0x3fec73b951f3af5b, 0x3fdd4a53ec79067c),
    (0x40c0a1afd51c1720, 0x3fefe12817af9e30, 0xbfb6319d8704812e),
    (0xc0d6abf1cdcd41e3, 0x3fe1d813cf84b03e, 0x3fea901cdb35261e),
    (0x40f1e4a5d990164b, 0xbfc3343d15ac7483, 0xbfefa346babac589),
    (0xc0efee1e36b864a6, 0x3fe4720b24a51134, 0xbfe89de07bebf354),
    (0x40f2b266637f3cf6, 0x3fca08e23783cbda, 0xbfef54c24144ac3d),
    (0xc0cb7672d5257a50, 0x3fe87dc30f1a10d3, 0x3fe498788b185828),
    (0x4083ad456c1ba951, 0x3fef2778ec542ead, 0x3fcd3c116e41da5a),
    (0xc0eb7d139d75b6ed, 0x3fe546fd9ec6ef34, 0x3fe7e6c124fafa60),
    // The top of the stub's main range (high nibble 0x40f5, just below 90112).
    (0x40f51698fd0044e3, 0x3fe020e6bf1e7dc8, 0xbfeba361ebef8038),
    (0xc0f5e9c17f0363f2, 0xbfe6c341f9d60d3f, 0x3fe67dc57a67259a),
];
