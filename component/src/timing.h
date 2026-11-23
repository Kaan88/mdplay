#pragma once
// The shim's timing sink, shared by host.cpp and ui.cpp. It is not part of the C ABI: nothing on the
// Rust side calls it.
//
// Nothing at all is emitted unless MDPLAY_LOG_TIMING is set. When it is, each line goes to the
// foobar2000 console and — if MDPLAY_LOG_FILE names a path — the same line is appended to that file,
// one open-append-close per line, so an off-screen testbed run (which cannot read the console) can
// read the timings too. Every failure on the way is ignored: a measurement never changes behaviour.
void mdplay_timing(const char* fmt, ...);
