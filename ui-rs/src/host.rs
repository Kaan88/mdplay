//! The shim's C ABI (component/src/mdplay_abi.h) as safe wrappers. Main thread only.

use std::ffi::{CString, c_char};

unsafe extern "C" {
    fn mdp_host_pb_command(cmd: i32);
    fn mdp_host_pb_state() -> i32;
    fn mdp_host_pb_position() -> f64;
    fn mdp_host_pb_length() -> f64;
    fn mdp_host_pb_seek(seconds: f64);
    fn mdp_host_volume_get() -> f32;
    fn mdp_host_volume_set(db: f32);
    fn mdp_host_order_count() -> i32;
    fn mdp_host_order_name(index: i32, buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_order_get() -> i32;
    fn mdp_host_order_set(index: i32);
    fn mdp_host_format_playing(script: *const c_char, buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_cmd(cmd: i32);
    fn mdp_host_key(vk: u32) -> i32;
    fn mdp_host_cfg_get(buf: *mut c_char, cap: i32) -> i32;
    fn mdp_host_cfg_set(value: *const c_char);
    fn mdp_host_log(text: *const c_char);
}

pub const PB_STOP: i32 = 0;
pub const PB_PLAY: i32 = 1;
pub const PB_PAUSE: i32 = 2;
pub const PB_PREV: i32 = 3;
pub const PB_NEXT: i32 = 4;
pub const PB_RANDOM: i32 = 5;

pub const CMD_PREFERENCES: i32 = 0;
pub const CMD_EXIT: i32 = 1;
pub const CMD_SWITCH_DEFAULT_UI: i32 = 2;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct PlayState {
    pub playing: bool,
    pub paused: bool,
    pub seekable: bool,
}

fn read(f: impl FnOnce(*mut c_char, i32) -> i32) -> Option<String> {
    let mut buf = vec![0u8; 2048];
    let n = f(buf.as_mut_ptr().cast(), buf.len() as i32);
    if n < 0 {
        return None;
    }
    buf.truncate(n as usize);
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

// SAFETY (all calls below): the shim functions take plain values or NUL-terminated buffers that
// outlive the call, and are only called on foobar2000's main thread, which is where this runs.
pub fn pb_command(cmd: i32) {
    unsafe { mdp_host_pb_command(cmd) }
}
pub fn pb_state() -> PlayState {
    let s = unsafe { mdp_host_pb_state() };
    PlayState {
        playing: s & 1 != 0,
        paused: s & 2 != 0,
        seekable: s & 4 != 0,
    }
}
pub fn pb_position() -> f64 {
    unsafe { mdp_host_pb_position() }
}
pub fn pb_length() -> f64 {
    unsafe { mdp_host_pb_length() }
}
pub fn pb_seek(seconds: f64) {
    unsafe { mdp_host_pb_seek(seconds) }
}
pub fn volume_get() -> f32 {
    unsafe { mdp_host_volume_get() }
}
pub fn volume_set(db: f32) {
    unsafe { mdp_host_volume_set(db) }
}
pub fn order_names() -> Vec<String> {
    let n = unsafe { mdp_host_order_count() };
    (0..n)
        .filter_map(|i| read(|b, cap| unsafe { mdp_host_order_name(i, b, cap) }))
        .collect()
}
pub fn order_get() -> i32 {
    unsafe { mdp_host_order_get() }
}
pub fn order_set(index: i32) {
    unsafe { mdp_host_order_set(index) }
}
/// `script` formatted against the playing track; None when nothing plays.
pub fn format_playing(script: &str) -> Option<String> {
    let s = c(script);
    read(|b, cap| unsafe { mdp_host_format_playing(s.as_ptr(), b, cap) })
}
pub fn cmd(cmd: i32) {
    unsafe { mdp_host_cmd(cmd) }
}
pub fn key(vk: u32) -> bool {
    unsafe { mdp_host_key(vk) != 0 }
}
pub fn cfg_get() -> String {
    read(|b, cap| unsafe { mdp_host_cfg_get(b, cap) }).unwrap_or_default()
}
pub fn cfg_set(value: &str) {
    let s = c(value);
    unsafe { mdp_host_cfg_set(s.as_ptr()) }
}
pub fn log(text: &str) {
    let s = c(text);
    unsafe { mdp_host_log(s.as_ptr()) }
}
