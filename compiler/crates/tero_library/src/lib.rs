mod intrinsic;

pub use intrinsic::{
    HostCapability, INTRINSICS, Intrinsic, IntrinsicEntry, IntrinsicFunction, IntrinsicType,
    intrinsic,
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
        module: StdModule::Build,
        path: "@tero/build/build.tero",
        text: include_str!("tero/build/build.tero"),
    },
    LibraryFile {
        module: StdModule::Host,
        path: "@tero/host/console.tero",
        text: include_str!("tero/host/console.tero"),
    },
];
