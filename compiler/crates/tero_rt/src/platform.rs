pub trait Platform {
    fn cancel_operation(&self, _ticket: u32) {}
    fn steady_now(&self) -> i64;
    fn memory_pages(&self) -> u32;
    fn grow_memory(&self, pages: u32) -> bool;
    fn load(&self, address: u32) -> u32;
    fn store(&self, address: u32, value: u32);
    fn store_bytes(&self, address: u32, bytes: &[u8]);
    fn bytes(&self, address: u32, length: u32) -> &[u8];
    fn copy_within(&self, from: u32, to: u32, length: u32);
    fn call_equal(&self, table_index: u32, left: u32, right: u32) -> bool;
    fn call_hash(&self, table_index: u32, key: u32) -> u64;
    fn call_machine(&self, slot: u32, machine: u32, input: u32) -> u32;
    fn call_task(&self, table_index: u32) -> i32;
    fn registers_address(&self) -> u32;
    fn main_task_block_address(&self) -> u32;

    fn load_wide(&self, address: u32) -> u64 {
        u64::from(self.load(address)) | (u64::from(self.load(address + 4)) << 32)
    }

    fn store_wide(&self, address: u32, value: u64) {
        self.store(address, value as u32);
        self.store(address + 4, (value >> 32) as u32);
    }
}
