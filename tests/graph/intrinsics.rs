#![allow(internal_features)]
#![feature(core_intrinsics, f16)]

fn main() {
    let value = core::intrinsics::black_box(1u32);
    let _ = core::intrinsics::rotate_left(value, 1);
    let value = core::intrinsics::black_box(1.0f16);
    let _ = core::intrinsics::sqrt(value);
}
