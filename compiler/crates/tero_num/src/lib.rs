#![cfg_attr(not(test), no_std)]

pub mod decimal;
pub mod text;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Decimal {
    pub negative: bool,
    pub coefficient: u128,
    pub scale: u8,
}
