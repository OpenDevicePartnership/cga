//! UI (User Interface) test harness for Cargo.
//!
//! This file is a partial fork of what Clippy similarly uses.
//!
//! Copyright Rust Project and changes Copyright ODP and licensed under MIT/Apache.
//!
//! See https://github.com/rust-lang/rust-clippy/blob/master/tests/compile-test.rs.

#![feature(rustc_private)]
#![warn(rust_2018_idioms, unused_lifetimes)]
#![allow(unused_extern_crates)]

use std::env::set_var;

use crate::compile_test::TestContext;

pub(crate) mod compile_test;

fn main() {
    unsafe {
        set_var("CGA_DISABLE_DOCS_LINKS", "true");
    }

    let cx = TestContext::new();

    crate::compile_test::ui::run(&cx);
    crate::compile_test::ui_cargo::run(&cx);
}
