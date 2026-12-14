use tero_base::keys::{Key, KeyClasses};
use wasm_encoder::{BlockType, ValType};

use super::Gen;
use crate::arith::decimal_words;
use crate::function::Code;
use crate::program::{Emitter, memory_argument};
use crate::time::{Width, equal_fields, kind_of, time_block};
use crate::{EmitError, LINK_GLOBAL_STATIC_BASE};

pub(super) const HASH_PRIME: i64 = 0x0100_0000_01b3;
const SLOT_SIZE: usize = 24;
const BUCKET_MIX: u32 = 0x9e37_79b9;

#[derive(Clone, Copy)]
struct Summary {
    factor: i64,
    hash: i64,
}

impl Summary {
    fn word(&mut self, word: i64) {
        self.factor = self.factor.wrapping_mul(HASH_PRIME);
        self.hash = self.hash.wrapping_add(word).wrapping_mul(HASH_PRIME);
    }

    fn text(&mut self, text: &str) {
        for byte in text.bytes() {
            self.word(i64::from(byte));
        }
    }

    fn of(key: Key, prior: &[Self]) -> Self {
        let mut s = Self { factor: 1, hash: 0 };
        match key {
            Key::Unit => {}
            Key::Bool(x) => s.word(i64::from(x)),
            Key::Int(x) => s.word(x),
            Key::Float(x) => {
                s.word(x as i64);
            }
            Key::Decimal(x) => {
                let (low, high) = decimal_words(x);
                s.word(low);
                s.word(high);
            }
            Key::String(text) => s.text(&text),
            Key::Time(time) => {
                let block = time_block(&time);
                for field in equal_fields(kind_of(&time)) {
                    let bytes = &block.bytes[field.offset as usize..];
                    s.word(match field.width {
                        Width::Byte => i64::from(bytes[0]),
                        Width::Word => {
                            i64::from(u32::from_le_bytes(bytes[..4].try_into().unwrap()))
                        }
                        Width::Signed => {
                            i64::from(i32::from_le_bytes(bytes[..4].try_into().unwrap()))
                        }
                        Width::Long => i64::from_le_bytes(bytes[..8].try_into().unwrap()),
                    });
                }
                if let Some(text) = block.name {
                    s.text(&text);
                }
            }
            Key::Block(tag, children) => {
                if let Some(tag) = tag {
                    s.word(i64::from(tag));
                }
                for id in children {
                    let child = prior[id];
                    s.factor = s.factor.wrapping_mul(child.factor);
                    s.hash = s.hash.wrapping_mul(child.factor).wrapping_add(child.hash);
                }
            }
        }
        s
    }
}

impl Emitter<'_> {
    pub(crate) fn index_shared_keys(&mut self) -> Result<(), EmitError> {
        if self.constants.shared.is_empty() {
            return Ok(());
        }
        let mut classes = KeyClasses::default();
        let mut slots = Vec::new();
        for (address, value) in std::mem::take(&mut self.constants.shared) {
            if let Some(id) = classes.intern(&value) {
                let class = if classes.is_reflexive(id) {
                    id as u32 + 1
                } else {
                    0
                };
                slots.push((address, id, class));
            }
        }
        if slots.is_empty() {
            return Ok(());
        }
        let mut summaries = Vec::new();
        for key in classes.into_keys() {
            summaries.push(Summary::of(key, &summaries));
        }
        let capacity = (slots.len() * 2).next_power_of_two();
        let shift = 32 - capacity.trailing_zeros();
        let mut table = vec![0u8; capacity * SLOT_SIZE];
        for (address, id, class) in slots {
            let mut bucket = (address.wrapping_mul(BUCKET_MIX) >> shift) as usize;
            while table[bucket * SLOT_SIZE..][..4] != [0; 4] {
                bucket = (bucket + 1) & (capacity - 1);
            }
            let slot = &mut table[bucket * SLOT_SIZE..];
            let s = summaries[id];
            slot[..4].copy_from_slice(&address.to_le_bytes());
            slot[4..8].copy_from_slice(&class.to_le_bytes());
            slot[8..16].copy_from_slice(&s.factor.to_le_bytes());
            slot[16..24].copy_from_slice(&s.hash.to_le_bytes());
        }
        let base = self.module.add_static(&table, 8);
        let signature = self.module.signature(&[ValType::I32], &[ValType::I32]);
        let lookup = self.module.declare_function(signature);
        let mut code = Code::default();
        let (offset, bucket, slot) = (0, 1, 2);
        code.sink()
            .local_get(offset)
            .global_get(LINK_GLOBAL_STATIC_BASE)
            .i32_sub()
            .local_tee(offset)
            .i32_const(BUCKET_MIX as i32)
            .i32_mul()
            .i32_const(shift as i32)
            .i32_shr_u()
            .local_set(bucket)
            .loop_(BlockType::Empty)
            .global_get(LINK_GLOBAL_STATIC_BASE)
            .i32_const(base as i32)
            .i32_add()
            .local_get(bucket)
            .i32_const(SLOT_SIZE as i32)
            .i32_mul()
            .i32_add()
            .local_tee(slot)
            .i32_load(memory_argument(0, 2))
            .i32_eqz()
            .if_(BlockType::Empty)
            .i32_const(0)
            .return_()
            .end()
            .local_get(slot)
            .i32_load(memory_argument(0, 2))
            .local_get(offset)
            .i32_eq()
            .if_(BlockType::Empty)
            .local_get(slot)
            .return_()
            .end()
            .local_get(bucket)
            .i32_const(1)
            .i32_add()
            .i32_const((capacity - 1) as i32)
            .i32_and()
            .local_set(bucket)
            .br(0)
            .end()
            .unreachable()
            .end();
        self.module
            .define_function(lookup, code.finish(vec![ValType::I32; 2]))?;
        self.typefns.static_key = Some(lookup);
        Ok(())
    }
}

impl Gen<'_, '_> {
    pub(super) fn shared_hash(&mut self, value: u32, seed: u32) {
        let Some(lookup) = self.emitter.typefns.static_key else {
            return;
        };
        let slot = self.local(ValType::I32);
        self.ins()
            .local_get(value)
            .call(lookup)
            .local_tee(slot)
            .if_(BlockType::Empty)
            .local_get(seed)
            .local_get(slot)
            .i64_load(memory_argument(8, 3))
            .i64_mul()
            .local_get(slot)
            .i64_load(memory_argument(16, 3))
            .i64_add()
            .return_()
            .end();
    }

    pub(super) fn shared_equal(&mut self, first: u32, second: u32) {
        let Some(lookup) = self.emitter.typefns.static_key else {
            return;
        };
        let left = self.local(ValType::I32);
        let right = self.local(ValType::I32);
        self.ins()
            .local_get(first)
            .call(lookup)
            .local_tee(left)
            .if_(BlockType::Empty)
            .local_get(second)
            .call(lookup)
            .local_tee(right)
            .if_(BlockType::Empty)
            .local_get(left)
            .i32_load(memory_argument(4, 2))
            .local_tee(left)
            .i32_eqz();
        self.return_when(0);
        self.ins()
            .local_get(left)
            .local_get(right)
            .i32_load(memory_argument(4, 2))
            .i32_eq()
            .return_()
            .end()
            .end();
    }
}
