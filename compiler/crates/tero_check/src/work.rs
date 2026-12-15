#[cfg(any(test, feature = "test-support"))]
pub mod counters {
    use std::cell::Cell;

    thread_local! {
        pub(crate) static CONSTANTS: Cell<usize> = const { Cell::new(0) };
        pub(crate) static ESCAPE: Cell<usize> = const { Cell::new(0) };
        pub(crate) static GUARDS: Cell<usize> = const { Cell::new(0) };
        pub(crate) static LITERALS: Cell<usize> = const { Cell::new(0) };
        pub(crate) static OBLIGATIONS: Cell<usize> = const { Cell::new(0) };
        pub(crate) static RECORDS: Cell<usize> = const { Cell::new(0) };
        pub(crate) static MACHINES: Cell<usize> = const { Cell::new(0) };
        pub(crate) static EXPLICIT: Cell<usize> = const { Cell::new(0) };
        pub(crate) static RESOLUTIONS: Cell<usize> = const { Cell::new(0) };
    }

    pub fn take_constant_steps() -> usize {
        CONSTANTS.replace(0)
    }

    pub const NAMES: [&str; 8] = [
        "escape",
        "guards",
        "literals",
        "obligations",
        "records",
        "machines",
        "explicit",
        "resolutions",
    ];

    pub fn take() -> [usize; 8] {
        [
            ESCAPE.replace(0),
            GUARDS.replace(0),
            LITERALS.replace(0),
            OBLIGATIONS.replace(0),
            RECORDS.replace(0),
            MACHINES.replace(0),
            EXPLICIT.replace(0),
            RESOLUTIONS.replace(0),
        ]
    }
}

macro_rules! work {
    ($counter:ident) => {
        #[cfg(any(test, feature = "test-support"))]
        crate::work::counters::$counter.set(crate::work::counters::$counter.get() + 1);
    };
}

pub(crate) use work;
