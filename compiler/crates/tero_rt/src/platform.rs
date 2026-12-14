pub trait Platform {
    fn memory_pages(&self) -> u32;
    fn grow_memory(&self, pages: u32) -> bool;
    fn load(&self, address: u32) -> u32;
    fn store(&self, address: u32, value: u32);
    fn store_bytes(&self, address: u32, bytes: &[u8]);
    fn call_task(&self, table_index: u32) -> i32;
    fn registers_address(&self) -> u32;
    fn main_task_block_address(&self) -> u32;
}
