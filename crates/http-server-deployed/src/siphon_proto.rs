#![allow(clippy::all, warnings)]

pub mod siphon {
    pub mod v1 {
        include!(concat!(env!("OUT_DIR"), "/siphon.v1.rs"));
    }
}
