#[inline(never)]
fn called() {}

#[inline(never)]
fn cast() {}

fn main() {
    let call = called;
    call();
    let item = cast;
    let _ptr: fn() = item;
}
