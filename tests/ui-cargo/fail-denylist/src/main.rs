#![feature(register_tool)]
#![register_tool(cga)]
#![forbid(cga::denylisted)]
#![allow(unused)]

fn test() {
    let _ = std::process::Command::new("evil");
}

fn main() {
    test();
}
