//! Work that must not hold a request open.
//!
//! One job so far, and it is the shape the rest will take: the page asks, the
//! queue does, and the answer lands where the page can read it. Nothing a
//! request waits on may call a model — a page that blocks on a provider is a
//! page that times out on the day it matters.

pub mod propose_slices;
