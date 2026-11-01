//! The five Acer performance modes: 0 平衡, 1 极速, 2 安静, 3 性能, 4 节能.

use crate::config;

// Order of the mode hotkey cycle, the same as the main window buttons
const CYCLE: [i32; 5] = [2, 4, 0, 3, 1];

pub fn exists(mode: i32) -> bool {
    (0..=4).contains(&mode)
}

pub fn current() -> i32 {
    let mode = config::get("performance_mode", -1);
    if exists(mode) {
        mode
    } else {
        0
    }
}

pub fn set_current(mode: i32) {
    config::set("performance_mode", mode);
}

pub fn name(mode: i32) -> &'static str {
    match mode {
        1 => "极速",
        2 => "安静",
        3 => "性能",
        4 => "节能",
        _ => "平衡",
    }
}

pub fn next(back: bool) -> i32 {
    let i = CYCLE.iter().position(|&m| m == current()).map(|i| i as i32).unwrap_or(-1) + if back { -1 } else { 1 };
    CYCLE[i.rem_euclid(CYCLE.len() as i32) as usize]
}
