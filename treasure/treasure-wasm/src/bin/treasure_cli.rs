//! Native CLI front end for the Treasure Hunt graph-exploration engine.
//!
//! Reads one or more line-protocol command blocks from stdin separated by `---`
//! lines (defaulting `svg 0` when omitted), runs each through `treasure_wasm::handle`,
//! and prints the JSON response(s) one per line.

use std::io::{self, Read};

fn main() {
    let mut input = String::new();
    if let Err(e) = io::stdin().read_to_string(&mut input) {
        eprintln!("read stdin: {e}");
        std::process::exit(2);
    }
    let mut blocks: Vec<String> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for line in input.lines() {
        if line.trim() == "---" {
            if !cur.is_empty() {
                blocks.push(cur.join("\n"));
                cur.clear();
            }
        } else {
            cur.push(line);
        }
    }
    if !cur.is_empty() {
        blocks.push(cur.join("\n"));
    }
    if blocks.is_empty() {
        println!("{}", treasure_wasm::handle("cmd catalog\nsvg 0"));
        return;
    }
    for blk in blocks {
        let trimmed = blk.trim();
        if trimmed.is_empty() {
            continue;
        }
        let has_svg = trimmed.lines().any(|l| l.trim_start().starts_with("svg "));
        let req = if has_svg {
            trimmed.to_string()
        } else {
            format!("{trimmed}\nsvg 0")
        };
        println!("{}", treasure_wasm::handle(&req));
    }
}
