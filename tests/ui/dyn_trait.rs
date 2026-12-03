trait Test {
    fn test(&self) {
        panic!("Default impl")
        //~^ panics
    }
}

struct StrictAdd;
struct StrictSub;
struct DefaultImpl;

impl Test for StrictAdd {
    fn test(&self) {
        let _ = 2u64.strict_add(500);
        //~^ panics
    }
}

impl Test for StrictSub {
    fn test(&self) {
        let _ = 2u64.strict_sub(500);
        //~^ panics
    }
}

impl Test for DefaultImpl {}

mod pr14 {
    //! Test for resolving trait bounds on dyn traits.
    //!
    //! This would fail when only resolving using just identity parameters.

    trait Bound {}
    impl Bound for u8 {}

    trait Validate<T> {
        fn validate(&self);
    }

    struct S;
    impl<T: Bound> Validate<T> for S {
        fn validate(&self) {
            panic!("Should trigger");
            //~^ panics
        }
    }

    pub fn test() {
        let s = S;
        let s: &dyn Validate<u8> = &s;
        s.validate();
    }
}

fn main() {
    // Even though only StrictAdd is instantiated here,
    // the dyn object cast makes it unclear which is being called.
    //
    // Hence both `StrictAdd` and `StrictSub` emit a panic.
    let x = StrictAdd;

    let r: &dyn Test = &x;
    r.test();

    pr14::test();
}
