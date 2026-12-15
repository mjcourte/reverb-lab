//! The feedback delay network, and the matrix that stirs it.
//!
//! [`mixer`] exists for [`network`] alone: the matrix is generated from two parameters
//! and never exposed element-wise, because element-wise control costs the losslessness
//! guarantee (ADR-0001..0004).

pub mod mixer;
pub mod network;
