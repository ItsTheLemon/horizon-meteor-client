//! Tokens for the web requests of commands and modules (entity-owner counts its own from 1).
use std::cell::Cell;

thread_local! {
    static NEXT: Cell<u64> = const { Cell::new(1 << 32) };
}

pub fn token() -> u64 {
    NEXT.replace(NEXT.get() + 1)
}
