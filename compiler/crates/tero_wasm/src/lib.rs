mod arith;
mod closures;
mod constants;
mod error;
mod expect;
mod failures;
mod frame;
mod function;
mod handlers;
mod intrinsics;
mod layout;
mod link;
mod machines;
mod mappers;
mod module;
#[cfg(feature = "probes")]
mod probes;
mod program;
mod suspend;
mod text;
mod time;
mod typefns;
mod values;

#[cfg(feature = "probes")]
pub use constants::take_constant_steps;
pub use error::EmitError;
pub use layout::{BlockLayout, FieldLayout, Layouts, Repr, Shape, Slot, TypeLayout};
pub use link::{LinkInfo, Site, push_string};
pub use machines::missing_machine_wait;
pub use module::{
    ImportSet, LINK_GLOBAL_STATIC_BASE, LINK_GLOBAL_TABLE_BASE, ModuleBuilder, val_type,
};
pub use program::emit;
#[doc(hidden)]
pub use program::emit_with_mutation;
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mutation {
    ResultRelease,
    FailureRelease,
    OuterEntryCopy,
    DeepCopyUp,
    RootSlide,
    CopyDelta,
    CopySharing,
    MapperCopyOut,
    MapperReleaseOnSuccess,
    MapperReleaseOnFailure,
    IdentityCollapse,
    WrittenSlots,
    PinnedLimit,
    Observe,
}
