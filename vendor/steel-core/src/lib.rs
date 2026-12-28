#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;
extern crate im_rc;
#[macro_use]
mod env;
#[macro_use]
pub mod core;
pub mod compiler;
pub mod primitives;
pub mod time;
#[macro_use]
pub mod rerrs;
pub mod rvals;
pub mod stdlib;
#[macro_use]
pub mod gc;
mod containers;
mod conversions;

pub mod parser;
pub mod steel_vm;

#[cfg(test)]
mod tests;
pub(crate) mod values;

pub use self::{rerrs::SteelErr, rvals::SteelVal, stdlib::PRELUDE};
pub use crate::values::{HashMap, HashSet, Vector};
pub use im_lists::list::List;
pub use primitives::UnRecoverableResult;
pub use steel_derive::steel_quote;
pub use values::serde::{
    register_deserializer, register_serializer, steel_deserialize, steel_serialize,
};
pub use values::LambdaMetadataTable;
pub use values::RootToken;
pub use values::RootedSteelVal;

#[cfg(feature = "jit2")]
pub mod jit2;

// CIC extension: a per-thread VM checkpoint for deterministic game scheduling.
std::thread_local! {
    static CIC_CHECKPOINT: std::cell::RefCell<Option<Box<dyn FnMut(usize, Option<u32>) -> bool>>> =
        std::cell::RefCell::new(None);
}
pub fn set_cic_checkpoint(hook: Option<Box<dyn FnMut(usize, Option<u32>) -> bool>>) {
    CIC_CHECKPOINT.with(|slot| *slot.borrow_mut() = hook);
}
pub fn cic_checkpoint(offset: usize, source: Option<u32>) -> bool {
    CIC_CHECKPOINT.with(|slot| slot.borrow_mut().as_mut().map_or(true, |hook| hook(offset, source)))
}
