//! The Treasure Hunt simulator.
//!
//! One deterministic agent starts at a vertex s of a port-labelled graph it does
//! not know and must reach the treasure at an unknown vertex v*, which it
//! recognises only when it stands on it.  It runs treasure hunt by exploration
//! sequences of doubling size (Ta-Shma and Zwick): in the phases N = 1, 2, 4, ...
//! it follows the sequence for size N, leaving by port (p + x) mod deg.
//!
//! The simulation is [`graph`] (the families, custom edge lists, port shuffling)
//! and [`hunt`] (the sequences and the run); it depends on nothing else.  On top
//! of it, [`draw`] lays the graph out and draws a run as SVG, [`timeline`] keeps
//! the run's history (to step back or jump to a move), and [`protocol`] is the
//! text interface (a line protocol in, JSON out) that both front ends use: the web
//! page through `treasure-wasm` and the command line through `treasure-cli`.  No
//! dependencies.

pub mod draw;
pub mod graph;
pub mod hunt;
pub mod protocol;
pub mod timeline;

pub use protocol::Engine;

#[cfg(test)]
mod tests;
