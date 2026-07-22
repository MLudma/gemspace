pub use crate::whelp_exec::WhelpExec;

pub const fn is_cacheable(status: u16) -> bool {
    matches!(status, 20 | 30 | 31 | 51 | 52)
}
