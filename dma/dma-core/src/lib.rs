//! The DMA graph-exploration simulator.
//!
//! A *deterministic memoryless automaton* (DMA) walks a port-labelled graph.
//! At each vertex it reads `(p, d, b)` — the port it entered by, the degree
//! and whether the vertex holds a pebble — and answers `(p', a)`: the port to
//! leave by and an action on the vertex (abstain, drop or pick a pebble).
//! The pebbles it carries are counted but Φ cannot see the count.
//!
//! The simulation is [`graph`] (the families and custom edge lists), [`phi`] (Φ
//! and the strategy presets) and [`sim`] (the step function and the termination
//! conditions); it depends on nothing else.  On top of it, [`draw`] lays the graph
//! out and draws the run as SVG, [`timeline`] keeps the run's history (to step back
//! or jump to a step), and [`protocol`] is the text interface (a line protocol in,
//! JSON out) that both front ends use: the web page through `dma-wasm` and the
//! command line through `dma-cli`.  No dependencies.

pub mod draw;
pub mod graph;
pub mod phi;
pub mod protocol;
pub mod sim;
pub mod timeline;

pub use protocol::Engine;
