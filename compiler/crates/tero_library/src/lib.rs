mod fields;
mod internal;
mod intrinsic;

pub use fields::{FieldKind, TimeField, time_fields};
pub use internal::{
    CALL_SITE_TEXT_ARGUMENTS, INTERNAL_FUNCTIONS, call_site_text_argument, is_internal,
};

pub use intrinsic::{
    HostCapability, INTRINSICS, Intrinsic, IntrinsicEntry, IntrinsicFunction, IntrinsicType,
    host_defects, intrinsic, intrinsic_entry,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StdModule {
    Prelude,
    Build,
    Host,
    Json,
    Test,
}

pub struct LibraryFile {
    pub module: StdModule,
    pub path: &'static str,
    pub text: &'static str,
}

impl StdModule {
    pub const ALL: [StdModule; 5] = [
        StdModule::Prelude,
        StdModule::Build,
        StdModule::Host,
        StdModule::Json,
        StdModule::Test,
    ];

    pub fn path(self) -> &'static str {
        match self {
            StdModule::Prelude => "#prelude",
            StdModule::Build => "@tero/build",
            StdModule::Host => "@tero/host",
            StdModule::Json => "@tero/json",
            StdModule::Test => "@tero/test",
        }
    }

    pub fn from_path(path: &str) -> Option<StdModule> {
        StdModule::ALL
            .into_iter()
            .find(|module| module.path() == path)
    }

    pub fn importable(self) -> bool {
        self != StdModule::Prelude
    }
}

pub static FILES: &[LibraryFile] = &[
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/core.tero",
        text: include_str!("tero/prelude/core.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/int.tero",
        text: include_str!("tero/prelude/int.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/float.tero",
        text: include_str!("tero/prelude/float.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/decimal.tero",
        text: include_str!("tero/prelude/decimal.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/string.tero",
        text: include_str!("tero/prelude/string.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/option.tero",
        text: include_str!("tero/prelude/option.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/result.tero",
        text: include_str!("tero/prelude/result.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/array.tero",
        text: include_str!("tero/prelude/array.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/map.tero",
        text: include_str!("tero/prelude/map.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/set.tero",
        text: include_str!("tero/prelude/set.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/nonzero.tero",
        text: include_str!("tero/prelude/nonzero.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/time.tero",
        text: include_str!("tero/prelude/time.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/failures.tero",
        text: include_str!("tero/prelude/failures.tero"),
    },
    LibraryFile {
        module: StdModule::Prelude,
        path: "#prelude/machines.tero",
        text: include_str!("tero/prelude/machines.tero"),
    },
    LibraryFile {
        module: StdModule::Build,
        path: "@tero/build/build.tero",
        text: include_str!("tero/build/build.tero"),
    },
    LibraryFile {
        module: StdModule::Host,
        path: "@tero/host/console.tero",
        text: include_str!("tero/host/console.tero"),
    },
    LibraryFile {
        module: StdModule::Host,
        path: "@tero/host/clock.tero",
        text: include_str!("tero/host/clock.tero"),
    },
    LibraryFile {
        module: StdModule::Host,
        path: "@tero/host/args.tero",
        text: include_str!("tero/host/args.tero"),
    },
    LibraryFile {
        module: StdModule::Host,
        path: "@tero/host/fs.tero",
        text: include_str!("tero/host/fs.tero"),
    },
    LibraryFile {
        module: StdModule::Host,
        path: "@tero/host/http.tero",
        text: include_str!("tero/host/http.tero"),
    },
    LibraryFile {
        module: StdModule::Host,
        path: "@tero/host/net.tero",
        text: include_str!("tero/host/net.tero"),
    },
    LibraryFile {
        module: StdModule::Host,
        path: "@tero/host/random.tero",
        text: include_str!("tero/host/random.tero"),
    },
    LibraryFile {
        module: StdModule::Host,
        path: "@tero/host/tasks.tero",
        text: include_str!("tero/host/tasks.tero"),
    },
    LibraryFile {
        module: StdModule::Test,
        path: "@tero/test/expect.tero",
        text: include_str!("tero/test/expect.tero"),
    },
];
